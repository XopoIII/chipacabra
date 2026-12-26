//! Adaptive 3-zone rendering of the terminal UI (Rail + Workspace + Inspector).

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, TableState};

use super::app::App;
use super::i18n::t;
use super::model::{HitMap, Phase, Section};

mod activity;
mod apps;
mod brand_ui;
mod cleanup;
mod inspector;
mod modals;
mod overlays;
mod rail;
#[cfg(test)]
mod screenshot_export;
mod sections;
mod self_update;
mod settings;
#[cfg(test)]
mod tests;
mod toolbar;
mod updates;

/// Spinner frames while a background operation runs.
pub(super) const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Minimum terminal width for the left Navigation Rail.
const WIDE_RAIL_WIDTH: u16 = 96;
/// Minimum terminal width for the right live Inspector split-pane.
const WIDE_INSPECTOR_WIDTH: u16 = 122;

/// Renders one frame of the terminal UI and populates `hits` for mouse interaction.
pub(super) fn draw(frame: &mut Frame, app: &App, table_state: &mut TableState, hits: &mut HitMap) {
    hits.clear();
    let area = frame.area();
    let theme = app.theme();

    // Paint base canvas background (no-op in Terminal ANSI mode since bg_base == Reset).
    frame.render_widget(Block::default().style(theme.base_style()), area);

    let [main_area, footer_area] =
        Layout::vertical([Constraint::Min(8), Constraint::Length(2)]).areas(area);

    let use_rail = area.width >= WIDE_RAIL_WIDTH;
    let use_inspector = app.show_inspector() && area.width >= WIDE_INSPECTOR_WIDTH;

    if use_rail && use_inspector {
        let [rail_area, work_area, insp_area] = Layout::horizontal([
            Constraint::Length(24),
            Constraint::Min(48),
            Constraint::Length(38),
        ])
        .areas(main_area);
        rail::draw_rail(frame, rail_area, app, hits);
        draw_workspace(frame, work_area, app, table_state, hits);
        inspector::draw_inspector(frame, insp_area, app, hits);
    } else if use_rail {
        let [rail_area, work_area] =
            Layout::horizontal([Constraint::Length(24), Constraint::Min(40)]).areas(main_area);
        rail::draw_rail(frame, rail_area, app, hits);
        draw_workspace(frame, work_area, app, table_state, hits);
    } else {
        let [tabs_area, work_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(6)]).areas(main_area);
        rail::draw_top_tabs(frame, tabs_area, app, hits);
        draw_workspace(frame, work_area, app, table_state, hits);
    }

    draw_footer(frame, footer_area, app);

    // Layer modals in priority order (lowest to highest).
    if let Some(detail) = app.detail() {
        overlays::draw_detail(frame, area, app, detail, hits);
    }
    if let Some(modal) = app.quarantine_modal() {
        overlays::draw_quarantine(frame, area, app, modal, hits);
    }
    if let Some(modal) = app.doctor_modal() {
        overlays::draw_doctor(frame, area, app, modal, hits);
    }
    if let Some(modal) = app.settings_modal() {
        settings::draw_settings(frame, area, app, modal, hits);
    }
    if let Some(modal) = app.self_update_modal() {
        self_update::draw_self_update(frame, area, app, modal, hits);
    }
    if let Some(state) = app.learn_state() {
        modals::draw_learn(frame, area, app, state, hits);
    }
    if let Some(modal) = app.uninstall_modal() {
        modals::draw_uninstall(frame, area, app, modal, hits);
    }
    if let Some(confirm) = app.confirm_state() {
        overlays::draw_confirm(frame, area, app, confirm, hits);
    }
}

/// Draws the central workspace: toolbar + optional alert banner + active section body.
fn draw_workspace(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let banner = toolbar::active_banner(app);
    let body_area = if let Some((text, is_error)) = banner {
        let [tool_area, banner_area, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(4),
        ])
        .areas(area);
        toolbar::draw_toolbar(frame, tool_area, app, hits);
        toolbar::draw_banner(frame, banner_area, app, &text, is_error);
        body
    } else {
        let [tool_area, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).areas(area);
        toolbar::draw_toolbar(frame, tool_area, app, hits);
        body
    };

    if app.phase() == Phase::Checking {
        updates::draw_checking(frame, body_area, app);
        return;
    }
    if app.phase() == Phase::Uninstalling {
        updates::draw_uninstalling(frame, body_area, app);
        return;
    }
    match app.section() {
        Section::Updates | Section::System => {
            updates::draw_body(frame, body_area, app, table_state, hits);
        }
        section => sections::draw_body(frame, body_area, app, table_state, section, hits),
    }
}

/// Human-readable localized phase label.
fn phase_label(app: &App) -> &'static str {
    let locale = app.locale();
    match app.phase() {
        Phase::Checking => t(locale, "phase.checking"),
        Phase::Ready => t(locale, "phase.ready"),
        Phase::Installing => t(locale, "phase.installing"),
        Phase::Uninstalling => t(locale, "phase.uninstalling"),
        Phase::Cleaning => t(locale, "phase.cleaning"),
        Phase::Maintaining => t(locale, "phase.maintaining"),
        Phase::Fixing => t(locale, "phase.fixing"),
        Phase::Planning => t(locale, "phase.planning"),
    }
}

/// Bottom 2-line status bar + keyboard shortcuts hint.
fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let locale = app.locale();
    let [status_area, help_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);

    let (dot, dot_color) = if app.busy() {
        (SPINNER[app.ticks() % SPINNER.len()], theme.accent)
    } else if !app.errors().is_empty() || !app.failed_updates().is_empty() {
        ("●", theme.danger)
    } else {
        ("●", theme.fresh)
    };

    let status_line = Line::from(vec![
        Span::styled(format!(" {dot} "), Style::new().fg(dot_color)),
        Span::styled(phase_label(app), Style::new().fg(dot_color)),
        Span::styled(" · ", theme.muted()),
        Span::styled(app.status().to_owned(), Style::new().fg(theme.text)),
    ]);
    frame.render_widget(
        Paragraph::new(status_line).style(theme.surface_style()),
        status_area,
    );

    let mut help = t(locale, "bar.helpHint").to_owned();
    if !app.mouse_enabled() {
        help.push_str(" · ");
        help.push_str(t(locale, "bar.mouseOff"));
    }
    let help_line = Line::from(Span::styled(format!(" {help}"), theme.muted()));
    frame.render_widget(
        Paragraph::new(help_line).style(theme.surface_style()),
        help_area,
    );
}

/// Centered popup rectangle with a margin.
pub(super) fn popup_rect(area: Rect, max_width: u16, max_height: u16) -> Rect {
    let width = area.width.saturating_sub(4).min(max_width);
    let height = area.height.saturating_sub(4).min(max_height);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}
