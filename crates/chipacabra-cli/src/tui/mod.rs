//! Interactive terminal UI built on ratatui.

mod app;
mod model;
mod ui;
mod worker;

use std::time::Duration;

use anyhow::Result;
use chipacabra_core::config::Profile;
use chipacabra_core::oplog::OperationLog;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::widgets::TableState;

use app::App;
use model::Action;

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
    start_check(&mut app);
    loop {
        table_state.select((!app.visible().is_empty()).then_some(app.cursor()));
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
    match app.on_key(key) {
        Action::None => {}
        Action::Refresh => start_check(app),
        Action::Install => start_install(app),
    }
    Ok(())
}

/// Launches a background provider check.
fn start_check(app: &mut App) {
    let rx = worker::spawn_check(app.profile().clone());
    app.begin_check(rx);
}

/// Creates the operation log and launches background installation.
fn start_install(app: &mut App) {
    let updates = app.selected_updates();
    let total = updates.len();
    match OperationLog::create() {
        Ok(log) => {
            let path = log.path().to_path_buf();
            let rx = worker::spawn_install(app.profile().clone(), updates, log);
            app.begin_install(rx, total, path);
        }
        Err(error) => app.set_status(format!("cannot create operation log: {error}")),
    }
}
