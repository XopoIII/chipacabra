use std::sync::mpsc;

use crate::tui::model::{Action, Phase, WorkerEvent};
use chipacabra_core::config::Profile;
use chipacabra_core::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use chipacabra_core::ops::CheckReport;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;
use super::learn::LearnState;
use chipacabra_core::matching::{RepoCandidate, RepoMatch};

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
        wsl_packages: Vec::new(),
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

fn temp_profile(tag: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!(
        "chipacabra-tui-{tag}-{}-{stamp}.toml",
        std::process::id()
    ))
}

fn app_with_unmanaged(name: &str, path: &std::path::Path) -> App {
    let mut app = App::new(Profile::default(), path.to_path_buf());
    app.gist_push = super::learn::GistPush::Disabled;
    let app_item = InstalledApp {
        entry_id: EntryId::new(format!("test:{name}")),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,
        meta: chipacabra_core::model::AppMeta::default(),
    };
    app.apply_event(WorkerEvent::Checked(CheckReport {
        updates: Vec::new(),
        skipped: Vec::new(),
        up_to_date: Vec::new(),
        errors: Vec::new(),
        leftovers: Vec::new(),
        unmanaged: vec![app_item],
        wsl_packages: Vec::new(),
    }));
    app
}

#[test]
fn picking_a_candidate_saves_the_rule_and_refreshes() {
    let path = temp_profile("candidate");
    let mut app = app_with_unmanaged("AmneziaVPN", &path);
    app.learn = Some(LearnState::Candidates {
        app_name: "AmneziaVPN".to_owned(),
        matches: vec![RepoMatch {
            candidate: RepoCandidate {
                full_name: "amnezia-vpn/amnezia-client".to_owned(),
                description: Some("Amnezia VPN client".to_owned()),
                stars: 5000,
                archived: false,
                fork: false,
                language: Some("C++".to_owned()),
                pushed_at: Some("2026-12-01T00:00:00Z".to_owned()),
                updated_at: None,
                html_url: None,
            },
            score: 85,
        }],
        cursor: 0,
    });
    assert_eq!(app.on_key(key(KeyCode::Enter)), Action::Refresh);
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps.len(), 1);
    assert_eq!(saved.apps[0].provider, "github");
    assert_eq!(saved.apps[0].id, "amnezia-vpn/amnezia-client");
    assert!(app.learn_state().is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn manual_url_input_adds_a_rule_and_reports_invalid_links() {
    let path = temp_profile("manual");
    let mut app = app_with_unmanaged("Example", &path);
    app.learn = Some(LearnState::Manual {
        app_name: "Example".to_owned(),
        input: "not a repository".to_owned(),
        error: None,
    });
    assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
    match app.learn_state() {
        Some(LearnState::Manual { error, .. }) => assert!(error.is_some()),
        other => panic!("expected manual prompt, got {other:?}"),
    }
    app.learn = Some(LearnState::Manual {
        app_name: "Example".to_owned(),
        input: "https://github.com/owner/example/".to_owned(),
        error: None,
    });
    assert_eq!(app.on_key(key(KeyCode::Enter)), Action::Refresh);
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps[0].id, "owner/example");
    let _ = std::fs::remove_file(path);
}

#[test]
fn candidate_list_can_switch_to_manual_input() {
    let path = temp_profile("switch");
    let mut app = app_with_unmanaged("Example", &path);
    app.learn = Some(LearnState::Candidates {
        app_name: "Example".to_owned(),
        matches: vec![RepoMatch {
            candidate: RepoCandidate {
                full_name: "owner/example".to_owned(),
                description: None,
                stars: 10,
                archived: false,
                fork: false,
                language: None,
                pushed_at: None,
                updated_at: None,
                html_url: None,
            },
            score: 60,
        }],
        cursor: 0,
    });
    app.on_key(key(KeyCode::Char('u')));
    assert!(matches!(app.learn_state(), Some(LearnState::Manual { .. })));
    app.on_key(key(KeyCode::Char('o')));
    app.on_key(key(KeyCode::Char('w')));
    app.on_key(key(KeyCode::Char('n')));
    app.on_key(key(KeyCode::Char('e')));
    app.on_key(key(KeyCode::Char('r')));
    app.on_key(key(KeyCode::Char('/')));
    app.on_key(key(KeyCode::Char('r')));
    app.on_key(key(KeyCode::Char('e')));
    app.on_key(key(KeyCode::Char('p')));
    app.on_key(key(KeyCode::Char('o')));
    assert_eq!(app.on_key(key(KeyCode::Enter)), Action::Refresh);
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps[0].id, "owner/repo");
    let _ = std::fs::remove_file(path);
}
