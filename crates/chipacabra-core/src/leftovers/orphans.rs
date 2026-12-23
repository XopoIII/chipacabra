//! Review-only leftovers of uninstalled applications on macOS.
//!
//! Only "strong evidence" items are added here: filesystem entries in Library
//! folders whose names look like reverse-DNS bundle identifiers that no
//! installed application owns. They are marked with [`LeftoverRisk::Review`].

#[cfg(any(target_os = "macos", windows))]
use super::LeftoverKind;
#[cfg(any(target_os = "macos", windows))]
use super::assess::assess_orphan_dir;
use super::{Leftover, LeftoverOutcome, LeftoverRisk, quarantine_remove};
use crate::model::InstalledApp;

/// Scans for review-only orphaned application data.
pub(crate) fn scan(apps: &[InstalledApp]) -> Vec<Leftover> {
    #[cfg(target_os = "macos")]
    {
        scan_macos(apps)
    }
    #[cfg(windows)]
    {
        scan_windows(apps)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = apps;
        Vec::new()
    }
}

/// Cleans one orphaned data item by id.
///
/// The risk assessment is recomputed immediately before removal. Risky items
/// require `allow_risky`; a failed quarantine keeps the item in place instead
/// of falling back to permanent deletion.
pub(crate) fn clean(id: &str, allow_risky: bool) -> Result<LeftoverOutcome, String> {
    let item = scan(&crate::scan::installed_apps())
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    let Some(path) = item.path.clone() else {
        return Err("leftover has no path".to_owned());
    };
    if item.risk == LeftoverRisk::Risky && !allow_risky {
        return Err(format!(
            "leftover contains user documents or executables; review it and confirm explicitly ({})",
            path.display()
        ));
    }
    quarantine_remove(&item.name, &path)
        .map_err(|error| format!("{error}; item kept at {}", path.display()))?;
    Ok(LeftoverOutcome {
        name: item.name,
        removed_paths: vec![path],
        removed_registry_keys: Vec::new(),
        removed_packages: Vec::new(),
        notes: vec![
            "Moved to quarantine; undo restores it, and space is reclaimed after quarantine pruning"
                .to_owned(),
        ],
        warnings: Vec::new(),
    })
}

/// Builds one orphan-data leftover from its bundle identifier and path.
#[cfg(any(target_os = "macos", windows))]
fn orphan_data_item(bundle: String, path: std::path::PathBuf) -> Leftover {
    let assessment = assess_orphan_dir(&path);
    let path_text = path.display().to_string();
    let (detail, reason, risk, detail_message, reason_message) = if assessment.is_risky() {
        let total = assessment.total();
        let documents = assessment.documents;
        let executables = assessment.executables;
        let sample = assessment.sample.clone().unwrap_or_default();
        let detail = format!(
            "No installed application owns {}; found {documents} document/database file(s) and {executables} executable(s), for example {sample}",
            path.display()
        );
        let reason = format!(
            "Folder looks like bundle id {bundle}, is not owned by an installed application, and contains {total} user-like or executable item(s)"
        );
        let detail_message =
            crate::i18n::TextMessage::new("leftover.detail.orphanDataRisky", detail.clone())
                .with_param("path", path_text)
                .with_param("documents", documents.to_string())
                .with_param("executables", executables.to_string())
                .with_param("sample", sample);
        let reason_message =
            crate::i18n::TextMessage::new("leftover.reason.orphanDataRisky", reason.clone())
                .with_param("bundle", bundle.clone())
                .with_param("count", total.to_string());
        (
            detail,
            reason,
            LeftoverRisk::Risky,
            detail_message,
            reason_message,
        )
    } else {
        let detail = format!("No installed application owns {}", path.display());
        let reason =
            format!("Folder name looks like bundle id {bundle}, which no installed app uses");
        let detail_message =
            crate::i18n::TextMessage::new("leftover.detail.orphanData", detail.clone())
                .with_param("path", path_text);
        let reason_message =
            crate::i18n::TextMessage::new("leftover.reason.orphanData", reason.clone())
                .with_param("bundle", bundle.clone());
        (
            detail,
            reason,
            LeftoverRisk::Review,
            detail_message,
            reason_message,
        )
    };
    Leftover {
        id: format!("orphandata:{}", path.display()),
        kind: LeftoverKind::OrphanedData,
        name: bundle,
        detail,
        reason,
        size_bytes: path_size(&path),
        path: Some(path),
        risk,
        detail_message: Some(detail_message),
        reason_message: Some(reason_message),
    }
}

/// Whether `path` is a real directory rather than a symlink or reparse point.
#[cfg(any(target_os = "macos", windows, test))]
fn is_real_directory(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_dir())
}

/// Whether a filesystem name looks like a reverse-DNS bundle identifier that
/// may belong to a third-party application.
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) fn candidate_bundle_id(name: &str) -> Option<String> {
    let candidate = name
        .strip_suffix(".plist")
        .or_else(|| name.strip_suffix(".savedState"))
        .unwrap_or(name)
        .trim();
    let lower = candidate.to_ascii_lowercase();
    if lower.starts_with("com.apple.") || lower.starts_with("org.apple.") {
        return None;
    }
    let parts: Vec<&str> = candidate.split('.').collect();
    if parts.len() < 3 {
        return None;
    }
    let valid = parts.iter().all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
    });
    let tld = parts[0].to_ascii_lowercase();
    if !valid
        || !matches!(
            tld.as_str(),
            "com" | "org" | "net" | "io" | "dev" | "app" | "co" | "ru" | "de"
        )
    {
        return None;
    }
    Some(lower)
}

/// Sum of file sizes under a path.
#[cfg(any(target_os = "macos", windows))]
fn path_size(path: &std::path::Path) -> u64 {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .take(500)
        .map(|entry| path_size(&entry.path()))
        .sum()
}

/// Bundle identifier prefix owned by chipacabra itself.
#[cfg(any(target_os = "macos", test))]
const OWN_BUNDLE_PREFIX: &str = "dev.chipacabra.";

/// Whether `bundle` is `owner` or a helper/companion bundle nested under it.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn bundle_matches_owner(bundle: &str, owner: &str) -> bool {
    bundle == owner || is_bundle_child(bundle, owner) || is_bundle_child(owner, bundle)
}

/// Whether `candidate` starts with `parent` followed by a dot separator.
#[cfg(any(target_os = "macos", test))]
fn is_bundle_child(candidate: &str, parent: &str) -> bool {
    candidate.len() > parent.len()
        && candidate.starts_with(parent)
        && candidate.as_bytes().get(parent.len()) == Some(&b'.')
}

/// Whether the bundle belongs to chipacabra itself.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn is_own_bundle(bundle: &str) -> bool {
    bundle.starts_with(OWN_BUNDLE_PREFIX)
}

/// Whether an installed application appears to own a bundle-id-like folder.
#[cfg(any(windows, test))]
pub(crate) fn owned_by_installed(bundle: &str, apps: &[InstalledApp]) -> bool {
    use crate::scan::normalize;

    if apps.iter().any(|app| {
        app.meta
            .bundle_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(bundle))
    }) {
        return true;
    }
    let compact = |raw: &str| -> String {
        normalize::name(raw)
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect()
    };
    let parts: Vec<&str> = bundle.split('.').collect();
    let suffix: String = parts.iter().skip(1).map(|part| compact(part)).collect();
    if suffix.len() < 3 {
        return false;
    }
    apps.iter().any(|app| {
        let name = compact(&app.name);
        !name.is_empty()
            && (name == suffix
                || name == compact(bundle)
                || (name.len() >= 3 && (name.contains(&suffix) || suffix.contains(&name))))
    })
}

#[cfg(target_os = "macos")]
fn scan_macos(apps: &[InstalledApp]) -> Vec<Leftover> {
    use std::collections::BTreeSet;

    let installed: BTreeSet<String> = apps
        .iter()
        .filter_map(|app| app.meta.bundle_id.as_deref())
        .map(str::to_ascii_lowercase)
        .collect();
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let library = std::path::PathBuf::from(home).join("Library");
    let dirs = [
        library.join("Application Support"),
        library.join("Caches"),
        library.join("Preferences"),
        library.join("Containers"),
        library.join("Group Containers"),
        library.join("Saved Application State"),
    ];
    let mut items = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !is_real_directory(&path) {
                continue;
            }
            let Some(bundle) = candidate_bundle_id(name) else {
                continue;
            };
            if is_own_bundle(&bundle)
                || installed
                    .iter()
                    .any(|owned| bundle_matches_owner(&bundle, owned))
            {
                continue;
            }
            items.push(orphan_data_item(bundle, path));
        }
    }
    items
}

/// Directories under `AppData` that belong to the OS rather than an application.
#[cfg(windows)]
fn ignored_appdata_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("com.microsoft.")
        || lower.starts_with("microsoft.")
        || matches!(
            lower.as_str(),
            "packages"
                | "temp"
                | "connecteddevicesplatform"
                | "comms"
                | "crashdumps"
                | "programs"
                | "microsoft"
                | "microsoft edge"
                | "history"
                | "icons"
        )
}

/// Review-only orphaned data in `%APPDATA%` and `%LOCALAPPDATA%`.
#[cfg(windows)]
fn scan_windows(apps: &[InstalledApp]) -> Vec<Leftover> {
    let mut dirs = Vec::new();
    if let Some(roaming) = std::env::var_os("APPDATA") {
        dirs.push(std::path::PathBuf::from(roaming));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let root = std::path::PathBuf::from(local);
        dirs.push(root.clone());
        dirs.push(root.join("Roaming"));
    }
    let mut items = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_real_directory(&path) {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if ignored_appdata_name(name) {
                continue;
            }
            let Some(bundle) = candidate_bundle_id(name) else {
                continue;
            };
            if owned_by_installed(&bundle, apps) {
                continue;
            }
            items.push(orphan_data_item(bundle, path));
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::{bundle_matches_owner, candidate_bundle_id, is_own_bundle, owned_by_installed};
    use crate::model::{
        AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };

    #[test]
    fn matches_installed_apps_and_reports_orphans() {
        let app = InstalledApp {
            entry_id: EntryId::new("test"),
            name: "Example App".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta {
                bundle_id: Some("com.example.App".to_owned()),
                ..AppMeta::default()
            },
        };
        assert!(owned_by_installed(
            "com.example.app",
            std::slice::from_ref(&app)
        ));
        assert!(owned_by_installed(
            "org.example.app",
            &[InstalledApp {
                meta: AppMeta::default(),
                ..app
            }]
        ));
        assert!(!owned_by_installed(
            "com.orphan.gone",
            &[InstalledApp {
                entry_id: EntryId::new("other"),
                name: "Other".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::WindowsRegistry,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            }]
        ));
    }

    #[test]
    fn treats_helper_and_companion_bundles_as_owned() {
        assert!(bundle_matches_owner(
            "ru.keepcoder.telegram.document",
            "ru.keepcoder.telegram"
        ));
        assert!(bundle_matches_owner(
            "com.adguard.mac",
            "com.adguard.mac.vpn"
        ));
        assert!(bundle_matches_owner(
            "com.bitwarden.desktop",
            "com.bitwarden.desktop"
        ));
        assert!(!bundle_matches_owner(
            "com.example.App",
            "com.example.application"
        ));
        assert!(is_own_bundle("dev.chipacabra.gui"));
        assert!(is_own_bundle("dev.chipacabra.gui.helper"));
        assert!(!is_own_bundle("dev.other.app"));
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn risky_orphan_data_is_flagged_and_symlinks_are_not_real_dirs() {
        use super::{is_real_directory, orphan_data_item};
        let root =
            std::env::temp_dir().join(format!("chipacabra-orphan-risk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp dir creates");
        std::fs::write(root.join("notes.docx"), "doc").expect("file writes");
        let item = orphan_data_item("com.example.app".to_owned(), root.clone());
        assert_eq!(item.risk, crate::leftovers::LeftoverRisk::Risky);
        assert!(item.detail.contains("document/database"));
        assert!(is_real_directory(&root));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = root.with_extension("link");
            let _ = std::fs::remove_file(&link);
            symlink(&root, &link).expect("symlink creates");
            assert!(!is_real_directory(&link));
            let _ = std::fs::remove_file(link);
        }
        std::fs::remove_dir_all(root).expect("temp cleans");
    }

    #[test]
    fn recognizes_bundle_identifiers_only() {
        assert_eq!(
            candidate_bundle_id("com.example.App.plist").as_deref(),
            Some("com.example.app")
        );
        assert_eq!(
            candidate_bundle_id("org.kde.krita.savedState").as_deref(),
            Some("org.kde.krita")
        );
        assert!(candidate_bundle_id("com.apple.Safari").is_none());
        assert!(candidate_bundle_id("Mozilla").is_none());
        assert!(candidate_bundle_id("com.example").is_none());
        assert!(candidate_bundle_id("foo.bar.baz").is_none());
    }
}
