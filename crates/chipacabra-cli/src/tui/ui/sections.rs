//! Shared section helpers and dispatcher for Apps, Cleanup and Activity.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, TableState};

use super::{activity, apps, cleanup};
use crate::tui::app::App;
use crate::tui::model::{HitMap, HitTarget, Section};

/// Dispatches to one section renderer.
pub(super) fn draw_body(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    section: Section,
    hits: &mut HitMap,
) {
    match section {
        Section::Apps => apps::draw_apps(frame, area, app, table_state, hits),
        Section::Cleanup => cleanup::draw_cleanup(frame, area, app, table_state, hits),
        Section::Activity => activity::draw_activity(frame, area, app, table_state, hits),
        Section::Updates | Section::System => {}
    }
}

/// Renders a centered empty-state message inside a rounded section border.
pub(super) fn draw_empty(frame: &mut Frame, area: Rect, app: &App, title: &str, message: &str) {
    let theme = app.theme();
    let paragraph = Paragraph::new(Line::from(Span::styled(message, theme.muted())))
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(title.to_owned()),
        );
    frame.render_widget(paragraph, area);
}

/// Registers mouse hit regions for visible rows of a bordered table.
pub(super) fn register_table_hits(
    area: Rect,
    offset: usize,
    total: usize,
    has_checkbox: bool,
    hits: &mut HitMap,
) {
    hits.list_area = area;
    let inner = Rect::new(
        area.x.saturating_add(1),
        area.y.saturating_add(2),
        area.width.saturating_sub(2),
        area.height.saturating_sub(3),
    );
    for vis_row in 0..usize::from(inner.height) {
        let idx = offset + vis_row;
        if idx >= total {
            break;
        }
        let y = inner.y.saturating_add(vis_row as u16);
        hits.push(Rect::new(inner.x, y, inner.width, 1), HitTarget::Row(idx));
        if has_checkbox {
            hits.push(
                Rect::new(inner.x, y, 6.min(inner.width), 1),
                HitTarget::RowCheck(idx),
            );
        }
    }
}
