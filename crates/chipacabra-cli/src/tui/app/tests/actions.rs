use chipacabra_core::model::{
    AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::ops::UpToDateApp;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::{key, ready_app, update};
use crate::tui::model::{HitMap, HitTarget};

#[test]
fn x_uninstalls_all_selected_updates_while_u_only_installs() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char(' ')));
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Char(' ')));
    assert_eq!(app.selected_count(), 2);
    app.on_key(key(KeyCode::Char('x')));
    let modal = app.uninstall_modal().expect("uninstall preview opens");
    assert_eq!(modal.plans.len(), 2);
}

#[test]
fn select_all_visible_includes_wsl_updates() {
    let mut app = ready_app();
    let mut wsl = update("curl", "curl");
    wsl.scope = Scope::Wsl {
        distro: "Ubuntu".to_owned(),
    };
    app.results.updates.push(wsl);
    app.on_key(key(KeyCode::Char('a')));
    assert_eq!(app.selected_count(), 4);
}

#[test]
fn narrowing_filter_drops_hidden_selections() {
    let mut app = ready_app();
    app.on_key(key(KeyCode::Char('a')));
    assert_eq!(app.selected_count(), 3);
    app.on_key(key(KeyCode::Char('/')));
    for ch in "krita".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    assert_eq!(app.updates_visible().len(), 1);
    assert_eq!(app.selected_count(), 1);
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.selected_count(), 1);
}

#[test]
fn filter_matches_name_or_package_only() {
    let mut app = ready_app();
    app.results.updates[0].app.version = Some(chipacabra_core::version::AppVersion::parse("9.9.9"));
    app.results.updates[0].provider = "brew".to_owned();
    app.on_key(key(KeyCode::Char('/')));
    for ch in "9.9.9".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    assert_eq!(app.updates_visible().len(), 0);
    app.on_key(key(KeyCode::Esc));
    app.on_key(key(KeyCode::Char('/')));
    for ch in "brew".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    assert_eq!(app.updates_visible().len(), 0);
    app.on_key(key(KeyCode::Esc));
    app.on_key(key(KeyCode::Char('/')));
    for ch in "kde.krita".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    assert_eq!(app.updates_visible().len(), 1);
}

#[test]
fn app_rows_use_localizable_kind_keys() {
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
    let rows = app.apps_visible();
    assert_eq!(rows[0].kind, "apps.kindUpToDate");
}

#[test]
fn mouse_clicks_dispatch_and_dismiss_modals() {
    let mut app = ready_app();
    app.prefs.mouse_enabled = true;
    app.hit_map = HitMap {
        list_area: Rect::new(0, 0, 20, 10),
        inspector_area: Rect::default(),
        modal_area: Rect::default(),
        targets: vec![(Rect::new(1, 1, 10, 1), HitTarget::TertiaryAction)],
    };
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 1,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.uninstall_modal().is_some());
    app.on_key(key(KeyCode::Esc));

    app.on_key(key(KeyCode::Char('d')));
    assert!(app.doctor_modal().is_some());
    app.hit_map.modal_area = Rect::new(10, 5, 20, 10);
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 1,
        row: 1,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.doctor_modal().is_none());
}
