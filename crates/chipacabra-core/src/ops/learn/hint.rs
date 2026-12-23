//! Reads the GitHub repository hint from an installed app's `app-update.yml`.
//!
//! Electron apps built with electron-updater often ship `app-update.yml`
//! alongside their resources. When it declares `provider: github`, `owner`
//! and `repo`, that is a precise source candidate without a GitHub search.

use std::path::{Path, PathBuf};

use crate::model::InstalledApp;

/// Maximum size of an `app-update.yml` file we are willing to read.
const MAX_METADATA_BYTES: u64 = 64 * 1024;

/// Returns a validated `owner/repo` hint for an installed application.
pub(crate) fn metadata_repo_hint(app: &InstalledApp) -> Option<String> {
    for path in candidate_paths(app) {
        if let Some(repo) = read_hint(&path) {
            return Some(repo);
        }
    }
    None
}

/// Lists candidate `app-update.yml` paths for the platform.
fn candidate_paths(app: &InstalledApp) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "macos")]
    {
        let base = app
            .meta
            .bundle_path
            .as_deref()
            .or(app.install.location.as_deref());
        if let Some(base) = base {
            paths.push(base.join("Contents/Resources/app-update.yml"));
            paths.push(base.join("Resources/app-update.yml"));
            if base.file_name().and_then(|name| name.to_str()) == Some("app-update.yml") {
                paths.push(base.to_path_buf());
            }
        }
    }
    #[cfg(windows)]
    {
        let mut bases: Vec<PathBuf> = Vec::new();
        if let Some(location) = app.install.location.as_deref() {
            bases.push(location.to_path_buf());
        }
        if let Some(parent) = app.install.executable.as_deref().and_then(Path::parent) {
            bases.push(parent.to_path_buf());
        }
        for base in bases {
            paths.push(base.join("resources").join("app-update.yml"));
            paths.push(base.join("Resources").join("app-update.yml"));
            collect_bounded(&base, 0, &mut paths);
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = app;
    }
    paths.sort();
    paths.dedup();
    paths
}

/// Collects `resources/app-update.yml` below a Windows install root up to two
/// directory levels, skipping symlinks and hidden directories.
#[cfg(windows)]
fn collect_bounded(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if !metadata.file_type().is_dir() {
            continue;
        }
        let candidate = entry.path().join("resources").join("app-update.yml");
        if candidate.is_file() {
            out.push(candidate);
        }
        collect_bounded(&entry.path(), depth + 1, out);
    }
}

/// Reads and parses one metadata file with size and symlink checks.
fn read_hint(path: &Path) -> Option<String> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_METADATA_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    parse_metadata(&text)
}

/// Parses the simple `key: value` top-level `app-update.yml` fields.
fn parse_metadata(text: &str) -> Option<String> {
    let mut provider = None;
    let mut owner = None;
    let mut repo = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['"', '\'']).trim();
        if value.is_empty() {
            continue;
        }
        match key.trim().to_ascii_lowercase().as_str() {
            "provider" => provider = Some(value.to_owned()),
            "owner" => owner = Some(value.to_owned()),
            "repo" => repo = Some(value.to_owned()),
            _ => {}
        }
    }
    if !provider.is_some_and(|value| value.eq_ignore_ascii_case("github")) {
        return None;
    }
    let owner = owner?;
    let repo = repo?;
    super::parse_repo_ref(&format!("{owner}/{repo}"))
}

#[cfg(test)]
mod tests {
    use super::{metadata_repo_hint, parse_metadata, read_hint};
    use crate::model::{
        AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };

    #[test]
    fn parses_github_metadata_and_rejects_other_providers() {
        assert_eq!(
            parse_metadata("provider: github\nowner: owner\nrepo: app\n").as_deref(),
            Some("owner/app")
        );
        assert_eq!(
            parse_metadata("provider: \"github\"\nowner: 'a-b'\nrepo: \"c.d\"\n").as_deref(),
            Some("a-b/c.d")
        );
        assert_eq!(
            parse_metadata("provider: generic\nurl: https://example\n"),
            None
        );
        assert_eq!(
            parse_metadata("provider: github\nowner: ../x\nrepo: y\n"),
            None
        );
        assert_eq!(parse_metadata("not yaml"), None);
    }

    #[test]
    fn reads_bounded_regular_metadata_files() {
        let root = std::env::temp_dir().join(format!("chipacabra-hint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("app-update.yml");
        std::fs::write(&path, "provider: github\nowner: owner\nrepo: repo\n").expect("writes");
        assert_eq!(read_hint(&path).as_deref(), Some("owner/repo"));
        let big = root.join("big.yml");
        std::fs::write(&big, "x".repeat(70 * 1024)).expect("writes big");
        assert_eq!(read_hint(&big), None);
        assert_eq!(read_hint(&root), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn returns_none_when_no_metadata_is_available() {
        let app = InstalledApp {
            entry_id: EntryId::new("test"),
            name: "App".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::PackageManager,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        };
        assert_eq!(metadata_repo_hint(&app), None);
    }
}
