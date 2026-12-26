//! System tray / menu bar icon with the live update counter and selectable
//! pixel-art mascot color.
//!
//! The tray icon keeps the app reachable while the window is hidden, shows
//! the number of offered updates in its title (macOS/Linux panels) and
//! tooltip (Windows), mirrors the counter in the menu label, and updates
//! the menu bar, Dock (macOS), and window/taskbar icon live whenever the
//! user changes the mascot color or light/dark theme.

use chipacabra_core::brand::{BadgeLayout, IconColor, render_badge_rgba, render_tray_rgba};
use chipacabra_core::gui_settings;
use tauri::image::Image;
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
/// Pixel dimension used for the crisp nearest-neighbor window/taskbar icon.
const WINDOW_ICON_SIZE: u32 = 128;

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

/// Builds the platform-aligned tray icon image and whether macOS treats it as a template.
fn build_tray_icon(color: IconColor, dark_surface: bool) -> (Image<'static>, bool) {
    let is_macos = cfg!(target_os = "macos");
    let (mode, template) = color.resolve_tray(is_macos, dark_surface);
    let (rgba, side) = render_tray_rgba(is_macos, mode);
    (Image::new_owned(rgba, side, side), template)
}

/// Builds the badged window/taskbar icon image (Windows / Linux).
fn build_window_icon(color: IconColor, dark_surface: bool) -> Image<'static> {
    let mode = color.resolve_badge(dark_surface);
    let rgba = render_badge_rgba(WINDOW_ICON_SIZE, BadgeLayout::Standard, mode);
    Image::new_owned(rgba, WINDOW_ICON_SIZE, WINDOW_ICON_SIZE)
}

/// Loads the persisted mascot icon color preference, defaulting to `Auto`.
pub(crate) fn saved_icon_color() -> IconColor {
    gui_settings::load()
        .icon_color
        .as_deref()
        .map_or(IconColor::Auto, IconColor::from_key)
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
    let color = saved_icon_color();
    let (tray_icon, as_template) = build_tray_icon(color, true);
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
    builder = if as_template {
        builder.icon_templated(tray_icon)
    } else {
        builder.icon(tray_icon)
    };
    builder.build(app)?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(build_window_icon(color, true));
    }
    crate::dock_icon::apply(app, color, true);
    app.manage(TrayMenu { check });
    Ok(())
}

/// Applies a mascot icon color live to the system tray, Dock, and window icon.
pub(crate) fn apply_icon_color(app: &AppHandle, color: IconColor, dark_surface: bool) {
    let (tray_icon, as_template) = build_tray_icon(color, dark_surface);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if as_template {
            let _ = tray.set_icon_templated(Some(tray_icon));
        } else {
            let _ = tray.set_icon(Some(tray_icon));
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(build_window_icon(color, dark_surface));
    }
    crate::dock_icon::apply(app, color, dark_surface);
}

/// Returns the persisted mascot icon color key for the GUI frontend.
#[tauri::command]
pub(crate) fn get_icon_color() -> String {
    saved_icon_color().as_str().to_owned()
}

/// Persists a mascot icon color preference and updates the tray/Dock/window icons live.
#[tauri::command]
pub(crate) fn set_icon_color(
    color: String,
    dark_theme: bool,
    app: AppHandle,
) -> Result<String, String> {
    let parsed = IconColor::from_key(&color);
    let mut settings = gui_settings::load();
    settings.icon_color = Some(parsed.as_str().to_owned());
    gui_settings::save(&settings)?;
    apply_icon_color(&app, parsed, dark_theme);
    Ok(parsed.as_str().to_owned())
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
    use chipacabra_core::brand::IconColor;

    use super::{build_tray_icon, build_window_icon, check_label, title, tooltip};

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

    #[test]
    fn builds_crisp_tray_and_window_icons_for_every_preset() {
        let expected_tray_side = if cfg!(target_os = "macos") { 52 } else { 32 };
        for color in IconColor::ALL {
            let (tray, as_template) = build_tray_icon(color, true);
            assert_eq!(tray.width(), expected_tray_side);
            assert_eq!(tray.height(), expected_tray_side);
            let expected_template = cfg!(target_os = "macos") && color.is_monochrome();
            assert_eq!(as_template, expected_template);

            let win = build_window_icon(color, false);
            assert_eq!(win.width(), 128);
            assert_eq!(win.height(), 128);
        }
    }
}
