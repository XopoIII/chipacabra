//! System tray / menu bar icon with the live update counter.
//!
//! The tray icon keeps the app reachable while the window is hidden, shows
//! the number of offered updates in its title (macOS/Linux panels) and
//! tooltip (Windows), and mirrors the counter in the menu label.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

/// Id of the single tray icon.
const TRAY_ID: &str = "chipacabra";
/// Menu item that shows and focuses the main window.
const MENU_OPEN: &str = "tray-open";
/// Menu item that asks the webview to run a fresh check.
const MENU_CHECK: &str = "tray-check";
/// Menu item that exits the application.
const MENU_QUIT: &str = "tray-quit";

/// Label of the tray menu item, including the offered update count.
fn check_label(count: usize) -> String {
    match count {
        0 => "Check for updates".to_owned(),
        1 => "Check for updates (1 update)".to_owned(),
        n => format!("Check for updates ({n} updates)"),
    }
}

/// Tooltip shown when hovering over the tray icon.
fn tooltip(count: usize) -> String {
    match count {
        0 => "chipacabra — up to date".to_owned(),
        1 => "chipacabra — 1 update available".to_owned(),
        n => format!("chipacabra — {n} updates available"),
    }
}

/// Menu bar title next to the icon, absent when there is nothing to offer.
fn title(count: usize) -> Option<String> {
    (count > 0).then(|| count.to_string())
}

/// State kept for updating the tray menu label.
struct TrayMenu {
    /// The "Check for updates (N)" menu item.
    check: MenuItem<tauri::Wry>,
}

/// Creates the tray icon, its menu and event handlers.
pub(crate) fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open chipacabra", true, None::<&str>)?;
    let check = MenuItem::with_id(app, MENU_CHECK, check_label(0), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit chipacabra", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &quit])?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(tooltip(0))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_OPEN => show_main(app),
            MENU_CHECK => {
                show_main(app);
                let _ = app.emit("tray-check", ());
            }
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    app.manage(TrayMenu { check });
    Ok(())
}

/// Shows, restores and focuses the main window.
fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Updates the title, tooltip and menu label with the offered update count.
pub(crate) fn set_count(app: &AppHandle, count: usize) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip(count)));
        let _ = tray.set_title(title(count).as_deref());
    }
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.check.set_text(check_label(count));
    }
}

#[cfg(test)]
mod tests {
    use super::{check_label, title, tooltip};

    #[test]
    fn formats_the_counter_in_menu_tooltip_and_title() {
        assert_eq!(check_label(0), "Check for updates");
        assert_eq!(check_label(1), "Check for updates (1 update)");
        assert_eq!(check_label(3), "Check for updates (3 updates)");
        assert_eq!(tooltip(0), "chipacabra — up to date");
        assert_eq!(tooltip(1), "chipacabra — 1 update available");
        assert_eq!(tooltip(2), "chipacabra — 2 updates available");
        assert_eq!(title(0), None);
        assert_eq!(title(1).as_deref(), Some("1"));
        assert_eq!(title(12).as_deref(), Some("12"));
    }
}
