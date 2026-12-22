//! Interactive terminal UI built on ratatui.

mod app;
mod model;
mod ui;
mod worker;

use std::time::Duration;

use anyhow::Result;
use chipacabra_core::config::Profile;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::widgets::TableState;

use app::App;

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
    let result = event_loop(&mut terminal, profile, profile_path, sync_error);
    ratatui::restore();
    result
}

/// Draws frames, reads keys and drains background events.
fn event_loop(
    terminal: &mut DefaultTerminal,
    profile: Profile,
    profile_path: &std::path::Path,
    sync_error: Option<String>,
) -> Result<()> {
    let mut app = App::new(profile, profile_path.to_path_buf());
    if let Some(error) = sync_error {
        app.set_sync_error(error);
    }
    let mut table_state = TableState::default();
    app.start_check();
    loop {
        let visible = app.visible_count();
        table_state.select((visible > 0).then_some(app.cursor().min(visible.saturating_sub(1))));
        terminal.draw(|frame| ui::draw(frame, &app, &mut table_state))?;
        app.tick();
        if event::poll(FRAME_INTERVAL)? {
            handle_terminal_event(&mut app)?;
        }
        app.drain_events();
        if app.should_quit() {
            break;
        }
    }
    if let Some(path) = app.log_path() {
        println!("log: {}", path.display());
    }
    Ok(())
}

/// Reads one terminal event and dispatches key presses.
fn handle_terminal_event(app: &mut App) -> Result<()> {
    let Event::Key(key) = event::read()? else {
        return Ok(());
    };
    if key.kind != KeyEventKind::Press {
        return Ok(());
    }
    app.on_key(key);
    Ok(())
}
