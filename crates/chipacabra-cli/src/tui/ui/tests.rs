//! Render tests for wide 3-zone, narrow responsive, modals, themes and mouse hits.

use chipacabra_app::CheckResults;
use chipacabra_core::config::Profile;
use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};
use chipacabra_core::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::ops::UpToDateApp;
use chipacabra_core::self_update::{AvailableUpdate, ManifestAsset, ReleaseManifest};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;

use super::draw;
use crate::tui::app::App;
use crate::tui::model::{HitMap, HitTarget, Section, WorkerEvent};

fn update() -> AppUpdate {
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new("KDE.krita"),
            name: "Krita".to_owned(),
            publisher: Some("KDE".to_owned()),
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        },
        package: "KDE.krita".to_owned(),
        available: "2.0".to_owned(),
        provider: "winget".to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: Some("New brushes".to_owned()),
        release_url: Some("https://example.org/krita".to_owned()),
        scope: Scope::Host,
    }
}

fn ready_app() -> App {
    ready_app_with_updates(Vec::new())
}

fn ready_app_with_updates(extra_updates: Vec<AppUpdate>) -> App {
    let mut results = CheckResults::default();
    results.updates.push(update());
    results.updates.extend(extra_updates);
    results.leftovers.push(Leftover {
        id: "leftover:1".to_owned(),
        kind: LeftoverKind::OrphanedApp,
        name: "Orphan".to_owned(),
        detail: "files are gone".to_owned(),
        path: None,
        reason: "missing files".to_owned(),
        size_bytes: 1024,
        risk: LeftoverRisk::Safe,
        detail_message: None,
        reason_message: None,
    });
    results.up_to_date.push(UpToDateApp {
        app: InstalledApp {
            entry_id: EntryId::new("test:krita"),
            name: "Krita Stable".to_owned(),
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
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    app.workers_enabled = false;
    app.set_test_locale_en();
    app.apply_event(WorkerEvent::Checked(Ok(results)));
    app
}

fn draw_text_sized(app: &App, width: u16, height: u16) -> (String, HitMap) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    let mut state = TableState::default();
    let mut hits = HitMap::default();
    terminal
        .draw(|frame| draw(frame, app, &mut state, &mut hits))
        .expect("frame draws");
    let text = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    (text, hits)
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn renders_wide_three_zone_layout_with_rail_and_inspector() {
    let app = ready_app();
    let (text, hits) = draw_text_sized(&app, 140, 36);
    assert!(text.contains("chipacabra"));
    assert!(text.contains("Krita"));
    assert!(text.contains("2.0"));
    assert!(text.contains("winget"));
    assert!(text.contains("New brushes"));
    assert_ne!(hits.targets.len(), 0);
}

#[test]
fn wide_rail_fits_large_leftover_badge() {
    let mut results = CheckResults::default();
    results.leftovers.push(Leftover {
        id: "leftover:big".to_owned(),
        kind: LeftoverKind::OrphanedApp,
        name: "Big leftover".to_owned(),
        detail: "test leftover".to_owned(),
        path: None,
        reason: "test reason".to_owned(),
        size_bytes: 610 * 1024 * 1024,
        risk: LeftoverRisk::Safe,
        detail_message: None,
        reason_message: None,
    });
    let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
    app.workers_enabled = false;
    app.set_test_locale_en();
    app.apply_event(WorkerEvent::Checked(Ok(results)));
    app.on_key(key(KeyCode::Char('4')));
    let (text, _) = draw_text_sized(&app, 140, 36);
    assert!(text.contains("610.0 MiB"));
}

#[test]
fn renders_narrow_80x24_layout_cleanly() {
    let mut app = ready_app();
    let (text, hits) = draw_text_sized(&app, 80, 24);
    assert!(text.contains("Krita"));
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::Doctor))
    );
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::Settings))
    );
    app.on_key(key(KeyCode::Char('n')));
    let (text, _) = draw_text_sized(&app, 80, 24);
    assert!(text.contains("Release notes"));
    assert!(text.contains("New brushes"));
}

#[test]
fn update_action_bar_exposes_uninstall_button() {
    let app = ready_app();
    let (_, hits) = draw_text_sized(&app, 140, 36);
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::TertiaryAction))
    );
}

#[test]
fn renders_apps_cleanup_doctor_settings_and_help_modals() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('3')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Krita Stable"));

    app.on_key(key(KeyCode::Char('4')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Orphan"));

    app.on_key(key(KeyCode::Char(' ')));
    app.on_key(key(KeyCode::Char('u')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Clean 1 leftover"));
    app.on_key(key(KeyCode::Esc));

    app.on_key(key(KeyCode::Char('d')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Environment Diagnostics"));
    app.on_key(key(KeyCode::Esc));

    app.on_key(key(KeyCode::Char('s')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Settings"));
    app.on_key(key(KeyCode::Esc));

    app.on_key(key(KeyCode::Char('?')));
    let (text, _) = draw_text_sized(&app, 130, 32);
    assert!(text.contains("Shortcuts"));
}

fn self_update() -> AvailableUpdate {
    AvailableUpdate {
        manifest: ReleaseManifest {
            schema: 1,
            version: "0.20.0".to_owned(),
            published_at: Some("2026-12-20T00:00:00Z".to_owned()),
            assets: std::collections::BTreeMap::new(),
            gui_assets: std::collections::BTreeMap::new(),
        },
        asset: ManifestAsset {
            name: "cpc-0.20.0-x86_64.zip".to_owned(),
            url: "https://github.com/Xopoiii/chipacabra/releases/download/v0.20.0/cpc.zip"
                .to_owned(),
            sha256: "00".repeat(32),
            size: Some(2048),
        },
        target: "x86_64-pc-windows-msvc".to_owned(),
    }
}

#[test]
fn system_section_renders_only_system_updates_without_skip_or_uninstall() {
    let mut linux = update();
    linux.app.name = "Linux kernel".to_owned();
    linux.package = "linux".to_owned();
    linux.provider = "linux".to_owned();
    let mut app = ready_app_with_updates(vec![linux]);
    app.on_key(key(KeyCode::Char('2')));
    let (text, hits) = draw_text_sized(&app, 140, 36);
    assert!(text.contains("Linux kernel"));
    assert!(!text.contains("Krita"));
    assert!(text.contains("System"));
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::PrimaryAction))
    );
    assert!(
        !hits
            .targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::SecondaryAction))
    );
    assert!(
        !hits
            .targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::TertiaryAction))
    );
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::Nav(Section::System)))
    );
}

#[test]
fn available_self_update_shows_banner_rail_action_and_modal() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(Some(self_update()))));
    let (text, hits) = draw_text_sized(&app, 140, 36);
    assert!(text.contains("Update available"));
    assert!(text.contains("v0.20.0"));
    assert!(
        hits.targets
            .iter()
            .any(|(_, target)| matches!(target, HitTarget::SelfUpdate))
    );
    app.on_key(key(KeyCode::Char('U')));
    let (text, _) = draw_text_sized(&app, 140, 36);
    assert!(text.contains("Self-update"));
    assert!(text.contains("0.20.0"));
    assert!(text.contains("cpc-0.20.0-x86_64.zip"));
}
