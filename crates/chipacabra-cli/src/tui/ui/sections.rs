//! Rendering for Apps, Cleanup, Maintenance, Activity and Doctor sections.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState};

use crate::tui::app::{App, action_key};
use crate::tui::model::Section;

/// Dispatches to one section renderer.
pub(super) fn draw_body(frame: &mut Frame, area: Rect, app: &App, section: Section) {
    match section {
        Section::Apps => draw_apps(frame, area, app),
        Section::Cleanup => draw_cleanup(frame, area, app),
        Section::Maintenance => draw_maintenance(frame, area, app),
        Section::Activity => draw_activity(frame, area, app),
        Section::Doctor => draw_doctor(frame, area, app),
        Section::Updates => {}
    }
}

/// Renders a centered empty-state message inside the section border.
fn draw_empty(frame: &mut Frame, area: Rect, title: &str, message: &str) {
    let paragraph = Paragraph::new(message).alignment(Alignment::Center).block(
        Block::default()
            .borders(Borders::ALL)
            .title(title.to_owned()),
    );
    frame.render_widget(paragraph, area);
}

/// Prepares table state for the current cursor.
fn state_for(app: &App, len: usize) -> TableState {
    let mut state = TableState::default();
    state.select((len > 0).then_some(app.cursor().min(len.saturating_sub(1))));
    state
}

/// Draws the Apps table.
fn draw_apps(frame: &mut Frame, area: Rect, app: &App) {
    let visible = app.apps_visible();
    if visible.is_empty() {
        draw_empty(frame, area, " Apps ", "No applications match the filter.");
        return;
    }
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Application"),
        Cell::from("Version"),
        Cell::from("Source"),
        Cell::from("Kind"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|row| {
            let selected = row
                .key
                .as_deref()
                .is_some_and(|key| app.is_selected(Section::Apps, key));
            let (mark, style) = if !row.managed() {
                (" - ", Style::new().fg(Color::DarkGray))
            } else if selected {
                (
                    "[x]",
                    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
                )
            } else {
                ("[ ]", Style::new().fg(Color::DarkGray))
            };
            Row::new(vec![
                Cell::from(mark).style(style),
                Cell::from(row.app.name.clone()),
                Cell::from(
                    row.app
                        .version
                        .as_ref()
                        .map_or_else(|| "?".to_owned(), ToString::to_string),
                ),
                Cell::from(row.source.clone()),
                Cell::from(row.kind.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(4),
        Constraint::Min(18),
        Constraint::Length(14),
        Constraint::Length(22),
        Constraint::Length(12),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(Block::default().borders(Borders::ALL).title(format!(
            " Apps ({} up to date, {} WSL, {} no source) ",
            app.results().up_to_date.len(),
            app.results().wsl_packages.len(),
            app.results().unmanaged.len()
        )));
    let mut state = state_for(app, visible.len());
    frame.render_stateful_widget(table, area, &mut state);
}

/// Draws the Cleanup (leftovers) table.
fn draw_cleanup(frame: &mut Frame, area: Rect, app: &App) {
    let visible = app.leftovers_visible();
    if visible.is_empty() {
        draw_empty(frame, area, " Leftovers ", "No leftovers found.");
        return;
    }
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Name"),
        Cell::from("Kind"),
        Cell::from("Risk"),
        Cell::from("Size"),
        Cell::from("Reason"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|item| {
            let selected = app.is_selected(Section::Cleanup, &item.id);
            let mark = if selected { "[x]" } else { "[ ]" };
            let mark_style = if selected {
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let risk = match item.risk {
                chipacabra_core::leftovers::LeftoverRisk::Safe => "safe",
                chipacabra_core::leftovers::LeftoverRisk::Review => "review",
                chipacabra_core::leftovers::LeftoverRisk::Risky => "risky",
            };
            let risk_style = match item.risk {
                chipacabra_core::leftovers::LeftoverRisk::Safe => Style::new().fg(Color::Green),
                chipacabra_core::leftovers::LeftoverRisk::Review => Style::new().fg(Color::Yellow),
                chipacabra_core::leftovers::LeftoverRisk::Risky => Style::new().fg(Color::Red),
            };
            Row::new(vec![
                Cell::from(mark).style(mark_style),
                Cell::from(item.name.clone()),
                Cell::from(format!("{:?}", item.kind)),
                Cell::from(risk).style(risk_style),
                Cell::from(chipacabra_core::storage::human_bytes(item.size_bytes)),
                Cell::from(item.reason.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(4),
        Constraint::Min(14),
        Constraint::Length(16),
        Constraint::Length(7),
        Constraint::Length(9),
        Constraint::Min(14),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Leftovers ({}) ", visible.len())),
        );
    let mut state = state_for(app, visible.len());
    frame.render_stateful_widget(table, area, &mut state);
}

/// Draws the Maintenance actions table.
fn draw_maintenance(frame: &mut Frame, area: Rect, app: &App) {
    let visible = app.actions_visible();
    if visible.is_empty() {
        draw_empty(
            frame,
            area,
            " Maintenance ",
            "No maintenance actions available.",
        );
        return;
    }
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Action"),
        Cell::from("Provider"),
        Cell::from("Kind"),
        Cell::from("Size"),
        Cell::from("Command / paths"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|action| {
            let key = action_key(action);
            let selected = app.is_selected(Section::Maintenance, &key);
            let (mark, style) = if selected {
                (
                    "[x]",
                    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
                )
            } else {
                ("[ ]", Style::new().fg(Color::DarkGray))
            };
            let size = action
                .size_bytes
                .map_or_else(|| "?".to_owned(), chipacabra_core::storage::human_bytes);
            let detail = action
                .command
                .clone()
                .or_else(|| (!action.paths.is_empty()).then(|| action.paths.join(", ")))
                .unwrap_or_default();
            Row::new(vec![
                Cell::from(mark).style(style),
                Cell::from(action.id.clone()),
                Cell::from(action.provider.clone()),
                Cell::from(action.kind.clone()),
                Cell::from(size),
                Cell::from(detail),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(4),
        Constraint::Min(18),
        Constraint::Length(10),
        Constraint::Length(7),
        Constraint::Length(9),
        Constraint::Min(17),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Maintenance ({}) ", visible.len())),
        );
    let mut state = state_for(app, visible.len());
    frame.render_stateful_widget(table, area, &mut state);
}

/// Draws the Activity history table.
fn draw_activity(frame: &mut Frame, area: Rect, app: &App) {
    let visible = app.history_visible();
    if visible.is_empty() {
        draw_empty(frame, area, " Activity ", "No recorded operations.");
        return;
    }
    let header = Row::new(vec![
        Cell::from("Time"),
        Cell::from("Action"),
        Cell::from("Result"),
        Cell::from("Name"),
        Cell::from("Detail"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|entry| {
            let result = if entry.ok { "ok" } else { "failed" };
            let style = if entry.ok {
                Style::new().fg(Color::Green)
            } else {
                Style::new().fg(Color::Red)
            };
            Row::new(vec![
                Cell::from(entry.timestamp.to_string()),
                Cell::from(entry.action.clone()),
                Cell::from(result).style(style),
                Cell::from(entry.name.clone()),
                Cell::from(entry.detail.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(11),
        Constraint::Length(10),
        Constraint::Length(7),
        Constraint::Min(16),
        Constraint::Min(20),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Activity ({}) ", visible.len())),
        );
    let mut state = state_for(app, visible.len());
    frame.render_stateful_widget(table, area, &mut state);
}

/// Draws the Doctor diagnostics table.
fn draw_doctor(frame: &mut Frame, area: Rect, app: &App) {
    let visible = app.doctor_visible();
    if visible.is_empty() {
        draw_empty(
            frame,
            area,
            " Doctor ",
            "No diagnostic checks match the filter.",
        );
        return;
    }
    let header = Row::new(vec![
        Cell::from("Status"),
        Cell::from("Check"),
        Cell::from("Detail"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|check| {
            let (label, style) = match check.status.as_str() {
                "ok" => ("[ok]", Style::new().fg(Color::Green)),
                "warn" => ("[warn]", Style::new().fg(Color::Yellow)),
                _ => ("[fail]", Style::new().fg(Color::Red)),
            };
            Row::new(vec![
                Cell::from(label).style(style),
                Cell::from(check.label.clone()),
                Cell::from(check.detail.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(7),
        Constraint::Min(22),
        Constraint::Min(30),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Doctor ({}) ", visible.len())),
        );
    let mut state = state_for(app, visible.len());
    frame.render_stateful_widget(table, area, &mut state);
}
