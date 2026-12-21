use std::path::{Path, PathBuf};

use super::inventory::{parse_brew_casks, parse_brew_formulae, parse_system_profiler};
use super::{installed_apps_in, read_info_plist};
use crate::model::InstallSource;

const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleDisplayName</key>
<string>Example App</string>
<key>CFBundleName</key>
<string>Example</string>
<key>CFBundleIdentifier</key>
<string>dev.example.app</string>
<key>CFBundleShortVersionString</key>
<string>2.4.1</string>
<key>CFBundleVersion</key>
<string>2410</string>
<key>CFBundleExecutable</key>
<string>Example</string>
<key>SUFeedURL</key>
<string>https://example.invalid/appcast.xml</string>
</dict>
</plist>"#;

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("chipacabra-macos-{name}-{}", std::process::id()));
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
    assert_eq!(info.bundle_id.as_deref(), Some("dev.example.app"));
    assert_eq!(info.version.as_deref(), Some("2.4.1"));
    assert_eq!(info.executable.as_deref(), Some("Example"));
    assert_eq!(
        info.sparkle_feed.as_deref(),
        Some("https://example.invalid/appcast.xml")
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

const GHOSTTY_INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleDisplayName</key>
<string>Ghostty</string>
<key>CFBundleIdentifier</key>
<string>com.mitchellh.ghostty</string>
<key>CFBundleShortVersionString</key>
<string>1.4.0</string>
<key>CFBundleVersion</key>
<string>18457</string>
<key>SUPublicEDKey</key>
<string>wsNcGf5hirwtdXMVnYoxRIX/SqZQLMOsYlD3q3imeok=</string>
</dict>
</plist>"#;

#[test]
fn supplies_ghostty_sparkle_feed_when_plist_omits_it() {
    let root = temp_root("ghostty-sparkle");
    write_bundle(&root, "Ghostty.app", Some(GHOSTTY_INFO));
    let apps = installed_apps_in(std::slice::from_ref(&root));
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].meta.sparkle_feed.as_deref(),
        Some("https://release.files.ghostty.org/appcast.xml")
    );
    assert_eq!(
        apps[0].meta.sparkle_public_key.as_deref(),
        Some("wsNcGf5hirwtdXMVnYoxRIX/SqZQLMOsYlD3q3imeok=")
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn does_not_override_an_explicit_sparkle_feed() {
    let explicit = GHOSTTY_INFO.replace(
        "<key>SUPublicEDKey</key>",
        "<key>SUFeedURL</key>\n<string>https://example.invalid/ghostty.xml</string>\n<key>SUPublicEDKey</key>",
    );
    let root = temp_root("explicit-sparkle");
    write_bundle(&root, "Ghostty.app", Some(&explicit));
    let apps = installed_apps_in(std::slice::from_ref(&root));
    assert_eq!(
        apps[0].meta.sparkle_feed.as_deref(),
        Some("https://example.invalid/ghostty.xml")
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn ignores_known_feed_without_a_public_key() {
    let unsigned = GHOSTTY_INFO.replace(
        "<key>SUPublicEDKey</key>\n<string>wsNcGf5hirwtdXMVnYoxRIX/SqZQLMOsYlD3q3imeok=</string>",
        "",
    );
    let root = temp_root("ghostty-no-key");
    write_bundle(&root, "Ghostty.app", Some(&unsigned));
    let apps = installed_apps_in(std::slice::from_ref(&root));
    assert!(apps[0].meta.sparkle_feed.is_none());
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
    assert_eq!(example.meta.bundle_id.as_deref(), Some("dev.example.app"));
    assert_eq!(
        example.install.executable.as_deref(),
        Some(root.join("Example.app/Contents/MacOS/Example").as_path())
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn detects_mas_receipts() {
    let root = temp_root("mas");
    write_bundle(&root, "Store.app", Some(INFO));
    let receipt = root.join("Store.app/Contents/_MASReceipt");
    std::fs::create_dir_all(&receipt).expect("receipt dir creates");
    std::fs::write(receipt.join("receipt"), b"receipt").expect("receipt writes");
    let apps = installed_apps_in(std::slice::from_ref(&root));
    assert_eq!(apps[0].source, InstallSource::MacAppStore);
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn parses_brew_inventory() {
    let casks = parse_brew_casks(
        r#"{"casks":[{"token":"fig","version":"2.15.0","installed":"2.14.0","artifacts":[{"app":["Fig.app"]}]}]}"#,
    );
    assert_eq!(casks.casks.len(), 1);
    assert_eq!(casks.casks[0].token, "fig");
    assert_eq!(casks.casks[0].version.as_deref(), Some("2.14.0"));
    assert_eq!(casks.casks[0].app_names, ["Fig.app"]);

    let fallback = parse_brew_casks(
        r#"{"casks":[{"token":"fig","version":"2.15.0","installed":null,"artifacts":[{"app":["Fig.app"]}]}]}"#,
    );
    assert_eq!(fallback.casks[0].version.as_deref(), Some("2.15.0"));

    let formulae =
        parse_brew_formulae(r#"{"formulae":[{"name":"git","installed":[{"version":"2.50.0"}]}]}"#);
    assert_eq!(formulae.len(), 1);
    assert_eq!(formulae[0].version.as_deref(), Some("2.50.0"));
}

#[test]
fn parses_system_profiler_document() {
    let paths = parse_system_profiler(
        r#"{"SPApplicationsDataType":[{"path":"/Applications/Foo.app"},{"path":"/tmp/readme.txt"}]}"#,
    );
    assert!(paths.contains(&PathBuf::from("/Applications/Foo.app")));
    assert_eq!(paths.len(), 1);
}
