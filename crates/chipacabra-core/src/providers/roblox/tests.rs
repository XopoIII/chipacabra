use std::path::{Path, PathBuf};

use super::{
    Flavor, Roblox, flavor, flavor_from_package, installer_url, installer_url_on,
    is_winget_package, parse_deployment, release_url,
};
use crate::model::{EntryId, InstallInfo, InstalledApp, ReportedVersions};
use crate::providers::Provider;
use crate::version::AppVersion;

const DEPLOYMENT_JSON: &str =
    r#"{"version":"0.751.0.7511602","clientVersionUpload":"version-c1f9d027352b4852"}"#;

fn app(name: &str, path: &str, version: Option<&str>) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("windows-registry:{name}")),
        name: name.to_owned(),
        publisher: Some("Roblox Corporation".to_owned()),
        version: version.map(AppVersion::parse),
        reported_versions: ReportedVersions::default(),
        source: crate::model::InstallSource::WindowsRegistry,
        install: InstallInfo {
            location: Path::new(path).parent().map(Path::to_path_buf),
            executable: Some(PathBuf::from(path)),
            exe: None,
        },
        uninstall: None,
        meta: crate::model::AppMeta::default(),
    }
}

#[test]
fn parses_the_current_deployment() {
    let deployment = parse_deployment(DEPLOYMENT_JSON).expect("valid deployment");
    assert_eq!(deployment.version, "0.751.0.7511602");
    assert_eq!(deployment.client_version_upload, "version-c1f9d027352b4852");
}

#[test]
fn rejects_invalid_deployments() {
    assert!(parse_deployment("not json").is_err());
    assert!(parse_deployment(r#"{"version":"","clientVersionUpload":"version-a"}"#).is_err());
    assert!(parse_deployment(r#"{"version":"0.751.0","clientVersionUpload":"../evil"}"#).is_err());
    assert!(parse_deployment(r#"{"version":"0.751.0","clientVersionUpload":"other-a"}"#).is_err());
    assert!(
        parse_deployment(r#"{"version":"0.751 0","clientVersionUpload":"version-a"}"#).is_err()
    );
}

#[test]
fn builds_the_versioned_installer_url() {
    assert_eq!(
        installer_url("version-c1f9d027352b4852", Flavor::Player),
        "https://setup.rbxcdn.com/version-c1f9d027352b4852-RobloxPlayerInstaller.exe"
    );
    assert_eq!(
        installer_url("version-f4c79f07a7ec40d0", Flavor::Studio),
        "https://setup.rbxcdn.com/version-f4c79f07a7ec40d0-RobloxStudioInstaller.exe"
    );
    assert_eq!(
        installer_url_on(
            "https://d19ha9ylcjiuiu.cloudfront.net",
            "version-f4c79f07a7ec40d0",
            Flavor::Studio
        ),
        "https://d19ha9ylcjiuiu.cloudfront.net/version-f4c79f07a7ec40d0-RobloxStudioInstaller.exe"
    );
}

#[test]
fn links_release_notes_by_engine_version() {
    assert_eq!(
        release_url("0.751.0.7511602").as_deref(),
        Some("https://create.roblox.com/docs/release-notes/release-notes-751")
    );
    assert_eq!(release_url("broken"), None);
    assert_eq!(release_url("0.x.1"), None);
}

#[test]
fn recognizes_player_and_studio_from_install_paths() {
    assert_eq!(
        flavor(&app(
            "Roblox Player for Me",
            r"C:\Users\Me\AppData\Local\Roblox\Versions\version-c1f9d027352b4852\RobloxPlayerBeta.exe",
            Some("0.751.0.7511602")
        )),
        Some(Flavor::Player)
    );
    assert_eq!(
        flavor(&app(
            "Roblox Studio for Me",
            r"C:\Users\Me\AppData\Local\Roblox\Versions\version-6b0e880a1a144428\RobloxStudioBeta.exe",
            Some("0.740.19.7400003")
        )),
        Some(Flavor::Studio)
    );
    assert_eq!(
        flavor(&app(
            "Unrelated",
            r"C:\Program Files\Example\Example.exe",
            Some("1.0")
        )),
        None
    );
}

#[test]
fn maps_packages_and_winget_ids() {
    assert_eq!(flavor_from_package("roblox-player"), Some(Flavor::Player));
    assert_eq!(flavor_from_package("roblox-studio"), Some(Flavor::Studio));
    assert_eq!(flavor_from_package("other"), None);
    assert!(is_winget_package("Roblox.Roblox"));
    assert!(is_winget_package("roblox.robloxstudio"));
    assert!(!is_winget_package("Roblox.SomethingElse"));
}

#[cfg(windows)]
#[test]
fn reports_managed_source_for_roblox_apps() {
    use super::{covers, managed_source};

    let player = app(
        "Roblox Player for Me",
        r"C:\Users\Me\AppData\Local\Roblox\Versions\version-c1f9d027352b4852\RobloxPlayerBeta.exe",
        Some("0.751.0.7511602"),
    );
    assert!(covers(&player));
    assert_eq!(
        managed_source(&player),
        Some(("roblox", "roblox-player".to_owned()))
    );
}

#[test]
fn empty_inventory_does_not_touch_the_network() {
    let found = Roblox.check(&[]);
    assert!(found.updates.is_empty());
    assert!(found.errors.is_empty());
}

#[test]
fn compares_deployments_by_version() {
    let installed = AppVersion::parse("0.740.19.7400003");
    let available = AppVersion::parse("0.751.0.7511598");
    assert!(installed < available);
    assert!(AppVersion::parse("0.751.0.7511602") >= AppVersion::parse("0.751.0.7511602"));
}

#[test]
fn picks_the_newest_duplicate_install() {
    use super::newest_installed;

    let old = app(
        "Roblox Studio for Me",
        r"C:\Users\Me\AppData\Local\Roblox\Versions\version-6b0e880a1a144428\RobloxStudioBeta.exe",
        Some("0.740.19.7400003"),
    );
    let new = app(
        "Roblox Studio",
        r"C:\Program Files\Roblox\Versions\version-f4c79f07a7ec40d0\RobloxStudioBeta.exe",
        Some("0.751.0.7511598"),
    );
    let picked = newest_installed(&[&old, &new]).expect("newest exists");
    assert_eq!(picked.entry_id, new.entry_id);
}
