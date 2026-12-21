//! macOS discovery: application bundles, Spotlight, `system_profiler`,
//! Homebrew packages and installer receipts.
//!
//! The filesystem walk stays fast and deterministic, then Spotlight and
//! `system_profiler` widen the net to applications installed in less obvious
//! places. Homebrew and `pkgutil` enrich entries with provenance used by
//! update providers and uninstall cleanup.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::model::{AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};
use crate::scan::normalize;
use crate::version::AppVersion;

mod inventory;

use inventory::{
    apply_brew, attach_receipts, fill_adam_ids, spotlight_bundles, system_profiler_inventory,
};

/// Prefix of every [`EntryId`] produced by this scanner.
const ID_PREFIX: &str = "macos-app:";

/// Bundle name fragments that mark helpers, updaters and components.
const HELPER_WORDS: &[&str] = &[
    "updater",
    "autoupdate",
    "auto update",
    "helper",
    "installer",
    "notificationproxy",
    "daemon",
    "xpc",
    "uninstaller",
];

/// How many directory levels below an application directory are searched.
const MAX_DEPTH: usize = 3;

/// Discovers applications installed on this Mac.
pub fn installed_apps() -> Vec<InstalledApp> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join("Applications"));
        roots.push(PathBuf::from("/Applications/Setapp"));
        roots.push(home.join("Applications/Setapp"));
    }

    let profiler = system_profiler_inventory();
    let mut found = BTreeSet::new();
    for root in &roots {
        collect_bundles(root, MAX_DEPTH, &mut found);
    }
    for path in &profiler {
        if path.is_dir() {
            found.insert(path.clone());
        }
    }
    for path in spotlight_bundles() {
        found.insert(path);
    }
    // Resolve Finder symlinks such as `/Applications/Safari.app` so a real
    // system bundle is filtered out and a vendored app is removed at its
    // actual location.
    let paths: BTreeSet<PathBuf> = found
        .into_iter()
        .map(|path| std::fs::canonicalize(&path).unwrap_or(path))
        .collect();

    let mut apps: Vec<InstalledApp> = paths
        .iter()
        .filter_map(|bundle| read_bundle(bundle))
        .filter(is_user_facing)
        .collect();
    prefer_application_copies(&mut apps);

    apply_brew(&mut apps);
    apply_macports(&mut apps);
    attach_receipts(&mut apps);
    fill_adam_ids(&mut apps);
    apps
}

/// Attaches `MacPorts` provenance to scanned apps and adds port-only packages.
fn apply_macports(apps: &mut Vec<InstalledApp>) {
    for package in crate::providers::macports::installed_app_packages() {
        let name = normalize::name(&package.name);
        if let Some(existing) = apps
            .iter_mut()
            .find(|app| normalize::name(&app.name) == name)
        {
            existing
                .meta
                .macports_port
                .clone_from(&package.meta.macports_port);
        } else {
            apps.push(package);
        }
    }
}

/// Scans the given application directories, in order, without external tools.
#[cfg(test)]
fn installed_apps_in(roots: &[PathBuf]) -> Vec<InstalledApp> {
    let mut bundles = BTreeSet::new();
    for root in roots {
        collect_bundles(root, MAX_DEPTH, &mut bundles);
    }
    bundles
        .iter()
        .filter_map(|bundle| read_bundle(bundle))
        .collect()
}

/// Collects `.app` bundles below `dir`, descending into plain subdirectories.
fn collect_bundles(dir: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if has_extension(&path, "app") {
            out.insert(path);
        } else if depth > 0 && !is_hidden(&path) {
            collect_bundles(&path, depth - 1, out);
        }
    }
}

/// Whether a path ends with the given extension, ignoring case.
fn has_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

/// Whether the path is a dot-directory such as `.Trash`.
fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.'))
}

/// Builds one application entry from a `.app` bundle.
fn read_bundle(bundle: &Path) -> Option<InstalledApp> {
    let contents = bundle.join("Contents");
    let info = read_info_plist(&contents.join("Info.plist"));
    let sparkle_feed = sparkle_feed_for(&info);
    let name = info
        .display_name
        .or(info.name)
        .or_else(|| bundle_name(bundle))?;
    let version = info.version;
    let executable = info
        .executable
        .map(|name| contents.join("MacOS").join(name))
        .filter(|path| path.is_file());
    let is_mas = contents.join("_MASReceipt").join("receipt").is_file();
    let source = if is_mas {
        InstallSource::MacAppStore
    } else {
        InstallSource::MacApplication
    };

    Some(InstalledApp {
        entry_id: EntryId::new(format!(
            "{ID_PREFIX}{}",
            bundle.display().to_string().to_lowercase()
        )),
        name,
        publisher: None,
        version: version.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: version,
            executable: None,
        },
        source,
        install: InstallInfo {
            location: Some(bundle.to_path_buf()),
            executable,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            bundle_id: info.bundle_id,
            sparkle_feed,
            sparkle_public_key: info.sparkle_public_key,
            bundle_version: info.bundle_version,
            bundle_path: Some(bundle.to_path_buf()),
            ..AppMeta::default()
        },
    })
}

/// The bundle file name without the `.app` suffix.
fn bundle_name(bundle: &Path) -> Option<String> {
    bundle
        .file_stem()
        .and_then(|name| name.to_str())
        .and_then(normalize::non_empty)
}

/// Whether a discovered bundle is a user-facing application rather than a
/// system component, updater or helper.
fn is_user_facing(app: &InstalledApp) -> bool {
    let Some(path) = app.meta.bundle_path.as_deref() else {
        return true;
    };
    let text = path.to_string_lossy();
    let lower = text.to_lowercase();

    if lower.starts_with("/system/")
        || lower.starts_with("/library/apple/")
        || lower.starts_with("/library/developer/")
        || lower.starts_with("/library/image capture/")
        || lower.starts_with("/library/opensc/")
        || lower.starts_with("/volumes/")
        || lower.starts_with("/private/")
    {
        return false;
    }
    if lower.contains("/caches/")
        || lower.contains("/temp/")
        || lower.contains("/httpstorages/")
        || lower.contains("/application scripts/")
        || lower.contains("/services/")
        || lower.contains("/templates/")
        || lower.contains("/target/")
        || lower.contains("/framework/")
        || lower.contains("/homebrew/")
        || lower.contains("/test/support/")
    {
        return false;
    }
    // Nested bundles live inside another app (helpers, plug-ins, updaters).
    if path
        .parent()
        .is_some_and(|parent| parent.to_string_lossy().contains(".app/"))
    {
        return false;
    }
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if HELPER_WORDS.iter().any(|word| stem.contains(word)) {
        return false;
    }
    // Apple system applications have no own update feed; App Store copies
    // (with a receipt or ADAM id) stay visible.
    let is_apple = app
        .meta
        .bundle_id
        .as_deref()
        .is_some_and(|id| id.starts_with("com.apple."));
    !(is_apple && app.meta.adam_id.is_none() && app.source != InstallSource::MacAppStore)
}

/// Sparkle feed for apps that select it in code instead of `SUFeedURL`.
///
/// Ghostty implements `SPUUpdaterDelegate.feedURLString` and keeps
/// `SUPublicEDKey` in its bundle, so Sparkle still verifies updates but the
/// scanner has no feed URL in `Info.plist`.
fn sparkle_feed_for(info: &PlistInfo) -> Option<String> {
    if let Some(feed) = info.sparkle_feed.clone() {
        return Some(feed);
    }
    let public_key = info.sparkle_public_key.as_deref()?;
    if public_key.is_empty() {
        return None;
    }
    let bundle_id = info.bundle_id.as_deref()?;
    KNOWN_SPARKLE_FEEDS
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(bundle_id))
        .map(|(_, feed)| (*feed).to_owned())
}

/// Apps whose Sparkle feed URL is provided by their updater delegate.
const KNOWN_SPARKLE_FEEDS: &[(&str, &str)] = &[(
    "com.mitchellh.ghostty",
    "https://release.files.ghostty.org/appcast.xml",
)];

/// Fields read from an `Info.plist`.
#[derive(Debug, Default, PartialEq, Eq)]
struct PlistInfo {
    /// `CFBundleDisplayName`, the user-visible name.
    display_name: Option<String>,
    /// `CFBundleName`, shorter than the display name.
    name: Option<String>,
    /// `CFBundleIdentifier`.
    bundle_id: Option<String>,
    /// `CFBundleShortVersionString`, else `CFBundleVersion`.
    version: Option<String>,
    /// `CFBundleVersion` build number.
    bundle_version: Option<String>,
    /// `CFBundleExecutable`, the binary under `Contents/MacOS`.
    executable: Option<String>,
    /// `SUFeedURL` for Sparkle-based applications.
    sparkle_feed: Option<String>,
    /// `SUPublicEDKey` for Sparkle signature verification.
    sparkle_public_key: Option<String>,
}

/// Reads the name, version, identifiers and updater fields from an `Info.plist`.
///
/// Both XML and binary plists are accepted; an unreadable or malformed file
/// yields no fields so the caller can fall back to the bundle name.
fn read_info_plist(path: &Path) -> PlistInfo {
    let Ok(value) = plist::Value::from_file(path) else {
        return PlistInfo::default();
    };
    let Some(dictionary) = value.as_dictionary() else {
        return PlistInfo::default();
    };
    let text = |key: &str| {
        dictionary
            .get(key)
            .and_then(plist::Value::as_string)
            .and_then(normalize::non_empty)
    };
    PlistInfo {
        display_name: text("CFBundleDisplayName"),
        name: text("CFBundleName"),
        bundle_id: text("CFBundleIdentifier"),
        version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
        bundle_version: text("CFBundleVersion"),
        executable: text("CFBundleExecutable"),
        sparkle_feed: text("SUFeedURL"),
        sparkle_public_key: text("SUPublicEDKey"),
    }
}
/// Drops duplicate bundles with the same bundle id, keeping the copy in a
/// user application folder over vendor/backup copies.
fn prefer_application_copies(apps: &mut Vec<InstalledApp>) {
    let rank = |app: &InstalledApp| -> u8 {
        let path = app
            .meta
            .bundle_path
            .as_deref()
            .unwrap_or_else(|| Path::new(""));
        let text = path.to_string_lossy();
        u8::from(!(text.starts_with("/Applications/") || text.contains("/Applications/")))
    };
    apps.sort_by(|left, right| {
        rank(left)
            .cmp(&rank(right))
            .then_with(|| left.meta.bundle_path.cmp(&right.meta.bundle_path))
    });
    let mut seen = BTreeSet::new();
    apps.retain(|app| match app.meta.bundle_id.as_deref() {
        Some(id) => seen.insert(id.to_lowercase()),
        None => true,
    });
    apps.sort_by(|left, right| left.meta.bundle_path.cmp(&right.meta.bundle_path));
}

#[cfg(test)]
mod tests;
