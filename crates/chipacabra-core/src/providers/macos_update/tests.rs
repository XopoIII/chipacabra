use std::path::Path;

use super::{
    PROVIDER_ID, build_update, current_version_for, is_macos_update, is_safari_update,
    is_staged_match, parse_updates, read_bundle_short_version, read_staged_macos_update,
    valid_label,
};
use crate::model::{SOURCE_REBOOT_PENDING, SOURCE_REBOOT_REQUIRED, UpdateOrigin};

const SAMPLE: &str = r"Software Update found the following new or updated software:
* Label: macOS Sequoia 15.2-24C101
	Title: macOS Sequoia 15.2, Version: 15.2, Size: 13500000 KiB, Recommended: YES, Action: restart,
* Label: Command Line Tools for Xcode-16.2
	Title: Command Line Tools for Xcode, Version: 16.2, Size: 833715 KiB, Recommended: YES,
";

/// Actual `softwareupdate --list` output with non-breaking spaces.
const SAMPLE_WITH_NBSP: &str = "Software Update found the following new or updated software:
* Label: Safari27.3.1TahoeAuto-27.3.1
	Title: Safari, Version: 27.3.1, Size: 254666KiB, Recommended: YES,
* Label: macOS\u{a0}Tahoe\u{a0}26.7.5-25G450
	Title: macOS\u{a0}Tahoe\u{a0}26.7.5, Version: 26.7.5, Size: 3164810KiB, Recommended: YES, Action: restart,
* Label: macOS\u{a0}27.3.1-26C91
	Title: macOS\u{a0}27.3.1, Version: 27.3.1, Size: 11493406KiB, Recommended: YES, Action: restart,
";

#[test]
fn parses_softwareupdate_blocks() {
    let parsed = parse_updates(SAMPLE);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].label, "macOS Sequoia 15.2-24C101");
    assert_eq!(parsed[0].title, "macOS Sequoia 15.2");
    assert_eq!(parsed[0].version, "15.2");
    assert!(parsed[0].recommended);
    assert!(parsed[0].restart);
    assert_eq!(parsed[1].title, "Command Line Tools for Xcode");
    assert!(!parsed[1].restart);
    assert_eq!(
        current_version_for(&parsed[1], Some("15.1"), Some("26.6.2")),
        None
    );
}

#[test]
fn builds_macos_update_with_current_version() {
    let parsed = parse_updates(SAMPLE);
    let updates: Vec<_> = parsed
        .into_iter()
        .filter_map(|raw| build_update(raw, Some("15.1"), false))
        .collect();
    assert_eq!(updates[0].provider, PROVIDER_ID);
    assert_eq!(updates[0].available, "15.2");
    assert_eq!(updates[0].source.as_deref(), Some(SOURCE_REBOOT_REQUIRED));
    assert!(updates[0].requires_restart());
    assert!(!updates[0].is_pending_reboot());
    assert_eq!(updates[0].origin(), UpdateOrigin::System);
    assert_eq!(
        updates[0].app.version.as_ref().map(ToString::to_string),
        Some("15.1".to_owned())
    );
    assert_eq!(
        updates[0].app.reported_versions.installer.as_deref(),
        Some("15.1")
    );
}

#[test]
fn detects_staged_macos_update_waiting_for_reboot() {
    let path = std::env::temp_dir().join(format!(
        "chipacabra-staged-system-{}.plist",
        std::process::id()
    ));
    std::fs::write(
        &path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>ProductBuildVersion</key><string>26C91</string>
<key>ProductVersion</key><string>27.3.1</string>
</dict></plist>"#,
    )
    .expect("staged plist writes");

    let staged = read_staged_macos_update(&path, Some("26.6.2"));
    assert!(staged.is_some());
    assert_eq!(read_staged_macos_update(&path, Some("27.3.1")), None);
    let _ = std::fs::remove_file(&path);

    let parsed = parse_updates(SAMPLE_WITH_NBSP);
    assert!(!is_staged_match(&parsed[0], staged.as_ref()));
    assert!(!is_staged_match(&parsed[1], staged.as_ref()));
    assert!(is_staged_match(&parsed[2], staged.as_ref()));

    let pending = build_update(parsed[2].clone(), Some("26.6.2"), true).expect("pending builds");
    assert_eq!(pending.source.as_deref(), Some(SOURCE_REBOOT_PENDING));
    assert!(pending.is_pending_reboot());
    assert!(!pending.requires_restart());
}

#[test]
fn classifies_safari_and_macos_updates() {
    let parsed = parse_updates(SAMPLE_WITH_NBSP);
    let safari = &parsed[0];
    assert!(is_safari_update(safari));
    assert!(!is_safari_update(&parsed[1]));
    assert!(!is_safari_update(&parsed[2]));
    assert!(is_macos_update(&parsed[1]));
    assert!(is_macos_update(&parsed[2]));
    assert_eq!(
        current_version_for(safari, Some("26.6.2"), Some("26.6.2")),
        Some("26.6.2")
    );
    assert_eq!(
        current_version_for(&parsed[1], Some("26.6.2"), Some("26.6.2")),
        Some("26.6.2")
    );
}

#[test]
fn accepts_softwareupdate_labels_with_non_breaking_spaces() {
    let parsed = parse_updates(SAMPLE_WITH_NBSP);
    assert_eq!(parsed.len(), 3);
    assert!(valid_label(&parsed[0].label));
    assert!(valid_label(&parsed[1].label));
    assert!(valid_label(&parsed[2].label));
    assert_eq!(parsed[1].label, "macOS\u{a0}Tahoe\u{a0}26.7.5-25G450");
    assert_eq!(parsed[1].version, "26.7.5");
    assert_eq!(parsed[2].version, "27.3.1");
    assert!(parsed[1].restart);
    assert!(parsed[2].restart);
}

#[test]
fn builds_current_versions_for_macos_and_safari() {
    let parsed = parse_updates(SAMPLE_WITH_NBSP);
    let safari = build_update(parsed[0].clone(), Some("26.6.2"), false).expect("safari builds");
    assert_eq!(safari.app.name, "Safari");
    assert_eq!(
        safari.app.version.as_ref().map(ToString::to_string),
        Some("26.6.2".to_owned())
    );
    assert_eq!(
        safari.app.reported_versions.installer.as_deref(),
        Some("26.6.2")
    );
    let tahoe = build_update(parsed[1].clone(), Some("26.6.2"), false).expect("tahoe builds");
    assert_eq!(tahoe.app.name, "macOS\u{a0}Tahoe\u{a0}26.7.5");
    assert_eq!(
        tahoe.app.version.as_ref().map(ToString::to_string),
        Some("26.6.2".to_owned())
    );
    let missing = build_update(parsed[2].clone(), None, false).expect("missing builds");
    assert!(missing.app.version.is_none());
    assert!(missing.app.reported_versions.installer.is_none());
}

#[test]
fn reads_safari_version_from_info_plist() {
    let path = std::env::temp_dir().join(format!(
        "chipacabra-safari-info-{}.plist",
        std::process::id()
    ));
    std::fs::write(
        &path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleShortVersionString</key><string>26.6.2</string>
</dict></plist>"#,
    )
    .expect("plist writes");
    assert_eq!(
        read_bundle_short_version(Path::new(&path)),
        Some("26.6.2".to_owned())
    );
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        read_bundle_short_version(Path::new("/definitely/missing/Info.plist")),
        None
    );
}

#[test]
fn rejects_unsafe_labels() {
    assert!(valid_label("macOS Sequoia 15.2-24C101"));
    assert!(valid_label("Command Line Tools for Xcode-16.2"));
    assert!(valid_label("macOS\u{a0}27.3.1-26C91"));
    assert!(!valid_label("-rf"));
    assert!(!valid_label("bad\"label"));
    assert!(!valid_label("bad;label"));
    assert!(!valid_label(""));
}
