use std::path::PathBuf;

use chipacabra_core::config::Profile;
use chipacabra_core::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::ops::UpToDateApp;
use chipacabra_core::providers::ProviderError;

use crate::cleanup::LeftoverChoice;
use crate::keys::{up_to_date_key, update_key};
use crate::types::{CheckResults, InstallProgress, InstallSummary, UninstallSummary};
use crate::{AppEvent, CheckMode, OperationContext};

fn update(provider: &str, package: &str, name: &str) -> AppUpdate {
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(format!("test:{package}")),
            name: name.to_owned(),
            publisher: Some("Vendor".to_owned()),
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::PackageManager,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        },
        package: package.to_owned(),
        available: "2.0".to_owned(),
        provider: provider.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

fn temp_profile(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!(
        "chipacabra-app-{tag}-{}-{stamp}.toml",
        std::process::id()
    ))
}

#[test]
fn check_results_find_and_remove_targets() {
    let mut results = CheckResults::default();
    let target = update("winget", "Vendor.App", "App");
    let skipped = update("winget", "Skipped.App", "Skipped");
    let wsl = update("apt", "curl", "curl");
    let up_to_date = UpToDateApp {
        app: update("brew", "krita", "Krita").app,
        provider: "brew".to_owned(),
        source: Some("krita".to_owned()),
    };
    results.updates.push(target.clone());
    results.skipped.push(skipped.clone());
    results.wsl_packages.push(wsl.clone());
    results.up_to_date.push(up_to_date.clone());

    assert_eq!(
        results
            .find_target(&update_key(&target))
            .map(|found| found.package),
        Some("Vendor.App".to_owned())
    );
    assert_eq!(
        results
            .find_target(&update_key(&skipped))
            .map(|found| found.package),
        Some("Skipped.App".to_owned())
    );
    assert_eq!(
        results
            .find_target(&update_key(&wsl))
            .map(|found| found.package),
        Some("curl".to_owned())
    );
    let up_key = up_to_date_key("brew", Some("krita"), up_to_date.app.entry_id.as_str());
    assert_eq!(
        results.find_target(&up_key).map(|found| found.app.name),
        Some("Krita".to_owned())
    );

    results.remove_target(&update_key(&target));
    results.remove_target(&up_key);
    assert!(results.find_target(&update_key(&target)).is_none());
    assert!(results.find_target(&up_key).is_none());
    assert_eq!(results.updates.len(), 0);
    assert_eq!(results.up_to_date.len(), 0);

    results.upsert_up_to_date(up_to_date.clone());
    results.upsert_up_to_date(up_to_date);
    assert_eq!(results.up_to_date.len(), 1);
}

#[test]
fn check_results_extend_keeps_sync_error() {
    let mut results = CheckResults::default();
    let mut more = CheckResults::default();
    more.updates.push(update("winget", "Vendor.App", "App"));
    more.sync_error = Some("sync failed".to_owned());
    results.extend(more);
    assert_eq!(results.updates.len(), 1);
    assert_eq!(results.sync_error.as_deref(), Some("sync failed"));
}

#[test]
fn profile_helpers_load_save_and_skip_versions() {
    let path = temp_profile("skip");
    let mut profile = Profile::default();
    let item = update("winget", "Vendor.App", "App");
    profile.skip_update(&item);
    crate::profile::save(&profile, &path).expect("profile saves");
    assert_eq!(crate::profile::load(&path).expect("loads").apps.len(), 1);

    crate::updates::skip_update(&path, &item).expect("skip saves");
    assert!(
        crate::profile::load(&path)
            .expect("loads")
            .skips_update(&item)
    );

    let changed = crate::updates::unskip_package(&path, "Vendor.App").expect("unskips");
    assert_eq!(changed, 1);
    assert!(
        !crate::profile::load(&path)
            .expect("loads")
            .skips_update(&item)
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn profile_load_with_sync_reports_missing_file_as_empty() {
    let path = temp_profile("missing");
    let (profile, error) = crate::profile::load_with_sync(&path).expect("loads empty");
    assert_eq!(profile.apps, Vec::new());
    let _ = error;
}

#[test]
fn check_silent_on_empty_profile_does_not_panic() {
    let path = temp_profile("check");
    let context = OperationContext::new();
    let result = crate::updates::check_silent(&path, CheckMode::Wsl, &context);
    assert!(result.is_ok());
}

#[test]
fn removal_finds_targets_and_builds_provider_plans() {
    let mut results = CheckResults::default();
    let scoop = {
        let mut item = update("scoop", "ripgrep", "ripgrep");
        item.provider = "scoop".to_owned();
        item
    };
    results.updates.push(scoop.clone());
    results.up_to_date.push(UpToDateApp {
        app: update("brew", "krita", "Krita").app,
        provider: "brew".to_owned(),
        source: Some("krita".to_owned()),
    });

    let found = crate::removal::find_uninstall_target(&results, "ripgrep").expect("finds by name");
    assert_eq!(found.package, "ripgrep");
    let found =
        crate::removal::find_uninstall_target(&results, "Krita").expect("finds up-to-date by name");
    assert_eq!(found.provider, "brew");
    assert!(crate::removal::find_uninstall_target(&results, "missing").is_err());
    assert!(crate::removal::find_uninstall_target(&results, "winget:ripgrep").is_err());

    let plan = crate::removal::plan_uninstall(&scoop).expect("plans scoop removal");
    assert_eq!(plan.method, "Scoop package");
    assert_eq!(plan.command.as_deref(), Some("scoop uninstall ripgrep"));
    assert!(!plan.auto_cleanup);

    let batch = crate::removal::plan_uninstall_batch(&[scoop]).expect("batch plan");
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].key, "scoop:ripgrep");
}

#[test]
fn uninstall_summary_converts_core_outcome() {
    let outcome = chipacabra_core::uninstall::UninstallOutcome {
        command: Some("unins000.exe".to_owned()),
        removed_paths: vec![PathBuf::from("/tmp/app")],
        removed_registry_keys: vec!["HKLM/App".to_owned()],
        kept_paths: vec![PathBuf::from("/tmp/kept")],
        warnings: vec!["warning".to_owned()],
    };
    let summary = UninstallSummary::from_outcome("key".to_owned(), "App", outcome);
    assert_eq!(summary.key, "key");
    assert_eq!(summary.name, "App");
    assert_eq!(summary.command.as_deref(), Some("unins000.exe"));
    assert_eq!(summary.removed_paths, vec!["/tmp/app"]);
    assert_eq!(summary.removed_registry_keys, vec!["HKLM/App"]);
    assert_eq!(summary.kept_paths, vec!["/tmp/kept"]);
    assert_eq!(summary.warnings, vec!["warning"]);
}

#[test]
fn maintenance_plan_lists_known_actions() {
    let actions = crate::cleanup::maintenance_plan(&["brew".to_owned()]);
    assert!(actions.iter().any(|action| action.id == "brew.cleanup"));
    assert!(actions.iter().all(|action| action.provider == "brew"));
    let providers = crate::cleanup::default_maintenance_providers();
    assert!(providers.iter().any(|provider| provider == "storage"));
    assert!(providers.iter().any(|provider| provider == "chipacabra"));
}

#[test]
fn cleanup_choice_and_events_serialize() {
    let choice = LeftoverChoice {
        id: "leftover:1".to_owned(),
        name: "Leftover".to_owned(),
        allow_risky: false,
    };
    let json = serde_json::to_value(&choice).expect("serializes");
    assert_eq!(json["id"], "leftover:1");
    let parsed: LeftoverChoice = serde_json::from_value(json).expect("deserializes");
    assert_eq!(parsed, choice);

    let event = AppEvent::InstallProgress(InstallProgress {
        done: 0,
        total: 1,
        key: "winget:App".to_owned(),
        name: "App".to_owned(),
        package: "App".to_owned(),
    });
    let json = serde_json::to_value(&event).expect("event serializes");
    assert_eq!(json["type"], "installProgress");
    assert_eq!(json["done"], 0);
}

#[test]
fn install_helpers_classify_blockers_and_summaries() {
    assert!(crate::install::error_allows_blockers(
        &ProviderError::CommandFailed {
            program: "winget".to_owned(),
            status: "failed".to_owned(),
            stderr: "busy".to_owned(),
        }
    ));
    assert!(!crate::install::error_allows_blockers(
        &ProviderError::Timeout
    ));
    let summary = InstallSummary::default();
    assert_eq!(summary.succeeded, 0);
    assert!(!summary.cancelled);
}

#[test]
fn cleanup_batch_honours_pre_cancelled_context() {
    let context = OperationContext::new();
    context.cancel();
    let items = vec![LeftoverChoice {
        id: "leftover:1".to_owned(),
        name: "Leftover".to_owned(),
        allow_risky: false,
    }];
    let summary = crate::cleanup::clean_leftovers(&items, &context, &mut crate::ignore_event);
    assert!(summary.cancelled);
    assert_eq!(summary.results, Vec::new());

    let empty =
        crate::cleanup::clean_leftovers(&[], &OperationContext::new(), &mut crate::ignore_event);
    assert!(!empty.cancelled);
    assert_eq!(empty.results, Vec::new());
}

#[test]
fn settings_sync_info_and_blocker_helpers_are_safe() {
    let info = crate::settings::sync_info();
    let _ = info;
    assert_eq!(crate::updates::describe_blockers(&[]), "");
    assert!(crate::updates::close_blockers(&[]).is_ok());
}

#[test]
fn diagnostics_and_settings_validate_inputs() {
    let error = crate::settings::schedule_enable(
        std::path::Path::new("cpc"),
        std::path::Path::new("apps.toml"),
        "not-a-time",
        chipacabra_core::automation::ScheduleMode::Notify,
    );
    assert!(error.is_err());
    let report = crate::DoctorFixReport::default();
    assert_eq!(report.fixed, Vec::<String>::new());
    let checks = crate::diagnostics::doctor_checks();
    assert_ne!(checks, Vec::new());
}
