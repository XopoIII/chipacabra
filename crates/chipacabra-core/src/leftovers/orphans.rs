//! Review-only leftovers of uninstalled applications on macOS.
//!
//! Only "strong evidence" items are added here: filesystem entries in Library
//! folders whose names look like reverse-DNS bundle identifiers that no
//! installed application owns. They are marked with [`LeftoverRisk::Review`].

use super::{Leftover, LeftoverOutcome, quarantine_remove};
#[cfg(target_os = "macos")]
use super::{LeftoverKind, LeftoverRisk};
use crate::model::InstalledApp;

/// Scans for orphaned application data; empty outside macOS.
pub(crate) fn scan(apps: &[InstalledApp]) -> Vec<Leftover> {
    #[cfg(target_os = "macos")]
    {
        scan_macos(apps)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = apps;
        Vec::new()
    }
}

/// Cleans one orphaned data item by id.
pub(crate) fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    let item = scan(&crate::scan::installed_apps())
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    let Some(path) = item.path.clone() else {
        return Err("leftover has no path".to_owned());
    };
    if let Err(quarantine_error) = quarantine_remove(&item.name, &path) {
        let result = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        result.map_err(|error| {
            format!(
                "{quarantine_error}; cannot remove {}: {error}",
                path.display()
            )
        })?;
    }
    Ok(LeftoverOutcome {
        name: item.name,
        removed_paths: vec![path],
        removed_registry_keys: Vec::new(),
        removed_packages: Vec::new(),
        notes: vec!["Review item removed; undo restores it from quarantine".to_owned()],
        warnings: Vec::new(),
    })
}

/// Whether a filesystem name looks like a reverse-DNS bundle identifier that
/// may belong to a third-party application.
#[cfg(any(target_os = "macos", test))]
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
#[cfg(target_os = "macos")]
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
            let Some(bundle) = candidate_bundle_id(name) else {
                continue;
            };
            if installed.contains(&bundle) {
                continue;
            }
            let detail = format!("No installed application owns {}", path.display());
            items.push(Leftover {
                id: format!("orphandata:{}", path.display()),
                kind: LeftoverKind::OrphanedData,
                name: bundle.clone(),
                detail,
                reason: format!(
                    "Folder name looks like bundle id {bundle}, which no installed app uses"
                ),
                size_bytes: path_size(&path),
                path: Some(path),
                risk: LeftoverRisk::Review,
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::candidate_bundle_id;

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
