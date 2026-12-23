use super::CheckReport;
use super::collect;
use super::learn_github;
use super::split_inventory;
use super::split_skipped;
use super::unmanaged_apps;
use super::unmanaged_apps_with_updates;
use super::up_to_date_apps;
use crate::config::{AppRule, Profile};
use crate::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use crate::providers::{Provider, ProviderCheck, ProviderError};

struct Partial;

impl Provider for Partial {
    fn id(&self) -> &'static str {
        "partial"
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        ProviderCheck {
            updates: vec![AppUpdate {
                app: InstalledApp {
                    entry_id: EntryId::new("test"),
                    name: "Test".to_owned(),
                    publisher: None,
                    version: None,
                    reported_versions: ReportedVersions::default(),
                    source: InstallSource::PackageManager,
                    install: InstallInfo::default(),
                    uninstall: None,

                    meta: crate::model::AppMeta::default(),
                },
                package: "test".to_owned(),
                available: "2.0".to_owned(),
                provider: "partial".to_owned(),
                source: None,
                current_released: None,
                available_released: None,
                release_notes: None,
                release_url: None,
                scope: crate::model::Scope::Host,
            }],
            errors: vec![ProviderError::Unavailable("one rule failed".to_owned())],
            leftovers: Vec::new(),
            hints: std::collections::BTreeMap::new(),
        }
    }
}

#[test]
fn keeps_updates_when_a_provider_reports_partial_errors() {
    let mut report = CheckReport::default();
    collect(&Partial, &[], &mut report);
    assert_eq!(report.updates.len(), 1);
    assert_eq!(report.errors.len(), 1);
}

#[test]
fn separates_skipped_updates_from_active_ones() {
    let skipped_update = Partial.check(&[]).updates.remove(0);
    let active_update = AppUpdate {
        available: "3.0".to_owned(),
        ..skipped_update.clone()
    };
    let mut profile = Profile::default();
    profile.skip_update(&skipped_update);
    let (skipped, active) = split_skipped(&profile, vec![skipped_update, active_update]);
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].available, "2.0");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].available, "3.0");
}

#[test]
fn separates_orphans_from_live_inventory() {
    let live = InstalledApp {
        entry_id: EntryId::new("live"),
        name: "Krita".to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo::default(),
        uninstall: None,
        meta: crate::model::AppMeta::default(),
    };
    let mut orphan = live.clone();
    orphan.entry_id = EntryId::new("orphan");
    orphan.name = "Gone App".to_owned();
    orphan.meta.orphaned = true;
    let mut stale_duplicate = orphan.clone();
    stale_duplicate.entry_id = EntryId::new("stale");
    stale_duplicate.name = "Krita".to_owned();
    let (apps, blocked) = split_inventory(vec![live, orphan, stale_duplicate]);
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].entry_id, EntryId::new("live"));
    assert!(blocked.contains("gone app"));
    assert!(!blocked.contains("krita"));
}

fn scanned(source: InstallSource, name: &str) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("id:{name}")),
        name: name.to_owned(),
        publisher: None,
        version: Some(crate::version::AppVersion::parse("1.0")),
        reported_versions: ReportedVersions::default(),
        source,
        install: InstallInfo::default(),
        uninstall: None,
        meta: crate::model::AppMeta::default(),
    }
}

#[test]
fn lists_managed_apps_without_updates_as_up_to_date() {
    let profile = Profile {
        apps: vec![AppRule {
            name: "Tracked".to_owned(),
            provider: "github".to_owned(),
            id: "owner/repo".to_owned(),
            pin: None,
            asset: None,
            silent_args: None,
            sha256: None,
            skip: Vec::new(),
            auto: false,
            assets: std::collections::BTreeMap::new(),
            distro: None,
        }],
        policy: crate::policy::Policy::default(),
    };
    let tracked = scanned(InstallSource::WindowsRegistry, "Tracked");
    let loose = scanned(InstallSource::WindowsRegistry, "Loose");
    let up_to_date = up_to_date_apps(
        &profile,
        &[loose.clone(), tracked],
        &[],
        &[],
        std::slice::from_ref(&loose),
    );
    assert_eq!(up_to_date.len(), 1);
    assert_eq!(up_to_date[0].app.name, "Tracked");
    assert_eq!(up_to_date[0].provider, "github");
    assert_eq!(up_to_date[0].source.as_deref(), Some("owner/repo"));
}

#[test]
fn reports_only_apps_no_provider_or_rule_covers() {
    let profile = Profile {
        apps: vec![AppRule {
            name: "Tracked".to_owned(),
            provider: "github".to_owned(),
            id: "owner/repo".to_owned(),
            pin: None,
            asset: None,
            silent_args: None,
            sha256: None,
            skip: Vec::new(),
            auto: false,
            assets: std::collections::BTreeMap::new(),
            distro: None,
        }],
        policy: crate::policy::Policy::default(),
    };
    let apps = vec![
        scanned(InstallSource::WindowsRegistry, "Tracked"),
        scanned(InstallSource::WindowsRegistry, "Loose App"),
    ];
    let unmanaged = unmanaged_apps(&profile, &apps);
    assert_eq!(unmanaged.len(), 1);
    assert_eq!(unmanaged[0].name, "Loose App");
}

#[cfg(windows)]
#[test]
fn treats_self_managed_windows_components_as_covered() {
    let mut office = scanned(InstallSource::WindowsRegistry, "Microsoft Office");
    office.publisher = Some("Microsoft Corporation".to_owned());
    let loose = scanned(InstallSource::WindowsRegistry, "Loose App");
    let profile = Profile::default();
    let unmanaged = unmanaged_apps(&profile, &[office.clone(), loose.clone()]);
    assert_eq!(unmanaged.len(), 1);
    assert_eq!(unmanaged[0].name, "Loose App");
    let up_to_date = up_to_date_apps(
        &profile,
        &[office, loose.clone()],
        &[],
        &[],
        std::slice::from_ref(&loose),
    );
    assert_eq!(up_to_date.len(), 1);
    assert_eq!(up_to_date[0].app.name, "Microsoft Office");
    assert_eq!(up_to_date[0].provider, "office");
}

#[test]
fn excludes_apps_already_offered_or_skipped_from_unmanaged() {
    let profile = Profile::default();
    let update = Partial.check(&[]).updates.remove(0);
    let apps = vec![update.app.clone()];
    assert!(unmanaged_apps_with_updates(&profile, &apps, &[update], &[]).is_empty());

    let skipped = Partial.check(&[]).updates.remove(0);
    assert!(unmanaged_apps_with_updates(&profile, &apps, &[], &[skipped]).is_empty());
}

#[test]
fn learn_with_explicit_repo_preserves_other_fields() {
    let mut profile = Profile {
        apps: vec![AppRule {
            name: "Krita".to_owned(),
            provider: "github".to_owned(),
            id: "old/repo".to_owned(),
            pin: Some("1.0".to_owned()),
            asset: Some("-setup.exe".to_owned()),
            silent_args: Some("/S".to_owned()),
            sha256: Some("abc".to_owned()),
            skip: vec!["2.0".to_owned()],
            auto: false,
            assets: std::collections::BTreeMap::new(),
            distro: None,
        }],
        policy: crate::policy::Policy::default(),
    };
    let result = learn_github(&mut profile, &[], "Krita", Some("KDE/krita"), None, None)
        .expect("explicit repo never searches");
    assert_eq!(result.repo, "KDE/krita");
    assert!(!result.matched);
    assert_eq!(profile.apps.len(), 1);
    assert_eq!(profile.apps[0].id, "KDE/krita");
    assert_eq!(profile.apps[0].pin.as_deref(), Some("1.0"));
    assert_eq!(profile.apps[0].skip, vec!["2.0".to_owned()]);
}
