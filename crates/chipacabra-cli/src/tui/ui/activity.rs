//! Rendering of the Activity history section.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Row, Table, TableState};

use super::sections::{draw_empty, register_table_hits};
use crate::tui::app::App;
use crate::tui::format;
use crate::tui::i18n::t;
use crate::tui::model::HitMap;

/// Draws the Activity history table with human-readable timestamps.
pub(super) fn draw_activity(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let visible = app.history_visible();
    if visible.is_empty() {
        draw_empty(
            frame,
            area,
            app,
            &format!(" {} ", t(locale, "nav.activity")),
            t(locale, "activity.empty"),
        );
        return;
    }
    let header = Row::new(vec![
        Cell::from(t(locale, "activity.colTime")),
        Cell::from(t(locale, "activity.colAction")),
        Cell::from(t(locale, "activity.colResult")),
        Cell::from(t(locale, "activity.colName")),
        Cell::from(t(locale, "activity.colDetail")),
    ])
    .style(theme.muted().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|entry| {
            let (result, style) = if entry.ok {
                (
                    format!("✓ {}", t(locale, "activity.ok")),
                    Style::new().fg(theme.fresh),
                )
            } else {
                (
                    format!("✗ {}", t(locale, "activity.failed")),
                    Style::new().fg(theme.danger),
                )
            };
            Row::new(vec![
                Cell::from(format::format_timestamp(entry.timestamp)).style(theme.muted()),
                Cell::from(entry.action.clone()).style(Style::new().fg(theme.accent)),
                Cell::from(result).style(style),
                Cell::from(entry.name.clone()).style(Style::new().fg(theme.text_strong)),
                Cell::from(entry.detail.clone()).style(theme.muted()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(17),
        Constraint::Length(10),
        Constraint::Length(9),
        Constraint::Min(16),
        Constraint::Min(18),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(theme.row_highlight())
        .highlight_symbol("▸ ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(format!(
                    " {} ({}) ",
                    t(locale, "nav.activity"),
                    visible.len()
                )),
        );
    frame.render_stateful_widget(table, area, table_state);
    register_table_hits(area, table_state.offset(), visible.len(), false, hits);
}
