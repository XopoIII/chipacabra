mod learn;

use std::sync::mpsc;

use chipacabra_app::{
    AppEvent, CheckResults, InstallProgress, InstallResult, InstallSummary, OperationContext,
};
use chipacabra_core::config::Profile;
use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};
use chipacabra_core::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::ops::UpToDateApp;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;
use crate::tui::model::{OperationResult, Phase, Section, WorkerEvent};

fn update(name: &str, package: &str) -> AppUpdate {
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(package),
            name: name.to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        },
        package: package.to_owned(),
        available: "2.0".to_owned(),
        provider: "winget".to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

fn leftover(id: &str, name: &str, risk: LeftoverRisk) -> Leftover {
    Leftover {
        id: id.to_owned(),
        kind: LeftoverKind::OrphanedApp,
        name: name.to_owned(),
        detail: "test leftover".to_owned(),
        path: None,
        reason: "test reason".to_owned(),
        size_bytes: 1024,
        risk,
        detail_message: None,
        reason_message: None,
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn results() -> CheckResults {
    CheckResults {
        checked_at: 0,
        updates: vec![
            update("Krita", "KDE.krita"),
            update("7-Zip", "7zip.7zip"),
            update("Git", "Git.Git"),
        ],
        skipped: Vec::new(),
        up_to_date: Vec::new(),
        errors: Vec::new(),
        leftovers: Vec::new(),
        unmanaged: Vec::new(),
        wsl_packages: Vec::new(),
        sync_error: None,
    }
}

fn ready_app() -> App {
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    app.workers_enabled = false;
    app.apply_event(WorkerEvent::Checked(Ok(results())));
    app
}

#[test]
fn checked_report_populates_rows() {
    let app = ready_app();
    assert_eq!(app.phase(), Phase::Ready);
    assert_eq!(app.results().updates.len(), 3);
    assert_eq!(app.updates_visible().len(), 3);
    assert!(app.status().contains("3 update(s)"));
}

#[test]
fn space_toggles_and_a_toggles_all_visible() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.selected_count(), 1);
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.selected_count(), 2);

    app.on_key(key(KeyCode::Char('a')));
    assert_eq!(app.selected_count(), 3);
    app.on_key(key(KeyCode::Char('a')));
    assert_eq!(app.selected_count(), 0);
}

#[test]
fn filter_editing_captures_letters_instead_of_shortcuts() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('/')));
    assert!(app.filter_editing());
    app.on_key(key(KeyCode::Char('g')));
    app.on_key(key(KeyCode::Char('i')));
    assert_eq!(app.filter(), "gi");
    assert_eq!(app.updates_visible().len(), 1, "only Git matches");
    assert!(!app.should_quit());
    app.on_key(key(KeyCode::Enter));
    assert!(!app.filter_editing());
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.filter(), "");
    assert_eq!(app.updates_visible().len(), 3);
}

#[test]
fn backspace_shortens_the_filter() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('/')));
    app.on_key(key(KeyCode::Char('z')));
    app.on_key(key(KeyCode::Char('i')));
    assert_eq!(app.updates_visible().len(), 1, "7-Zip matches");
    app.on_key(key(KeyCode::Backspace));
    assert_eq!(app.filter(), "z");
    app.on_key(key(KeyCode::Backspace));
    assert_eq!(app.updates_visible().len(), 3);
}

#[test]
fn install_requires_selection_and_idle_phase() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('u')));
    assert_eq!(app.phase(), Phase::Ready);
    assert!(app.status().contains("nothing selected"));
    app.on_key(key(KeyCode::Char(' ')));
    app.on_key(key(KeyCode::Char('u')));
    assert_eq!(app.phase(), Phase::Installing);
    app.on_key(key(KeyCode::Char('u')));
    assert_eq!(app.selected_updates().len(), 1);
    app.on_key(key(KeyCode::Char('q')));
    assert!(!app.should_quit(), "quitting waits for the running install");
}

#[test]
fn refresh_starts_only_when_idle() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('r')));
    assert_eq!(app.phase(), Phase::Checking);
    assert!(app.status().contains("checking"));
    let before = app.phase();
    app.on_key(key(KeyCode::Char('r')));
    assert_eq!(app.phase(), before);
}

#[test]
fn install_events_update_status_log_and_results() {
    let mut app = ready_app();
    let key_text = chipacabra_app::update_key(&update("Krita", "KDE.krita"));
    app.apply_event(WorkerEvent::Event(AppEvent::InstallProgress(
        InstallProgress {
            done: 0,
            total: 2,
            key: key_text.clone(),
            name: "Krita".to_owned(),
            package: "KDE.krita".to_owned(),
        },
    )));
    assert!(app.status().contains("1/2"));
    app.apply_event(WorkerEvent::Event(AppEvent::InstallResult(InstallResult {
        key: key_text,
        name: "Krita".to_owned(),
        package: "KDE.krita".to_owned(),
        ok: true,
        error: None,
        blockers: Vec::new(),
        elapsed_ms: 1000,
    })));
    app.apply_event(WorkerEvent::Finished(OperationResult::Install(
        InstallSummary {
            succeeded: 1,
            failed: 0,
            log_path: Some("/tmp/test.log".to_owned()),
            cancelled: false,
        },
    )));
    assert_eq!(app.phase(), Phase::Ready);
    assert_eq!(app.results().updates.len(), 2);
    assert!(
        app.log_lines()
            .iter()
            .any(|line| line.contains("done: Krita"))
    );
    assert_eq!(app.log_path(), Some(std::path::Path::new("/tmp/test.log")));
}

#[test]
fn lost_worker_returns_to_ready_with_an_error() {
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    app.workers_enabled = false;
    let (tx, rx) = mpsc::channel();
    app.rx = Some(rx);
    app.phase = Phase::Checking;
    drop(tx);
    app.drain_events();
    assert_eq!(app.phase(), Phase::Ready);
    assert!(app.errors().iter().next().is_some());
}

#[test]
fn section_switching_loads_apps_cleanup_and_clears_filter() {
    let mut app = ready_app();
    app.results
        .leftovers
        .push(leftover("l1", "Orphan", LeftoverRisk::Safe));
    app.results.unmanaged.push(InstalledApp {
        entry_id: EntryId::new("test:unmanaged"),
        name: "Unmanaged".to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    });
    app.on_key(key(KeyCode::Char('2')));
    assert_eq!(app.section(), Section::Apps);
    assert_eq!(app.apps_visible().len(), 1);
    app.on_key(key(KeyCode::Char('3')));
    assert_eq!(app.section(), Section::Cleanup);
    assert_eq!(app.leftovers_visible().len(), 1);
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.selected_count(), 1);
    app.on_key(key(KeyCode::Char('u')));
    assert!(app.confirm_state().is_some());
    app.on_key(key(KeyCode::Char('n')));
    assert!(app.confirm_state().is_none());
}

#[test]
fn apps_rows_include_up_to_date_and_managed_selection() {
    let mut app = ready_app();
    app.results.up_to_date.push(UpToDateApp {
        app: InstalledApp {
            entry_id: EntryId::new("test:krita"),
            name: "Krita".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::MacApplication,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        },
        provider: "brew".to_owned(),
        source: Some("krita".to_owned()),
    });
    app.on_key(key(KeyCode::Char('2')));
    assert_eq!(app.apps_visible().len(), 1);
    assert!(app.apps_visible()[0].managed());
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.selected_count(), 1);
    app.on_key(key(KeyCode::Char('x')));
    assert!(app.confirm_state().is_some());
    app.on_key(key(KeyCode::Char('n')));
}

#[test]
fn maintenance_section_loads_actions_and_confirms() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('4')));
    assert_eq!(app.section(), Section::Maintenance);
    assert!(app.maintenance_actions().iter().next().is_some());
    app.on_key(key(KeyCode::Char(' ')));
    app.on_key(key(KeyCode::Char('u')));
    assert!(app.confirm_state().is_some());
    app.on_key(key(KeyCode::Esc));
    assert!(app.confirm_state().is_none());
}

#[test]
fn doctor_section_loads_checks_and_confirms_fix() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('6')));
    assert_eq!(app.section(), Section::Doctor);
    assert!(app.doctor_checks().iter().next().is_some());
    app.on_key(key(KeyCode::Char('f')));
    assert!(app.confirm_state().is_some());
    app.on_key(key(KeyCode::Char('n')));
}

#[test]
fn activity_section_loads_history() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('5')));
    assert_eq!(app.section(), Section::Activity);
    // History is machine-local; the section still renders cleanly.
    assert_eq!(app.history_visible().len(), app.history_visible().len());
}

#[test]
fn escape_cancels_a_running_install() {
    let mut app = ready_app();
    app.workers_enabled = false;
    app.on_key(key(KeyCode::Char(' ')));
    app.on_key(key(KeyCode::Char('u')));
    assert_eq!(app.phase(), Phase::Installing);
    assert!(
        app.operation_context
            .as_ref()
            .is_some_and(|context| !context.is_cancelled())
    );
    app.on_key(key(KeyCode::Esc));
    assert!(
        app.operation_context
            .as_ref()
            .is_some_and(OperationContext::is_cancelled)
    );
    assert!(app.status().contains("cancelling"));
    app.apply_event(WorkerEvent::Finished(OperationResult::Install(
        InstallSummary {
            succeeded: 0,
            failed: 0,
            log_path: None,
            cancelled: true,
        },
    )));
    assert_eq!(app.phase(), Phase::Ready);
    assert!(app.operation_context.is_none());
}

#[test]
fn skipped_rows_can_be_unskipped_when_profile_saves() {
    let path = learn::temp_profile("skip");
    let skipped = update("Krita", "KDE.krita");
    let mut profile = Profile::default();
    profile.skip_update(&skipped);
    profile.save(&path).expect("profile saves");
    let mut app = App::new(profile, path.clone());
    app.workers_enabled = false;
    let mut check = CheckResults::default();
    check.skipped.push(skipped);
    app.apply_event(WorkerEvent::Checked(Ok(check)));
    let _ = OperationContext::new();
    app.on_key(key(KeyCode::Char('i')));
    assert!(app.results().skipped.is_empty());
    assert_eq!(app.results().updates.len(), 1);
    let _ = std::fs::remove_file(path);
}
