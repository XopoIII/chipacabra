use chipacabra_app::CheckResults;
use chipacabra_core::config::Profile;
use chipacabra_core::matching::{RepoCandidate, RepoMatch};
use chipacabra_core::model::{
    AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
use ratatui::crossterm::event::KeyCode;

use super::super::App;
use super::super::learn::{GistPush, LearnState};
use super::key;
use crate::tui::model::{Phase, WorkerEvent};

pub(super) fn temp_profile(tag: &str) -> std::path::PathBuf {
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
    app.workers_enabled = false;
    app.gist_push = GistPush::Disabled;
    let item = InstalledApp {
        entry_id: EntryId::new(format!("test:{name}")),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    let mut check = CheckResults::default();
    check.unmanaged.push(item);
    app.apply_event(WorkerEvent::Checked(Ok(check)));
    app
}

fn candidate(full_name: &str, score: i32) -> RepoMatch {
    RepoMatch {
        candidate: RepoCandidate {
            full_name: full_name.to_owned(),
            description: Some("Example repository".to_owned()),
            stars: 42,
            archived: false,
            fork: false,
            language: Some("Rust".to_owned()),
            pushed_at: Some("2026-12-01T00:00:00Z".to_owned()),
            updated_at: None,
            html_url: None,
        },
        score,
    }
}

#[test]
fn picking_a_candidate_saves_the_rule_and_refreshes() {
    let path = temp_profile("candidate");
    let mut app = app_with_unmanaged("AmneziaVPN", &path);
    app.on_key(key(KeyCode::Char('2')));
    app.learn = Some(LearnState::Candidates {
        app_name: "AmneziaVPN".to_owned(),
        matches: vec![candidate("amnezia-vpn/amnezia-client", 85)],
        packages: Vec::new(),
        cursor: 0,
    });
    app.on_key(key(KeyCode::Enter));
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps.len(), 1);
    assert_eq!(saved.apps[0].provider, "github");
    assert_eq!(saved.apps[0].id, "amnezia-vpn/amnezia-client");
    assert!(app.learn_state().is_none());
    assert_eq!(app.phase(), Phase::Checking);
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
    app.on_key(key(KeyCode::Enter));
    match app.learn_state() {
        Some(LearnState::Manual { error, .. }) => assert!(error.is_some()),
        other => panic!("expected manual prompt, got {other:?}"),
    }
    app.learn = Some(LearnState::Manual {
        app_name: "Example".to_owned(),
        input: "https://github.com/owner/example/".to_owned(),
        error: None,
    });
    app.on_key(key(KeyCode::Enter));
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
        matches: vec![candidate("owner/example", 60)],
        packages: Vec::new(),
        cursor: 0,
    });
    app.on_key(key(KeyCode::Char('u')));
    assert!(matches!(app.learn_state(), Some(LearnState::Manual { .. })));
    for character in "owner/repo".chars() {
        app.on_key(key(KeyCode::Char(character)));
    }
    app.on_key(key(KeyCode::Enter));
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps[0].id, "owner/repo");
    let _ = std::fs::remove_file(path);
}

#[test]
fn package_candidate_adds_a_package_rule() {
    let path = temp_profile("package");
    let mut app = app_with_unmanaged("Example", &path);
    app.learn = Some(LearnState::Candidates {
        app_name: "Example".to_owned(),
        matches: Vec::new(),
        packages: vec![chipacabra_core::ops::PackageCandidate {
            name: "Example".to_owned(),
            id: "Vendor.Example".to_owned(),
            version: Some("1.0".to_owned()),
            source: "winget".to_owned(),
        }],
        cursor: 0,
    });
    app.on_key(key(KeyCode::Enter));
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps.len(), 1);
    assert_eq!(saved.apps[0].provider, "winget");
    assert_eq!(saved.apps[0].id, "Vendor.Example");
    let _ = std::fs::remove_file(path);
}

#[test]
fn asset_prompt_saves_the_platform_asset() {
    let path = temp_profile("asset");
    let mut app = app_with_unmanaged("Example", &path);
    app.learn = Some(LearnState::Asset {
        app_name: "Example".to_owned(),
        repo: "owner/example".to_owned(),
        input: "macos-arm64.dmg".to_owned(),
        error: None,
    });
    app.on_key(key(KeyCode::Enter));
    let saved = Profile::load(&path).expect("profile saved");
    assert_eq!(saved.apps[0].id, "owner/example");
    assert_eq!(saved.apps[0].asset_pattern(), Some("macos-arm64.dmg"));
    let _ = std::fs::remove_file(path);
}
