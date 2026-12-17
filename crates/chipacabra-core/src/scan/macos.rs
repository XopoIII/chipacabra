//! macOS discovery: `.app` bundles in `/Applications` and `~/Applications`.
//!
//! Each bundle's `Contents/Info.plist` carries the display name, version and
//! main executable. The bundle path is the stable identity of the installation.

use std::path::{Path, PathBuf};

use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};
use crate::scan::normalize;
use crate::version::AppVersion;

/// Prefix of every [`EntryId`] produced by this scanner.
const ID_PREFIX: &str = "macos-app:";

/// How many directory levels below an application directory are searched.
const MAX_DEPTH: usize = 2;

/// Discovers applications installed on this Mac.
pub fn installed_apps() -> Vec<InstalledApp> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }
    installed_apps_in(&roots)
}

/// Scans the given application directories, in order.
fn installed_apps_in(roots: &[PathBuf]) -> Vec<InstalledApp> {
    let mut bundles = Vec::new();
    for root in roots {
        collect_bundles(root, MAX_DEPTH, &mut bundles);
    }
    bundles.sort();
    bundles.dedup();
    bundles
        .iter()
        .filter_map(|bundle| read_bundle(bundle))
        .collect()
}

/// Collects `.app` bundles below `dir`, descending into plain subdirectories.
fn collect_bundles(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let path = entry.path();
        if has_extension(&path, "app") {
            out.push(path);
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
    let name = info
        .display_name
        .or(info.name)
        .or_else(|| bundle_name(bundle))?;
    let version = info.version;
    let executable = info
        .executable
        .map(|name| contents.join("MacOS").join(name))
        .filter(|path| path.is_file());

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
        source: InstallSource::MacApplication,
        install: InstallInfo {
            location: Some(bundle.to_path_buf()),
            executable,
            exe: None,
        },
        uninstall: None,
    })
}

/// The bundle file name without the `.app` suffix.
fn bundle_name(bundle: &Path) -> Option<String> {
    bundle
        .file_stem()
        .and_then(|name| name.to_str())
        .and_then(normalize::non_empty)
}

/// Fields read from an `Info.plist`.
#[derive(Debug, Default, PartialEq, Eq)]
struct PlistInfo {
    /// `CFBundleDisplayName`, the user-visible name.
    display_name: Option<String>,
    /// `CFBundleName`, shorter than the display name.
    name: Option<String>,
    /// `CFBundleShortVersionString`, else `CFBundleVersion`.
    version: Option<String>,
    /// `CFBundleExecutable`, the binary under `Contents/MacOS`.
    executable: Option<String>,
}

/// Reads the name, version and executable fields from an `Info.plist`.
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
        version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
        executable: text("CFBundleExecutable"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{installed_apps_in, read_info_plist};

    const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDisplayName</key>
    <string>Example App</string>
    <key>CFBundleName</key>
    <string>Example</string>
    <key>CFBundleShortVersionString</key>
    <string>2.4.1</string>
    <key>CFBundleVersion</key>
    <string>2410</string>
    <key>CFBundleExecutable</key>
    <string>Example</string>
</dict>
</plist>"#;

    fn temp_root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("chipacabra-macos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp root creates");
        root
    }

    fn write_bundle(root: &Path, relative: &str, info: Option<&str>) {
        let bundle = root.join(relative);
        let contents = bundle.join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).expect("bundle creates");
        if let Some(info) = info {
            std::fs::write(contents.join("Info.plist"), info).expect("plist writes");
        }
        std::fs::write(contents.join("MacOS").join("Example"), b"").expect("executable writes");
    }

    #[test]
    fn reads_fields_from_an_info_plist() {
        let root = temp_root("plist");
        let path = root.join("Info.plist");
        std::fs::write(&path, INFO).expect("plist writes");
        let info = read_info_plist(&path);
        assert_eq!(info.display_name.as_deref(), Some("Example App"));
        assert_eq!(info.name.as_deref(), Some("Example"));
        assert_eq!(info.version.as_deref(), Some("2.4.1"));
        assert_eq!(info.executable.as_deref(), Some("Example"));
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }

    #[test]
    fn falls_back_to_bundle_name_and_ignores_garbage() {
        let root = temp_root("fallback");
        write_bundle(&root, "Plain.app", None);
        write_bundle(&root, "Broken.app", Some("not a plist"));
        let apps = installed_apps_in(std::slice::from_ref(&root));
        assert_eq!(
            apps.iter().map(|app| app.name.as_str()).collect::<Vec<_>>(),
            ["Broken", "Plain"]
        );
        assert!(apps[0].version.is_none());
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }

    #[test]
    fn scans_bundles_in_subdirectories_and_skips_hidden_ones() {
        let root = temp_root("nested");
        write_bundle(&root, "Example.app", Some(INFO));
        write_bundle(&root, "Vendor/Tools/Nested.app", Some(INFO));
        write_bundle(&root, ".Hidden/Hidden.app", Some(INFO));
        std::fs::write(root.join("README.txt"), b"not a bundle").expect("file writes");
        let apps = installed_apps_in(std::slice::from_ref(&root));
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["Example App", "Example App"]);
        let example = &apps[0];
        assert_eq!(
            example.entry_id.as_str(),
            format!(
                "macos-app:{}",
                root.join("Example.app")
                    .display()
                    .to_string()
                    .to_lowercase()
            )
        );
        assert_eq!(
            example.version.as_ref().map(ToString::to_string),
            Some("2.4.1".to_owned())
        );
        assert_eq!(
            example.install.executable.as_deref(),
            Some(root.join("Example.app/Contents/MacOS/Example").as_path())
        );
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }
}
