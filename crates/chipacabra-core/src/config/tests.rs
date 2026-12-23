use std::collections::BTreeMap;

use super::{AppRule, Profile};
use crate::model::AppUpdate;

fn rule(name: &str) -> AppRule {
    AppRule {
        name: name.to_owned(),
        provider: "github".to_owned(),
        id: "owner/repo".to_owned(),
        pin: None,
        asset: Some("-setup.exe".to_owned()),
        silent_args: Some("/S".to_owned()),
        sha256: None,
        skip: Vec::new(),
        auto: false,
        assets: BTreeMap::new(),
        distro: None,
    }
}

#[test]
fn parses_a_minimal_profile() {
    let profile: Profile = toml::from_str(
        r#"
        [[apps]]
        name = "7-Zip"
        provider = "winget"
        id = "7zip.7zip"
        "#,
    )
    .expect("profile should parse");

    assert_eq!(profile.apps.len(), 1);
    assert_eq!(profile.apps[0].provider, "winget");
    assert_eq!(profile.apps[0].pin, None);
    assert_eq!(profile.apps[0].asset, None);
}

#[test]
fn round_trips_through_a_file() {
    let dir = std::env::temp_dir().join(format!("chipacabra-profile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    let path = dir.join("apps.toml");
    let mut profile = Profile::default();
    profile.upsert(rule("Krita"));

    profile.save(&path).expect("profile saves");
    let loaded = Profile::load(&path).expect("profile loads");

    assert_eq!(loaded.apps.len(), 1);
    assert_eq!(loaded.apps[0].asset.as_deref(), Some("-setup.exe"));
    std::fs::remove_dir_all(dir).expect("temp dir cleans up");
}

#[test]
fn finds_a_rule_by_name_and_provider() {
    let mut profile = Profile::default();
    profile.upsert(rule("Krita"));
    assert!(profile.find("Krita", "github").is_some());
    assert!(profile.find("Krita", "winget").is_none());
}

#[test]
fn upsert_replaces_the_same_name_and_provider() {
    let mut profile = Profile::default();
    profile.upsert(rule("Krita"));
    let mut replacement = rule("Krita");
    replacement.id = "other/repo".to_owned();
    profile.upsert(replacement);

    assert_eq!(profile.apps.len(), 1);
    assert_eq!(profile.apps[0].id, "other/repo");
}

fn update(name: &str, provider: &str, package: &str, available: &str) -> AppUpdate {
    use crate::model::{
        AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
    };
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(package),
            name: name.to_owned(),
            publisher: None,
            version: Some(crate::version::AppVersion::parse("1.0")),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::PackageManager,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        },
        package: package.to_owned(),
        available: available.to_owned(),
        provider: provider.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

#[test]
fn skipped_versions_are_withheld_until_another_version() {
    let mut profile = Profile::default();
    let first = update("Krita", "winget", "KDE.Krita", "6.0");
    profile.skip_update(&first);
    assert!(profile.skips_update(&first));
    assert!(!profile.skips_update(&update("Krita", "winget", "KDE.Krita", "6.1")));
    assert_eq!(profile.apps[0].skip, vec!["6.0".to_owned()]);

    assert_eq!(profile.unskip_package("kde.krita"), 1);
    assert!(!profile.skips_update(&first));
}

#[test]
fn unskip_update_removes_only_the_restored_version() {
    let mut profile = Profile::default();
    let first = update("Krita", "github", "owner/repo", "6.0");
    let second = update("Krita", "github", "owner/repo", "6.1");
    profile.skip_update(&first);
    profile.skip_update(&second);
    assert!(profile.unskip_update(&first));
    assert!(!profile.skips_update(&first));
    assert!(profile.skips_update(&second));
    assert_eq!(profile.apps[0].skip, vec!["6.1".to_owned()]);
    assert!(!profile.unskip_update(&first));
}

#[test]
fn auto_flag_allows_only_matching_rules_and_providers() {
    let krita = update("Krita", "winget", "KDE.Krita", "6.0");
    let mut profile = Profile::default();
    assert!(!profile.allows_auto(&krita));
    let mut rule = rule("Krita");
    rule.provider = "winget".to_owned();
    rule.id = "KDE.Krita".to_owned();
    rule.auto = true;
    profile.upsert(rule);
    assert!(profile.allows_auto(&krita));
    assert!(!profile.allows_auto(&update("Krita", "brew", "krita", "6.0")));
    assert!(!profile.allows_auto(&update("Other", "winget", "Other.App", "2.0")));
}

#[test]
fn skipping_preserves_existing_rule_fields() {
    let mut profile = Profile::default();
    profile.upsert(rule("Krita"));
    profile.skip_update(&update("Krita", "github", "owner/repo", "6.0"));
    assert_eq!(profile.apps.len(), 1);
    assert_eq!(profile.apps[0].id, "owner/repo");
    assert_eq!(profile.apps[0].asset.as_deref(), Some("-setup.exe"));
    assert_eq!(profile.apps[0].skip, vec!["6.0".to_owned()]);
}

#[test]
fn selects_assets_by_platform_and_round_trips_map() {
    use super::{platform_key, platform_os};
    let mut rule = rule("Krita");
    rule.asset = Some("legacy-asset".to_owned());
    assert_eq!(rule.asset_pattern(), Some("legacy-asset"));
    rule.assets
        .insert(platform_os().to_owned(), "os-asset".to_owned());
    assert_eq!(rule.asset_pattern(), Some("os-asset"));
    rule.assets
        .insert(platform_key(), "exact-arch-asset".to_owned());
    assert_eq!(rule.asset_pattern(), Some("exact-arch-asset"));

    let profile = Profile {
        apps: vec![rule],
        ..Profile::default()
    };
    let text = toml::to_string_pretty(&profile).expect("serializes");
    let parsed: Profile = toml::from_str(&text).expect("parses");
    assert_eq!(parsed.apps[0].asset_pattern(), Some("exact-arch-asset"));
}

#[test]
fn distro_rules_skip_and_replace_within_their_scope() {
    use crate::model::Scope;

    let mut profile = Profile::default();
    let mut update = update("Tool", "wsl", "tool", "2.0");
    update.scope = Scope::Wsl {
        distro: "Ubuntu".to_owned(),
    };
    profile.skip_update(&update);
    assert_eq!(profile.apps.len(), 1);
    assert_eq!(profile.apps[0].distro.as_deref(), Some("Ubuntu"));
    assert!(profile.skips_update(&update));

    let mut other_distro = update.clone();
    other_distro.scope = Scope::Wsl {
        distro: "Debian".to_owned(),
    };
    assert!(!profile.skips_update(&other_distro));
    let mut host = update.clone();
    host.scope = Scope::Host;
    assert!(!profile.skips_update(&host));

    let mut ubuntu = rule("Tool");
    ubuntu.provider = "github".to_owned();
    ubuntu.id = "owner/ubuntu".to_owned();
    ubuntu.distro = Some("Ubuntu".to_owned());
    let mut debian = ubuntu.clone();
    debian.id = "owner/debian".to_owned();
    debian.distro = Some("Debian".to_owned());
    profile.upsert(ubuntu);
    profile.upsert(debian);
    assert_eq!(profile.apps.len(), 3);
}

#[test]
fn profile_policy_round_trips_and_defaults_to_legacy_behaviour() {
    let default_profile: Profile = toml::from_str("apps = []\n").expect("legacy profile");
    assert!(default_profile.policy.is_default());
    let profile: Profile = toml::from_str(
        "apps = []\n[policy]\nauto_cooldown_days = 7\nauto_major_upgrades = false\nsecurity_advisories = true\n",
    )
    .expect("policy profile");
    assert_eq!(profile.policy.auto_cooldown_days, Some(7));
    assert_eq!(profile.policy.auto_major_upgrades, Some(false));
    assert_eq!(profile.policy.security_advisories, Some(true));
    let text = toml::to_string_pretty(&profile).expect("serializes");
    assert!(text.contains("[policy]"));
    let parsed: Profile = toml::from_str(&text).expect("parses");
    assert_eq!(parsed.policy, profile.policy);
}
