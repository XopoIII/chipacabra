use super::{AppState, CheckView, UpdateView, resolve_profile, resolve_profile_with, update_key};
use crate::install::{InstallEvent, InstallProgress, InstallResult, install_with};
use crate::removal::UninstallSummary;
use chipacabra_core::config::Profile;
use chipacabra_core::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::providers::ProviderError;
use chipacabra_core::uninstall::UninstallOutcome;
use chipacabra_core::version::AppVersion;
use std::path::PathBuf;

fn update(name: &str, package: &str, version: Option<&str>, available: &str) -> AppUpdate {
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(format!("test:{package}")),
            name: name.to_owned(),
            publisher: None,
            version: version.map(AppVersion::parse),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::PackageManager,
            install: InstallInfo::default(),
            uninstall: None,

            meta: chipacabra_core::model::AppMeta::default(),
        },
        package: package.to_owned(),
        available: available.to_owned(),
        provider: "winget".to_owned(),
        source: Some("winget".to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

fn wsl_update(name: &str, distro: &str, package: &str) -> AppUpdate {
    let mut update = update(name, package, Some("1.0"), "2.0");
    update.provider = "wsl".to_owned();
    update.source = Some("apt".to_owned());
    update.scope = Scope::Wsl {
        distro: distro.to_owned(),
    };
    update.app.source = InstallSource::WslPackage;
    update
}

#[test]
fn resolves_default_and_explicit_profile_paths() {
    let empty = std::env::temp_dir().join("chipacabra-missing-profile-dir");
    let fallback = PathBuf::from("fallback/apps.toml");
    assert_eq!(resolve_profile_with(None, &empty, &fallback), fallback);
    assert_eq!(
        resolve_profile_with(Some(String::from("custom.toml")), &empty, &fallback),
        PathBuf::from("custom.toml")
    );
    assert_eq!(
        resolve_profile(Some(String::from("custom.toml"))),
        PathBuf::from("custom.toml")
    );
}

#[test]
fn prefers_a_local_apps_toml_in_the_current_directory() {
    let dir = std::env::temp_dir().join(format!("chipacabra-profile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    std::fs::write(dir.join("apps.toml"), "").expect("local profile writes");
    let fallback = PathBuf::from("fallback/apps.toml");
    assert_eq!(
        resolve_profile_with(None, &dir, &fallback),
        dir.join("apps.toml")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn maps_updates_to_camel_case_views() {
    let zip = update("7-Zip", "7zip.7zip", Some("26.02"), "26.06");
    let view = UpdateView::from(&zip);
    let skipped = UpdateView::from(&update("Old", "Old.App", Some("1.0"), "2.0"));
    let up_to_date = crate::UpToDateView::from_parts(
        &zip.app,
        "winget".to_owned(),
        Some("7zip.7zip".to_owned()),
    );
    let json = serde_json::to_value(&view).expect("view serializes");
    assert_eq!(
        json,
        serde_json::json!({
            "package": "7zip.7zip",
            "provider": "winget",
            "source": "winget",
            "wslDistro": null,
            "manager": null,
            "target": null,
            "name": "7-Zip",
            "publisher": null,
            "version": "26.02",
            "available": "26.06",
            "currentReleased": null,
            "availableReleased": null,
            "releaseNotes": null,
            "releaseUrl": null,
            "icon": null,
            "installPath": null,
            "executablePath": null,
            "bundleId": null,
            "installSource": "Package Manager",
            "installerVersion": null,
            "executableVersion": null,
            "origin": "application",
        })
    );

    let check = CheckView {
        updates: vec![view],
        skipped: vec![skipped],
        up_to_date: vec![up_to_date],
        wsl_apps: Vec::new(),
        errors: vec![chipacabra_core::i18n::TextMessage::new(
            "",
            "one rule failed",
        )],
        leftovers: vec![crate::LeftoverListView::from(
            &chipacabra_core::leftovers::Leftover {
                id: "shortcut:c:\\gone.lnk".to_owned(),
                kind: chipacabra_core::leftovers::LeftoverKind::BrokenShortcut,
                name: "Gone".to_owned(),
                detail: "missing".to_owned(),
                path: Some(PathBuf::from(r"C:\Gone.lnk")),
                reason: "target missing".to_owned(),
                size_bytes: 12,
                risk: chipacabra_core::leftovers::LeftoverRisk::Safe,
                detail_message: None,
                reason_message: None,
            },
        )],
        unmanaged: vec![crate::UnmanagedView {
            name: "Loose App".to_owned(),
            reason: "no source".to_owned(),
            reason_message: chipacabra_core::i18n::TextMessage::new(
                "reason.otherDefault",
                "no source",
            ),
            version: Some("1.0".to_owned()),
            publisher: Some("Loose Corp".to_owned()),
            install_path: Some("/Applications/Loose.app".to_owned()),
            icon: None,
        }],
        sync_error: None,
        check_id: 1,
        wsl_pending: false,
    };
    let json = serde_json::to_value(&check).expect("check serializes");
    assert_eq!(json["checkId"], 1);
    assert_eq!(json["wslPending"], false);
    assert_eq!(json["updates"][0]["name"], "7-Zip");
    assert_eq!(json["skipped"][0]["name"], "Old");
    assert_eq!(json["upToDate"][0]["name"], "7-Zip");
    assert_eq!(json["upToDate"][0]["source"], "7zip.7zip");
    assert_eq!(json["upToDate"][0]["key"], "uptodate:winget:7zip.7zip");
    assert_eq!(json["unmanaged"][0]["publisher"], "Loose Corp");
    assert_eq!(json["errors"][0]["fallback"], "one rule failed");
    assert_eq!(json["leftovers"][0]["kind"], "brokenShortcut");
    assert_eq!(json["leftovers"][0]["name"], "Gone");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn builds_a_portable_uninstall_plan() {
    let update = update("7-Zip", "7zip.7zip", Some("1"), "2");
    let plan = crate::removal::portable_plan(&update).expect("portable plan");
    let json = serde_json::to_value(&plan).expect("plan serializes");
    assert_eq!(json["name"], "7-Zip");
    #[cfg(target_os = "linux")]
    {
        assert_eq!(json["method"], "Manual removal");
        assert_eq!(json["autoCleanup"], false);
    }
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(json["method"], "Install directory cleanup");
        assert_eq!(json["autoCleanup"], true);
    }
    assert_eq!(json["items"], serde_json::json!([]));
}

#[test]
fn maps_wsl_updates_to_distro_scoped_views() {
    let wsl = wsl_update("curl", "Ubuntu", "curl");
    let json = serde_json::to_value(UpdateView::from(&wsl)).expect("view serializes");
    assert_eq!(json["wslDistro"], "Ubuntu");
    assert_eq!(json["manager"], "apt");
    assert_eq!(json["icon"], serde_json::Value::Null);
    assert_eq!(update_key(&wsl), "wsl:Ubuntu:apt:curl");
    assert_eq!(
        update_key(&update("7-Zip", "7zip.7zip", Some("1"), "2")),
        "winget:7zip.7zip"
    );
}

#[test]
fn includes_ecosystem_targets_in_update_keys() {
    let mut update = update("typescript", "typescript", Some("5.4.5"), "5.6.2");
    update.provider = "npm".to_owned();
    update.app.meta.ecosystem_target = Some("v20.11.0".to_owned());
    let view = UpdateView::from(&update);
    let json = serde_json::to_value(&view).expect("view serializes");
    assert_eq!(json["target"], "v20.11.0");
    assert_eq!(update_key(&update), "npm:typescript@v20.11.0");

    let mut wsl = wsl_update("typescript", "Ubuntu", "typescript");
    wsl.source = Some("npm".to_owned());
    wsl.app.meta.ecosystem_target = Some("v20.11.0".to_owned());
    assert_eq!(update_key(&wsl), "wsl:Ubuntu:npm:typescript@v20.11.0");
}

#[test]
fn app_state_ignores_stale_wsl_and_host_checks() {
    let state = AppState::default();
    let first = state.next_check_id().expect("first check id");
    let host = vec![update("7-Zip", "7zip.7zip", Some("1"), "2")];
    assert_eq!(
        state
            .replace_results(first, host, Vec::new(), Vec::new())
            .expect("host results replace"),
        Some(1)
    );
    let second = state.next_check_id().expect("second check id");
    assert_ne!(first, second);
    let wsl = vec![wsl_update("curl", "Ubuntu", "curl")];
    assert_eq!(
        state
            .append_wsl_results(first, &wsl, &[], &[])
            .expect("stale WSL results are ignored"),
        None
    );
    assert_eq!(
        state
            .replace_results(first, Vec::new(), Vec::new(), Vec::new())
            .expect("stale host results are ignored"),
        None
    );
    assert_eq!(
        state
            .replace_results(
                second,
                vec![update("Krita", "KDE.krita", Some("1"), "2")],
                Vec::new(),
                Vec::new(),
            )
            .expect("current host results replace"),
        Some(1)
    );
    assert_eq!(
        state
            .append_wsl_results(second, &wsl, &[], &[])
            .expect("current WSL results append"),
        Some(2)
    );
    let cached = state.updates.lock().expect("lock");
    assert_eq!(cached.len(), 2);
    assert_eq!(cached[1].package, "curl");
}

#[test]
fn app_state_caches_wsl_packages_for_uninstall() {
    let state = AppState::default();
    let check_id = state.next_check_id().expect("check id");
    state
        .replace_results(check_id, Vec::new(), Vec::new(), Vec::new())
        .expect("replace results");
    let package = wsl_update("tmux", "Ubuntu", "tmux");
    let key = update_key(&package);
    state
        .cache_wsl_packages(check_id, std::slice::from_ref(&package))
        .expect("cache packages");
    let found = state
        .find_uninstall_target(&key)
        .expect("finds WSL package");
    assert_eq!(found.package, "tmux");
    assert!(matches!(found.scope, Scope::Wsl { .. }));
    state
        .replace_results(check_id, Vec::new(), Vec::new(), Vec::new())
        .expect("clear cached packages");
    assert!(state.find_uninstall_target(&key).is_err());
}

#[test]
fn maps_release_dates_to_the_view() {
    let mut update = update("Zed", "ZedIndustries.Zed", Some("1.32.0"), "1.33.0");
    update.current_released = Some("2026-12-09".to_owned());
    update.available_released = Some("2026-12-16".to_owned());
    let json = serde_json::to_value(UpdateView::from(&update)).expect("view serializes");
    assert_eq!(json["currentReleased"], "2026-12-09");
    assert_eq!(json["availableReleased"], "2026-12-16");
}

#[test]
fn maps_missing_version_to_null() {
    let update = update("Tool", "Tool.Tool", None, "2.0");
    let json = serde_json::to_value(UpdateView::from(&update)).expect("view serializes");
    assert_eq!(json["version"], serde_json::Value::Null);
}

#[test]
fn serializes_install_events_in_camel_case() {
    let progress = InstallProgress {
        done: 0,
        total: 2,
        name: "7-Zip".to_owned(),
        package: "7zip.7zip".to_owned(),
        key: "winget:7zip.7zip".to_owned(),
    };
    assert_eq!(
        serde_json::to_value(&progress).expect("progress serializes"),
        serde_json::json!({
            "done": 0,
            "total": 2,
            "name": "7-Zip",
            "package": "7zip.7zip",
            "key": "winget:7zip.7zip",
        })
    );
    let result = InstallResult {
        package: "7zip.7zip".to_owned(),
        name: "7-Zip".to_owned(),
        key: "winget:7zip.7zip".to_owned(),
        ok: false,
        error: Some("denied".to_owned()),
        blockers: Vec::new(),
        elapsed_ms: 1200,
    };
    let result_json = serde_json::to_value(&result).expect("result serializes");
    assert_eq!(result_json["error"], "denied");
    assert_eq!(result_json["elapsedMs"], 1200);
}

#[test]
fn install_reports_progress_and_continues_after_failure() {
    let profile = Profile::default();
    let updates = vec![
        update("First", "First.One", Some("1.0"), "2.0"),
        update("Second", "Second.Two", None, "3.0"),
    ];
    let mut events = Vec::new();
    let mut seen = Vec::new();
    let summary = install_with(
        &profile,
        &updates,
        None,
        |_profile, update, progress| {
            seen.push(update.package.clone());
            progress(chipacabra_core::progress::ProgressEvent::stage(
                chipacabra_core::progress::InstallStage::Downloading,
            ));
            if update.package == "Second.Two" {
                Err(ProviderError::Unavailable("installer failed".to_owned()))
            } else {
                Ok(())
            }
        },
        |event| events.push(event),
    );

    assert_eq!(seen, ["First.One", "Second.Two"]);
    assert_eq!(summary.succeeded, 1);
    assert_eq!(summary.failed, 1);
    assert!(summary.log_path.is_none());
    assert_eq!(events.len(), 6);
    assert_eq!(
        events[0],
        InstallEvent::Progress(InstallProgress {
            done: 0,
            total: 2,
            name: "First".to_owned(),
            package: "First.One".to_owned(),
            key: "winget:First.One".to_owned(),
        })
    );
    assert!(matches!(&events[1], InstallEvent::Stage(stage) if stage.stage == "downloading"));
    match &events[2] {
        InstallEvent::Result(result) => {
            assert_eq!(result.package, "First.One");
            assert!(result.ok);
            assert_eq!(result.error, None);
        }
        other => panic!("unexpected event {other:?}"),
    }
    assert_eq!(
        events[3],
        InstallEvent::Progress(InstallProgress {
            done: 1,
            total: 2,
            name: "Second".to_owned(),
            package: "Second.Two".to_owned(),
            key: "winget:Second.Two".to_owned(),
        })
    );
    match &events[5] {
        InstallEvent::Result(result) => {
            assert_eq!(result.package, "Second.Two");
            assert!(!result.ok);
            assert_eq!(
                result.error.as_deref(),
                Some("provider backend is not available: installer failed")
            );
        }
        other => panic!("unexpected event {other:?}"),
    }
}

#[test]
fn builds_update_keys_and_uninstall_summaries() {
    let update = update("7-Zip", "7zip.7zip", Some("26.02"), "26.06");
    assert_eq!(update_key(&update), "winget:7zip.7zip");

    let outcome = UninstallOutcome {
        command: Some("unins000.exe /VERYSILENT".to_owned()),
        removed_paths: vec![PathBuf::from(r"C:\Program Files\7-Zip")],
        removed_registry_keys: vec![r"HKLM\Uninstall\7-Zip".to_owned()],
        kept_paths: vec![PathBuf::from(r"C:\Other")],
        warnings: vec!["left something".to_owned()],
    };
    let summary = UninstallSummary::from_outcome("winget:7zip.7zip".to_owned(), "7-Zip", outcome);
    let json = serde_json::to_value(&summary).expect("summary serializes");
    assert_eq!(json["key"], "winget:7zip.7zip");
    assert_eq!(json["name"], "7-Zip");
    assert_eq!(json["command"], "unins000.exe /VERYSILENT");
    assert_eq!(json["removedPaths"][0], r"C:\Program Files\7-Zip");
    assert_eq!(json["removedRegistryKeys"][0], r"HKLM\Uninstall\7-Zip");
    assert_eq!(json["keptPaths"][0], r"C:\Other");
    assert_eq!(json["warnings"][0], "left something");
}

#[test]
fn install_with_no_updates_is_a_no_op() {
    let mut notified = 0usize;
    let summary = install_with(
        &Profile::default(),
        &[],
        None,
        |_, _, _| Ok(()),
        |_| notified += 1,
    );
    assert_eq!(summary.succeeded, 0);
    assert_eq!(summary.failed, 0);
    assert_eq!(notified, 0);
}

#[test]
fn resolves_and_removes_up_to_date_and_skipped_uninstall_targets() {
    let state = AppState::default();
    let check_id = state.next_check_id().expect("check id");
    let skipped = update("Pinned", "Pinned.App", Some("1.0"), "2.0");
    let current = update("Ghostty", "ghostty", Some("1.2.0"), "1.2.0");
    let up_to_date = chipacabra_core::ops::UpToDateApp {
        app: current.app,
        provider: "brew".to_owned(),
        source: Some("ghostty".to_owned()),
    };
    state
        .replace_results(check_id, Vec::new(), vec![skipped], vec![up_to_date])
        .expect("replace");

    let found_skipped = state
        .find_uninstall_target("winget:Pinned.App")
        .expect("finds skipped target");
    assert_eq!(found_skipped.app.name, "Pinned");

    let found_current = state
        .find_uninstall_target("uptodate:brew:ghostty")
        .expect("finds up-to-date target");
    assert_eq!(found_current.app.name, "Ghostty");
    assert_eq!(found_current.package, "ghostty");

    state
        .remove_uninstalled("uptodate:brew:ghostty")
        .expect("removes up-to-date target");
    assert!(
        state
            .find_uninstall_target("uptodate:brew:ghostty")
            .is_err()
    );
}

#[test]
fn validates_external_urls_strictly() {
    assert_eq!(
        crate::shell::validate_external_url("https://github.com/zed-industries/zed/releases"),
        Ok("https://github.com/zed-industries/zed/releases")
    );
    assert!(crate::shell::validate_external_url("file:///etc/passwd").is_err());
    assert!(crate::shell::validate_external_url("https://example.com/a b").is_err());
    assert!(crate::shell::validate_external_url("javascript:alert(1)").is_err());
}
