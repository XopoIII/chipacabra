use std::collections::BTreeMap;

use chipacabra_core::self_update::{AvailableUpdate, ManifestAsset, ReleaseManifest};
use ratatui::crossterm::event::KeyCode;

use super::{key, ready_app};
use crate::tui::app::self_update::SelfUpdateModal;
use crate::tui::model::WorkerEvent;

use super::super::App;

fn assert_no_errors(app: &App) {
    let expected: &[String] = &[];
    assert_eq!(app.errors(), expected);
}

fn available_update() -> AvailableUpdate {
    AvailableUpdate {
        manifest: ReleaseManifest {
            schema: 1,
            version: "0.20.0".to_owned(),
            published_at: Some("2026-12-20T00:00:00Z".to_owned()),
            assets: BTreeMap::new(),
            gui_assets: BTreeMap::new(),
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
fn automatic_check_error_is_only_logged() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::SelfUpdateChecked(Err("offline".to_owned())));
    assert_no_errors(&app);
    assert!(app.available_self_update().is_none());
    assert!(app.self_update_modal().is_none());
    assert!(
        app.log_lines
            .iter()
            .any(|line| line.contains("self-update check failed"))
    );
}

#[test]
fn available_update_is_cached_and_opens_from_settings() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(Some(available_update()))));
    assert_eq!(
        app.available_self_update().map(AvailableUpdate::version),
        Some("0.20.0")
    );

    app.on_key(key(KeyCode::Char('s')));
    assert!(app.settings_modal().is_some());
    app.on_key(key(KeyCode::Enter));
    assert!(app.settings_modal().is_none(), "Settings closes");
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Available { update }) if update.version() == "0.20.0"
    ));
}

#[test]
fn manual_check_results_update_modal_state() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('U')));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Checking)
    ));
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(None)));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::UpToDate)
    ));
    app.apply_event(WorkerEvent::SelfUpdateChecked(Err(
        "bad signature".to_owned()
    )));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Error(message)) if message == "bad signature"
    ));
    app.on_key(key(KeyCode::Char('r')));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Checking)
    ));
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(Some(available_update()))));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Available { .. })
    ));
}

#[test]
fn install_transitions_through_progress_to_installed() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(Some(available_update()))));
    app.on_key(key(KeyCode::Char('U')));
    app.on_key(key(KeyCode::Enter));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Downloading {
            downloaded: 0,
            total: Some(2048),
            version,
        }) if version == "0.20.0"
    ));

    app.on_key(key(KeyCode::Esc));
    assert!(
        matches!(
            app.self_update_modal(),
            Some(SelfUpdateModal::Downloading { .. })
        ),
        "busy modal ignores close"
    );

    app.apply_event(WorkerEvent::SelfUpdateProgress {
        downloaded: 1024,
        total: Some(2048),
    });
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Downloading {
            downloaded: 1024,
            total: Some(2048),
            ..
        })
    ));

    app.apply_event(WorkerEvent::SelfUpdateProgress {
        downloaded: 2048,
        total: Some(2048),
    });
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Installing { version }) if version == "0.20.0"
    ));

    app.apply_event(WorkerEvent::SelfUpdateInstalled(Ok(())));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Installed { version }) if version == "0.20.0"
    ));
    assert!(app.available_self_update().is_none());
    assert!(app.status().contains("restart"));
}

#[test]
fn install_error_is_shown_in_modal_and_close_works_afterwards() {
    let mut app = ready_app();
    app.apply_event(WorkerEvent::SelfUpdateChecked(Ok(Some(available_update()))));
    app.on_key(key(KeyCode::Char('U')));
    app.on_key(key(KeyCode::Char('i')));
    app.apply_event(WorkerEvent::SelfUpdateInstalled(Err(
        "checksum mismatch".to_owned()
    )));
    assert!(matches!(
        app.self_update_modal(),
        Some(SelfUpdateModal::Error(message)) if message == "checksum mismatch"
    ));
    assert_no_errors(&app);
    app.on_key(key(KeyCode::Esc));
    assert!(app.self_update_modal().is_none());
}
