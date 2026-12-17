use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::helpers::{entitlement_groups, identity_labels, launchd_identity};
use super::{LeftoverItem, LeftoverKind, MAX_SIZE_ENTRIES, push_item};
use crate::model::InstalledApp;
use crate::uninstall::plan::name_candidates;

/// Filesystem locations used for planning and cleanup.
#[derive(Debug, Clone)]
pub(super) struct MacEnv {
    /// Current user's home directory.
    pub(super) home: PathBuf,
    /// System `/Library`, disabled in isolated tests.
    pub(super) system_library: Option<PathBuf>,
    /// User temporary directory.
    pub(super) temp_dir: PathBuf,
}

impl MacEnv {
    /// Locations of the current Mac.
    pub(super) fn current() -> Self {
        let home =
            std::env::var_os("HOME").map_or_else(|| PathBuf::from("/Users/Shared"), PathBuf::from);
        Self {
            home,
            system_library: Some(PathBuf::from("/Library")),
            temp_dir: std::env::temp_dir(),
        }
    }

    /// User `Library` directory.
    pub(super) fn user_library(&self) -> PathBuf {
        self.home.join("Library")
    }
}

/// Collects all identifiers used to recognise app leftovers by name.
pub(super) fn identifiers(app: &InstalledApp, bundle_id: Option<&str>) -> Vec<String> {
    let mut values = BTreeSet::new();
    if let Some(id) = bundle_id {
        values.insert(id.to_lowercase());
    }
    values.insert(app.name.to_lowercase());
    let candidates = name_candidates(&app.name);
    values.extend(candidates);
    if let Some(bundle) = app.meta.bundle_path.as_deref()
        && let Some(stem) = bundle.file_stem().and_then(|stem| stem.to_str())
    {
        values.insert(stem.to_lowercase());
    }
    values
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect()
}

/// Whether a file name belongs to the app by bundle id or exact name.
pub(super) fn name_matches(name: &str, ids: &[String], bundle_id: Option<&str>) -> bool {
    let lower = name.to_lowercase();
    if let Some(bundle_id) = bundle_id {
        let bundle_id = bundle_id.to_lowercase();
        if lower == bundle_id || lower.starts_with(&format!("{bundle_id}.")) {
            return true;
        }
    }
    ids.iter().any(|id| {
        id.len() >= 3 && (lower == *id || id.len() >= 4 && lower.starts_with(&format!("{id}.")))
    })
}

/// Scans standard `Library` folders for matching leftovers.
pub(super) fn collect_library_leftovers(
    app: &InstalledApp,
    env: &MacEnv,
    bundle_id: &str,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let ids = identifiers(app, Some(bundle_id));
    let mut bases = vec![(env.user_library(), false)];
    if let Some(system) = &env.system_library {
        bases.push((system.clone(), true));
    }
    for (library, system) in bases {
        // Directories whose direct children can be matched by name.
        let direct: &[(&str, LeftoverKind)] = &[
            ("Caches", LeftoverKind::Cache),
            ("Preferences", LeftoverKind::Preferences),
            ("Logs", LeftoverKind::Log),
            ("LaunchAgents", LeftoverKind::LaunchAgent),
            ("PrivilegedHelperTools", LeftoverKind::PrivilegedHelper),
        ];
        for (folder, kind) in direct {
            scan_direct(
                &library.join(folder),
                *kind,
                &ids,
                Some(bundle_id),
                system,
                items,
                seen,
            );
        }
        scan_by_name(
            &library.join("Preferences/ByHost"),
            LeftoverKind::Preferences,
            bundle_id,
            system,
            items,
            seen,
        );
        scan_support(
            &library.join("Application Support"),
            &ids,
            Some(bundle_id),
            system,
            items,
            seen,
        );
        if system {
            scan_direct(
                &library.join("LaunchDaemons"),
                LeftoverKind::LaunchDaemon,
                &ids,
                Some(bundle_id),
                true,
                items,
                seen,
            );
        }
        collect_exact_entries(&library, bundle_id, system, items, seen);
        // Crash reports and diagnostic logs named after the app.
        scan_by_name(
            &library.join("Logs/DiagnosticReports"),
            LeftoverKind::Log,
            bundle_id,
            system,
            items,
            seen,
        );
    }

    // Group containers derived from sandbox entitlements are potentially shared.
    let mut groups = app.meta.group_ids.clone();
    if groups.is_empty()
        && let Some(bundle) = app.meta.bundle_path.as_deref()
    {
        groups = entitlement_groups(bundle);
    }
    for group in groups {
        let path = env.user_library().join("Group Containers").join(&group);
        if path.exists() {
            let mut item = LeftoverItem::file(path, LeftoverKind::GroupContainer, true, false);
            item.note = Some(
                "Group container may be shared with other apps from the same developer".to_owned(),
            );
            push_item(items, seen, item);
        }
    }
}

/// Collects entries whose name is exactly the bundle id (or a suffix of it).
pub(super) fn collect_exact_entries(
    library: &Path,
    bundle_id: &str,
    system: bool,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    for (relative, kind) in [
        (format!("Containers/{bundle_id}"), LeftoverKind::Container),
        (
            format!("Application Scripts/{bundle_id}"),
            LeftoverKind::Scripts,
        ),
        (
            format!("Saved Application State/{bundle_id}.savedState"),
            LeftoverKind::SavedState,
        ),
        (
            format!("HTTPStorages/{bundle_id}"),
            LeftoverKind::HttpStorage,
        ),
        (format!("WebKit/{bundle_id}"), LeftoverKind::Webkit),
        (
            format!("Cookies/{bundle_id}.binarycookies"),
            LeftoverKind::Preferences,
        ),
    ] {
        let path = library.join(relative);
        if path.exists() {
            push_item(items, seen, LeftoverItem::file(path, kind, false, system));
        }
    }
}

/// Matches direct children of a Library subfolder by name.
pub(super) fn scan_direct(
    dir: &Path,
    kind: LeftoverKind,
    ids: &[String],
    bundle_id: Option<&str>,
    system: bool,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name_matches(&name, ids, bundle_id) {
            push_item(
                items,
                seen,
                LeftoverItem::file(entry.path(), kind, false, system),
            );
        }
    }
}

/// Matches entries starting with the exact bundle id (for example `ByHost`).
pub(super) fn scan_by_name(
    dir: &Path,
    kind: LeftoverKind,
    bundle_id: &str,
    system: bool,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let needle = bundle_id.to_lowercase();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with(&needle) {
            push_item(
                items,
                seen,
                LeftoverItem::file(entry.path(), kind, false, system),
            );
        }
    }
}

/// Scans Application Support two levels deep for an exact app-named folder.
pub(super) fn scan_support(
    dir: &Path,
    ids: &[String],
    bundle_id: Option<&str>,
    system: bool,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name_matches(&name, ids, bundle_id) {
            push_item(
                items,
                seen,
                LeftoverItem::file(path, LeftoverKind::AppData, false, system),
            );
            continue;
        }
        if path.is_dir()
            && let Ok(children) = std::fs::read_dir(&path)
        {
            for child in children.flatten() {
                let child_name = child.file_name().to_string_lossy().into_owned();
                if ids
                    .iter()
                    .any(|id| id.len() >= 3 && child_name.to_lowercase() == *id)
                {
                    push_item(
                        items,
                        seen,
                        LeftoverItem::file(child.path(), LeftoverKind::AppData, false, system),
                    );
                }
            }
        }
    }
}

/// Finds launch agents/daemons referencing the app and privileged helpers.
pub(super) fn collect_launch_items(
    app: &InstalledApp,
    env: &MacEnv,
    bundle_id: Option<&str>,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let ids = identifiers(app, bundle_id);
    let bundle_text = app
        .meta
        .bundle_path
        .as_deref()
        .map_or_else(String::new, |path| path.to_string_lossy().to_lowercase());
    let mut dirs = vec![(env.user_library().join("LaunchAgents"), false)];
    if let Some(system) = &env.system_library {
        dirs.push((system.join("LaunchAgents"), true));
        dirs.push((system.join("LaunchDaemons"), true));
    }
    for (dir, system) in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().to_lowercase();
            let content = launchd_identity(&path);
            let matches_name = name_matches(&file_name, &ids, bundle_id);
            let matches_content = content.as_ref().is_some_and(|identity| {
                identity_labels(identity).iter().any(|value| {
                    let value = value.to_lowercase();
                    ids.iter()
                        .any(|id| id.len() >= 3 && (value == *id || value.contains(id)))
                        || (!bundle_text.is_empty() && value.contains(&bundle_text))
                })
            });
            if matches_name || matches_content {
                let kind = if path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("plist"))
                    && dir.ends_with("LaunchDaemons")
                {
                    LeftoverKind::LaunchDaemon
                } else {
                    LeftoverKind::LaunchAgent
                };
                push_item(items, seen, LeftoverItem::file(path, kind, false, system));
            }
        }
    }
}

/// Finds temporary entries matching the app.
pub(super) fn collect_temp_leftovers(
    app: &InstalledApp,
    env: &MacEnv,
    bundle_id: Option<&str>,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    let candidates = name_candidates(&app.name);
    let Ok(entries) = std::fs::read_dir(&env.temp_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let matches_bundle =
            bundle_id.is_some_and(|id| name.to_lowercase().starts_with(&id.to_lowercase()));
        let matches_name = crate::uninstall::plan::temp_entry_matches(&name, &candidates);
        if matches_bundle || matches_name {
            push_item(
                items,
                seen,
                LeftoverItem::file(entry.path(), LeftoverKind::Temp, false, false),
            );
        }
    }
}

/// Adds receipt forgetting and privacy-permission reset toggles.
pub(super) fn collect_receipts_and_permissions(
    app: &InstalledApp,
    bundle_id: Option<&str>,
    items: &mut Vec<LeftoverItem>,
    seen: &mut BTreeSet<String>,
) {
    for receipt in &app.meta.receipts {
        push_item(
            items,
            seen,
            LeftoverItem::action(
                format!("receipt:{receipt}"),
                LeftoverKind::Receipt,
                true,
                "Removes the installer receipt with pkgutil --forget",
            ),
        );
    }
    if let Some(bundle_id) = bundle_id {
        push_item(
            items,
            seen,
            LeftoverItem::action(
                format!("tcc:{bundle_id}"),
                LeftoverKind::Permissions,
                false,
                "Resets camera, microphone and other privacy grants",
            ),
        );
    }
}

/// Approximate recursive size of a file or directory.
pub(super) fn path_size(path: &Path) -> u64 {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.file_type().is_symlink() || metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    let mut total = 0_u64;
    let mut seen = 0_usize;
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            if seen >= MAX_SIZE_ENTRIES {
                return total;
            }
            seen += 1;
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if let Ok(metadata) = entry.metadata() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    total
}
