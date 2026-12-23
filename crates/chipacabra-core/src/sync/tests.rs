use super::{merge_profiles, sync_profiles_in};
use crate::config::{AppRule, Profile};

fn rule(name: &str, provider: &str, id: &str) -> AppRule {
    AppRule {
        name: name.to_owned(),
        provider: provider.to_owned(),
        id: id.to_owned(),
        pin: None,
        asset: None,
        silent_args: None,
        sha256: None,
        skip: Vec::new(),
        auto: false,
        assets: std::collections::BTreeMap::new(),
        distro: None,
    }
}

fn profile(rules: Vec<AppRule>) -> Profile {
    Profile {
        apps: rules,
        ..Profile::default()
    }
}

#[test]
fn merges_additions_and_non_overlapping_fields() {
    let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
    let mut local_rule = rule("Krita", "github", "KDE/krita");
    local_rule.pin = Some("1.0".to_owned());
    let mut remote_rule = rule("Krita", "github", "KDE/krita");
    remote_rule.asset = Some("-setup.exe".to_owned());
    let local = profile(vec![local_rule, rule("App", "winget", "Vendor.App")]);
    let remote = profile(vec![remote_rule, rule("Other", "winget", "Vendor.Other")]);

    let merged = merge_profiles(&base, &local, &remote).expect("no conflicts");
    assert_eq!(merged.apps.len(), 3);
    let krita = merged
        .apps
        .iter()
        .find(|rule| rule.name == "Krita")
        .expect("krita merged");
    assert_eq!(krita.pin.as_deref(), Some("1.0"));
    assert_eq!(krita.asset.as_deref(), Some("-setup.exe"));
    assert!(merged.apps.iter().any(|rule| rule.name == "App"));
    assert!(merged.apps.iter().any(|rule| rule.name == "Other"));
}

#[test]
fn applies_deletions_when_the_other_side_is_unchanged() {
    let base = profile(vec![
        rule("Keep", "github", "Owner/keep"),
        rule("Drop", "github", "Owner/drop"),
    ]);
    let local = profile(vec![rule("Keep", "github", "Owner/keep")]);
    let remote = base.clone();
    let merged = merge_profiles(&base, &local, &remote).expect("merge succeeds");
    assert_eq!(merged.apps.len(), 1);
    assert_eq!(merged.apps[0].name, "Keep");
}

#[test]
fn reports_conflicting_edits_and_delete_edit_conflicts() {
    let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
    let mut local_rule = rule("Krita", "github", "KDE/krita");
    local_rule.pin = Some("1.0".to_owned());
    let mut remote_rule = rule("Krita", "github", "KDE/krita");
    remote_rule.pin = Some("2.0".to_owned());
    let conflicts = merge_profiles(
        &base,
        &profile(vec![local_rule]),
        &profile(vec![remote_rule]),
    )
    .expect_err("pin conflict");
    assert!(conflicts.iter().any(|line| line.contains("pin differs")));

    let mut changed = rule("Krita", "github", "KDE/krita");
    changed.asset = Some("-setup.exe".to_owned());
    let conflicts = merge_profiles(&base, &profile(vec![]), &profile(vec![changed]))
        .expect_err("delete/edit conflict");
    assert!(
        conflicts
            .iter()
            .any(|line| line.contains("edited on the other"))
    );
}

#[test]
fn unions_skipped_versions_without_duplicates() {
    let mut local = rule("Krita", "github", "KDE/krita");
    local.skip = vec!["1.0".to_owned()];
    let mut remote = rule("Krita", "github", "KDE/krita");
    remote.skip = vec!["v1.0".to_owned(), "2.0".to_owned()];
    let merged = merge_profiles(
        &profile(vec![]),
        &profile(vec![local]),
        &profile(vec![remote]),
    )
    .expect("no conflicts");
    assert_eq!(
        merged.apps[0].skip,
        vec!["1.0".to_owned(), "2.0".to_owned()]
    );
}

#[test]
fn merges_auto_flag() {
    let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
    let mut local = rule("Krita", "github", "KDE/krita");
    local.auto = true;
    let remote = rule("Krita", "github", "KDE/krita");
    let merged = merge_profiles(&base, &profile(vec![local.clone()]), &profile(vec![remote]))
        .expect("one-sided change wins");
    assert!(merged.apps[0].auto);

    let remote_also = local.clone();
    let merged = merge_profiles(&base, &profile(vec![local]), &profile(vec![remote_also]))
        .expect("same change on both sides agrees");
    assert!(merged.apps[0].auto);
}

#[test]
fn syncs_files_and_remembers_the_merged_base() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!("chipacabra-sync-{}-{stamp}", std::process::id()));
    let cache = root.join("cache");
    let local_path = root.join("local/apps.toml");
    let remote_path = root.join("shared/apps.toml");
    std::fs::create_dir_all(local_path.parent().expect("parent")).expect("dirs create");
    let mut local = Profile::default();
    local.upsert(rule("Local App", "winget", "Vendor.Local"));
    local.save(&local_path).expect("local saves");

    assert!(!remote_path.exists(), "remote path must start missing");
    let report = sync_profiles_in(&local_path, &remote_path, &cache).expect("first sync");
    assert!(report.remote_created);
    assert_eq!(report.rules, 1);
    assert_eq!(report.added, 0);
    assert!(remote_path.exists());
    let remote = Profile::load(&remote_path).expect("remote loads");
    assert_eq!(remote.apps.len(), 1);

    let mut remote_edit = remote.clone();
    remote_edit.upsert(rule("Remote App", "github", "Owner/Remote"));
    remote_edit.save(&remote_path).expect("remote saves");
    let report = sync_profiles_in(&local_path, &remote_path, &cache).expect("second sync");
    assert!(!report.remote_created);
    assert_eq!(report.added, 1);
    let merged = Profile::load(&local_path).expect("local loads");
    assert_eq!(merged.apps.len(), 2);
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn merges_per_platform_assets_by_key() {
    use super::merge_profiles;
    let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
    let mut local = rule("Krita", "github", "KDE/krita");
    local
        .assets
        .insert("macos-aarch64".to_owned(), "mac-arm".to_owned());
    let mut remote = rule("Krita", "github", "KDE/krita");
    remote
        .assets
        .insert("windows-x86_64".to_owned(), "win-x64".to_owned());
    let merged = merge_profiles(
        &base,
        &profile(vec![local.clone()]),
        &profile(vec![remote.clone()]),
    )
    .expect("different asset keys merge");
    assert_eq!(
        merged.apps[0]
            .assets
            .get("macos-aarch64")
            .map(String::as_str),
        Some("mac-arm")
    );
    assert_eq!(
        merged.apps[0]
            .assets
            .get("windows-x86_64")
            .map(String::as_str),
        Some("win-x64")
    );

    let mut conflicting = remote;
    conflicting
        .assets
        .insert("macos-aarch64".to_owned(), "mac-other".to_owned());
    let conflicts = merge_profiles(&base, &profile(vec![local]), &profile(vec![conflicting]))
        .expect_err("same key changed differently conflicts");
    assert!(
        conflicts
            .iter()
            .any(|entry| entry.contains("assets.macos-aarch64"))
    );
}

#[test]
fn merges_policy_fields_and_reports_conflicts() {
    let base = profile(vec![]);
    let mut local = profile(vec![]);
    local.policy.auto_cooldown_days = Some(7);
    local.policy.auto_major_upgrades = Some(false);
    let mut remote = profile(vec![]);
    remote.policy.auto_cooldown_days = Some(7);
    remote.policy.security_advisories = Some(true);
    let merged = merge_profiles(&base, &local, &remote).expect("policy merges");
    assert_eq!(merged.policy.auto_cooldown_days, Some(7));
    assert_eq!(merged.policy.auto_major_upgrades, Some(false));
    assert_eq!(merged.policy.security_advisories, Some(true));
    let mut conflicting = remote;
    conflicting.policy.auto_cooldown_days = Some(3);
    let conflicts =
        merge_profiles(&base, &local, &conflicting).expect_err("different policy values conflict");
    assert!(
        conflicts
            .iter()
            .any(|line| line.contains("policy.auto_cooldown_days"))
    );
}
