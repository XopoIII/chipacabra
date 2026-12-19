use std::sync::mpsc;

use crate::tui::model::{Action, Phase, WorkerEvent};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use chipacabra_core::ops::CheckReport;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;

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

            meta: chipacabra_core::model::AppMeta::default(),
        },
        package: package.to_owned(),
        available: "2.0".to_owned(),
        provider: "winget".to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: chipacabra_core::model::Scope::Host,
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ready_app() -> App {
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    app.apply_event(WorkerEvent::Checked(CheckReport {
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
    }));
    app
}

#[test]
fn checked_report_populates_rows() {
    let app = ready_app();
    assert_eq!(app.phase(), Phase::Ready);
    assert_eq!(app.updates().len(), 3);
    assert_eq!(app.visible(), &[0, 1, 2]);
    assert!(app.status().contains("3 update(s)"));
}

#[test]
fn space_toggles_and_a_toggles_all_visible() {
    let mut app = ready_app();
    assert_eq!(app.on_key(key(KeyCode::Char(' '))), Action::None);
    assert!(app.is_selected(0));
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
    assert_eq!(app.visible(), &[2], "only Git matches");
    assert!(!app.should_quit());
    app.on_key(key(KeyCode::Enter));
    assert!(!app.filter_editing());
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.filter(), "");
    assert_eq!(app.visible().len(), 3);
}

#[test]
fn backspace_shortens_the_filter() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('/')));
    app.on_key(key(KeyCode::Char('z')));
    app.on_key(key(KeyCode::Char('i')));
    assert_eq!(app.visible(), &[1], "7-Zip matches");
    app.on_key(key(KeyCode::Backspace));
    assert_eq!(app.filter(), "z");
    app.on_key(key(KeyCode::Backspace));
    assert_eq!(app.visible().len(), 3);
}

#[test]
fn install_requires_selection_and_idle_phase() {
    let mut app = ready_app();
    assert_eq!(app.on_key(key(KeyCode::Char('u'))), Action::None);
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.on_key(key(KeyCode::Char('u'))), Action::Install);
    assert_eq!(app.selected_updates().len(), 1);
    app.phase = Phase::Installing;
    assert_eq!(app.on_key(key(KeyCode::Char('u'))), Action::None);
    app.on_key(key(KeyCode::Char('q')));
    assert!(!app.should_quit(), "quitting waits for the running install");
}

#[test]
fn refresh_starts_only_when_idle() {
    let mut app = ready_app();
    assert_eq!(app.on_key(key(KeyCode::Char('r'))), Action::Refresh);
    assert_eq!(app.phase(), Phase::Checking);
    assert_eq!(app.on_key(key(KeyCode::Char('r'))), Action::None);
}

#[test]
fn install_progress_updates_status_and_log() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::InstallStarted {
        done: 0,
        total: 2,
        name: "Krita".to_owned(),
    });
    assert!(app.status().contains("1/2"));
    app.apply_event(WorkerEvent::InstallFinished {
        name: "Krita".to_owned(),
        result: Ok(()),
        blockers: Vec::new(),
    });
    app.apply_event(WorkerEvent::InstallDone {
        succeeded: 1,
        failed: 0,
    });
    assert_eq!(app.phase(), Phase::Ready);
    assert!(
        app.log_tail()
            .iter()
            .any(|line| line.contains("done: Krita"))
    );
}

#[test]
fn lost_worker_returns_to_ready_with_an_error() {
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    let (tx, rx) = mpsc::channel();
    app.begin_check(rx);
    drop(tx);
    app.drain_events();
    assert_eq!(app.phase(), Phase::Ready);
    assert_ne!(app.errors().len(), 0);
}
