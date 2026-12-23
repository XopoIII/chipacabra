//! Interactive terminal UI built on ratatui.

mod app;
mod format;
mod i18n;
mod model;
mod theme;
mod ui;
mod worker;

use std::io::stdout;
use std::time::Duration;

use anyhow::Result;
use chipacabra_core::config::Profile;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::widgets::TableState;

use app::App;
use model::HitMap;

/// How often the event loop wakes up to poll worker events and redraw.
const FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Runs the interactive UI until the user quits.
///
/// # Errors
/// Returns an error when the terminal cannot be initialized or drawing fails.
pub(super) fn run(
    profile_path: &std::path::Path,
    profile: Profile,
    sync_error: Option<String>,
) -> Result<()> {
    let mut terminal = ratatui::try_init()?;
    let mut app = App::new(profile, profile_path.to_path_buf());
    if let Some(error) = sync_error {
        app.set_sync_error(error);
    }
    if app.mouse_enabled()
        && let Err(error) = execute!(stdout(), EnableMouseCapture)
    {
        app.set_mouse_error(Some(error.to_string()));
    }
    let result = event_loop(&mut terminal, &mut app);
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    if let Some(path) = app.log_path() {
        println!("log: {}", path.display());
    }
    result
}

/// Draws frames, reads keyboard/mouse events and drains background events.
fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    let mut table_state = TableState::default();
    let mut hits = HitMap::default();
    app.start_check();
    loop {
        let visible = app.visible_count();
        table_state.select((visible > 0).then_some(app.cursor().min(visible.saturating_sub(1))));
        terminal.draw(|frame| ui::draw(frame, app, &mut table_state, &mut hits))?;
        app.hit_map = hits.clone();
        app.tick();
        if event::poll(FRAME_INTERVAL)? {
            loop {
                handle_terminal_event(app)?;
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        if let Some(enabled) = app.take_mouse_change() {
            let capture = if enabled {
                execute!(stdout(), EnableMouseCapture)
            } else {
                execute!(stdout(), DisableMouseCapture)
            };
            match capture {
                Ok(()) => app.set_mouse_error(None),
                Err(error) => app.set_mouse_error(Some(error.to_string())),
            }
        }
        app.drain_events();
        if app.should_quit() {
            break;
        }
    }
    Ok(())
}

/// Leaves the alternate screen to ask for administrator authorisation, then restores the UI.
pub(super) fn authorize_privileged() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if chipacabra_core::linux_privilege::sudo_cached() {
            return Ok(());
        }
        ratatui::restore();
        let result =
            chipacabra_core::linux_privilege::authorize().map_err(|error| error.to_string());
        let _ = ratatui::try_init();
        result
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(())
    }
}

/// Elevates selected updates when any of them needs administrator rights.
pub(super) fn authorize_updates(
    updates: &[chipacabra_core::model::AppUpdate],
) -> Result<(), String> {
    authorize_when(
        updates
            .iter()
            .any(|update| matches!(update.provider.as_str(), "linux" | "snap")),
    )
}

/// Elevates before cleaning Linux package leftovers.
pub(super) fn authorize_leftovers(
    items: &[chipacabra_app::cleanup::LeftoverChoice],
) -> Result<(), String> {
    authorize_when(items.iter().any(|item| item.id.starts_with("linux:")))
}

/// Elevates before running Linux maintenance actions.
pub(super) fn authorize_maintenance(actions: &[(String, String)]) -> Result<(), String> {
    authorize_when(actions.iter().any(|(provider, _)| provider == "linux"))
}

/// Leaves the alternate screen when `required` selects a privileged operation.
pub(super) fn authorize_when(required: bool) -> Result<(), String> {
    if required {
        authorize_privileged()
    } else {
        Ok(())
    }
}

/// Reads one terminal event and dispatches keyboard or mouse input.
fn handle_terminal_event(app: &mut App) -> Result<()> {
    match event::read()? {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            app.on_key(key);
        }
        Event::Mouse(mouse) => {
            app.on_mouse(mouse);
        }
        _ => {}
    }
    Ok(())
}
