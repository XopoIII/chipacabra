use super::{learn_github, learn_package, parse_repo_ref, parse_search_table, unmanaged_details};
use crate::config::Profile;
use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

#[test]
fn parses_github_references_and_urls() {
    assert_eq!(
        parse_repo_ref("https://github.com/amnezia-vpn/amnezia-client/"),
        Some("amnezia-vpn/amnezia-client".to_owned())
    );
    assert_eq!(
        parse_repo_ref("github.com/amnezia-vpn/amnezia-client.git"),
        Some("amnezia-vpn/amnezia-client".to_owned())
    );
    assert_eq!(
        parse_repo_ref("https://github.com/owner/repo/releases/latest?x=1"),
        Some("owner/repo".to_owned())
    );
    assert_eq!(parse_repo_ref("owner/repo"), Some("owner/repo".to_owned()));
    assert_eq!(parse_repo_ref("not a repository"), None);
    assert_eq!(parse_repo_ref("https://example.com/owner/repo"), None);
}

#[test]
fn explicit_asset_is_saved_for_the_current_platform() {
    let mut profile = Profile::default();
    learn_github(
        &mut profile,
        &[],
        "Krita",
        Some("KDE/krita"),
        Some("-arm64.dmg"),
        None,
    )
    .expect("learns");
    let rule = &profile.apps[0];
    assert_eq!(rule.asset, None);
    assert_eq!(
        rule.assets
            .get(&crate::config::platform_key())
            .map(String::as_str),
        Some("-arm64.dmg")
    );
    assert_eq!(rule.asset_pattern(), Some("-arm64.dmg"));
}

#[test]
fn parses_winget_search_rows() {
    let sample = "\
Name                Id                     Version      Source
-----------------------------------------------------------------
Discord             Discord.Discord        1.0.9275     winget
Samsung Magician    XPDDT99J9GKB5C        Unknown      msstore
No package found matching input criteria.
";
    let rows = parse_search_table(sample);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "Discord");
    assert_eq!(rows[0].id, "Discord.Discord");
    assert_eq!(rows[0].version.as_deref(), Some("1.0.9275"));
    assert_eq!(rows[0].source, "winget");
    assert_eq!(rows[1].version, None);
    assert_eq!(rows[1].source, "msstore");
}

#[test]
fn package_rules_validate_and_preserve_fields() {
    let mut profile = Profile::default();
    assert!(learn_package(&mut profile, "Discord", "winget", "Discord.Discord").is_ok());
    let rule = profile.find("Discord", "winget").expect("rule saved");
    assert_eq!(rule.id, "Discord.Discord");
    assert!(learn_package(&mut profile, "Discord", "winget", "bad id").is_err());
    assert!(learn_package(&mut profile, "Discord", "unknown", "Discord.Discord").is_err());
    assert!(profile.find("Discord", "msstore").is_none());
}

#[test]
fn unmanaged_details_include_a_reason() {
    let app = InstalledApp {
        entry_id: EntryId::new("test:loose"),
        name: "Loose App".to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo::default(),
        uninstall: None,
        meta: crate::model::AppMeta::default(),
    };
    let details = unmanaged_details(&Profile::default(), &[app]);
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].name, "Loose App");
    assert_ne!(details[0].reason, "");
}
