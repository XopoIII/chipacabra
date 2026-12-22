//! Rendering of the Updates section and progress states.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Table, TableState};

use super::SPINNER;
use crate::tui::app::{App, UpdateRow, row_update};
use crate::tui::model::Phase;

/// Draws the Updates body: spinner, progress gauge or table.
pub(super) fn draw_body(frame: &mut Frame, area: Rect, app: &App, table_state: &mut TableState) {
    match app.phase() {
        Phase::Checking => draw_checking(frame, area, app),
        Phase::Installing => draw_installing(frame, area, app),
        _ => draw_table(frame, area, app, table_state),
    }
}

/// Centered spinner while providers are queried.
fn draw_checking(frame: &mut Frame, area: Rect, app: &App) {
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let text = format!("{spinner} {}", app.status());
    let paragraph = Paragraph::new(text)
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::ALL).title(" Check "));
    frame.render_widget(paragraph, area);
}

/// Progress while selected updates are installed.
fn draw_installing(frame: &mut Frame, area: Rect, app: &App) {
    let (done, total, current) = app
        .progress()
        .cloned()
        .unwrap_or_else(|| (0, 1, "preparing...".to_owned()));
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0)
    };
    let label = format!("installing {}/{}: {current}", done + 1, total);
    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::ALL).title(" Installing "))
        .gauge_style(Style::new().fg(Color::Cyan))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, area);
}

/// Table of updates with cursor highlighting and skipped rows.
fn draw_table(frame: &mut Frame, area: Rect, app: &App, table_state: &mut TableState) {
    let visible = app.updates_visible();
    if visible.is_empty() {
        let message = if app.results().updates.is_empty() && app.results().skipped.is_empty() {
            "No updates for the configured providers."
        } else {
            "No updates match the filter."
        };
        let paragraph = Paragraph::new(message)
            .alignment(Alignment::Center)
            .block(Block::default().borders(Borders::ALL).title(" Updates "));
        frame.render_widget(paragraph, area);
        return;
    }
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Application"),
        Cell::from("Installed"),
        Cell::from("Available"),
        Cell::from("Provider"),
        Cell::from("State"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .filter_map(|row| {
            let update = row_update(app.results(), *row)?;
            let key = chipacabra_app::update_key(update);
            let selected = app.is_selected(crate::tui::model::Section::Updates, &key);
            let (mark, mark_style, state) = match row {
                UpdateRow::Active(_) => (
                    if selected { "[x]" } else { "[ ]" },
                    if selected {
                        Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
                    } else {
                        Style::new().fg(Color::DarkGray)
                    },
                    "active",
                ),
                UpdateRow::Skipped(_) => (" - ", Style::new().fg(Color::DarkGray), "skipped"),
            };
            let installed = update
                .app
                .version
                .as_ref()
                .map_or_else(|| "?".to_owned(), ToString::to_string);
            let provider = update.scope.wsl_distro().map_or_else(
                || update.provider.clone(),
                |distro| format!("{}:{distro}", update.provider),
            );
            Some(Row::new(vec![
                Cell::from(mark).style(mark_style),
                Cell::from(update.app.name.clone()),
                Cell::from(installed),
                Cell::from(update.available.clone()),
                Cell::from(provider),
                Cell::from(state),
            ]))
        })
        .collect();
    let widths = [
        ratatui::layout::Constraint::Length(4),
        ratatui::layout::Constraint::Min(18),
        ratatui::layout::Constraint::Length(16),
        ratatui::layout::Constraint::Length(16),
        ratatui::layout::Constraint::Length(14),
        ratatui::layout::Constraint::Length(8),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(Block::default().borders(Borders::ALL).title(format!(
            " Updates ({} active, {} skipped) ",
            app.results().updates.len(),
            app.results().skipped.len()
        )));
    frame.render_stateful_widget(table, area, table_state);
    let _ = Span::raw("");
}
