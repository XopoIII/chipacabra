//! Rendering of the Updates section, scan/install progress and action bar.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Gauge, Paragraph, Row, Table, TableState,
};

use super::SPINNER;
use crate::tui::app::{App, UpdateRow, row_update};
use crate::tui::format::{self, VersionBump};
use crate::tui::i18n::{Locale, t, t_fmt};
use crate::tui::model::{HitMap, HitTarget, Phase, Section};

/// Draws the Updates body: scan card, install gauge or grouped/flat table + action bar.
pub(super) fn draw_body(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    match app.phase() {
        Phase::Checking => draw_checking(frame, area, app),
        Phase::Installing => draw_installing(frame, area, app),
        _ => draw_table_with_bar(frame, area, app, table_state, hits),
    }
}

/// Scan progress card with gauge and recent stage log.
pub(super) fn draw_checking(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let locale = app.locale();
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border_focus))
        .style(theme.surface_style())
        .title(format!(" {spinner} {} ", t(locale, "updates.scanTitle")));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 3 {
        return;
    }
    let [gauge_area, _, log_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(inner);

    let pct = app.check_percent();
    let gauge = Gauge::default()
        .gauge_style(Style::new().fg(theme.accent).bg(theme.bg_elevated))
        .ratio(f64::from(pct) / 100.0)
        .label(format!("{pct}%  {}", app.status()));
    frame.render_widget(gauge, gauge_area);

    let stage_lines: Vec<Line> = app
        .check_stages()
        .iter()
        .rev()
        .take(usize::from(log_area.height))
        .map(|(p, label)| {
            Line::from(vec![
                Span::styled(format!("  {p:>3}%  "), Style::new().fg(theme.accent)),
                Span::styled(label.clone(), theme.muted()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(stage_lines), log_area);
}

/// Progress card while selected updates are installed.
fn draw_installing(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let locale = app.locale();
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let (done, total, current) = app
        .progress()
        .cloned()
        .unwrap_or_else(|| (0, 1, "preparing...".to_owned()));
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0)
    };
    let elapsed = app
        .stage_elapsed_secs()
        .map_or_else(String::new, |s| format!(" ({})", format::format_elapsed(s)));
    let stage = app
        .install_stage()
        .map_or_else(String::new, |s| format!(" · {s}"));
    let label = format!("{}/{total} {current}{stage}{elapsed}", done + 1);
    let gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(format!(
                    " {spinner} {} ",
                    t(locale, "updates.installingTitle")
                )),
        )
        .gauge_style(Style::new().fg(theme.accent).bg(theme.bg_elevated))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, area);
}

/// Progress card while selected applications are uninstalled.
pub(super) fn draw_uninstalling(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let locale = app.locale();
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let (done, total, current) = app
        .progress()
        .cloned()
        .unwrap_or_else(|| (0, 1, "preparing...".to_owned()));
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0)
    };
    let elapsed = app
        .stage_elapsed_secs()
        .map_or_else(String::new, |s| format!(" ({})", format::format_elapsed(s)));
    let shown = if total == 0 { 0 } else { (done + 1).min(total) };
    let label = format!("{shown}/{total} {current}{elapsed}");
    let gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.danger))
                .style(theme.surface_style())
                .title(format!(
                    " {spinner} {} ",
                    t(locale, "updates.uninstallingTitle")
                )),
        )
        .gauge_style(Style::new().fg(theme.danger).bg(theme.bg_elevated))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, area);
}

/// Table of updates plus contextual bottom action bar.
fn draw_table_with_bar(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let [table_area, bar_area] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    hits.list_area = table_area;
    draw_table(frame, table_area, app, table_state, hits);
    draw_action_bar(frame, bar_area, app, hits);
}

/// Table of updates with collapsible group headers, provider chips and version bumps.
fn draw_table(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let visible = app.updates_visible();
    let section = app.section();
    let system = section == Section::System;
    let meta = update_meta(app, locale, &visible, system);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border_focus))
        .style(theme.surface_style())
        .title(format!(" {} ({meta}) ", t(locale, section.title_key())));

    if visible.is_empty() {
        let message = empty_update_message(app, locale, system);
        let paragraph = Paragraph::new(Line::from(Span::styled(
            message,
            Style::new().fg(theme.fresh),
        )))
        .alignment(Alignment::Center)
        .block(block);
        frame.render_widget(paragraph, area);
        return;
    }

    let header = Row::new(vec![
        Cell::from(""),
        Cell::from(t(locale, "updates.colApp")),
        Cell::from(t(locale, "updates.colInstalled")),
        Cell::from(t(locale, "updates.colAvailable")),
        Cell::from(t(locale, "updates.colProvider")),
    ])
    .style(theme.muted().add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = visible
        .iter()
        .filter_map(|row| build_update_row(app, row))
        .collect();

    let widths = [
        Constraint::Length(4),
        Constraint::Min(18),
        Constraint::Length(14),
        Constraint::Length(16),
        Constraint::Length(16),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(theme.row_highlight())
        .highlight_symbol("▸ ")
        .block(block);
    frame.render_stateful_widget(table, area, table_state);

    register_update_hits(area, table_state.offset(), visible.len(), hits);
}

/// Builds the table title totals for the current Updates/System origin.
fn update_meta(app: &App, locale: Locale, visible: &[UpdateRow], system: bool) -> String {
    let active_total = app
        .results()
        .updates
        .iter()
        .filter(|update| update.is_system() == system)
        .count()
        .to_string();
    let skipped_total = app
        .results()
        .skipped
        .iter()
        .filter(|update| update.is_system() == system)
        .count()
        .to_string();
    let filtered = !app.filter().is_empty() || app.provider_filter().is_some();
    if !filtered {
        return t_fmt(
            locale,
            "updates.meta",
            &[("active", &active_total), ("skipped", &skipped_total)],
        );
    }
    let shown = visible
        .iter()
        .filter(|row| {
            matches!(
                row,
                UpdateRow::Active(_) | UpdateRow::WslUpdate(_) | UpdateRow::Skipped(_)
            )
        })
        .count()
        .to_string();
    t_fmt(
        locale,
        "updates.metaFiltered",
        &[
            ("visible", &shown),
            ("active", &active_total),
            ("skipped", &skipped_total),
        ],
    )
}

/// Picks the localized empty-table message for the active origin.
fn empty_update_message(app: &App, locale: Locale, system: bool) -> &'static str {
    let has_any = app
        .results()
        .updates
        .iter()
        .chain(&app.results().skipped)
        .any(|update| update.is_system() == system);
    if has_any {
        t(locale, "updates.emptyFilter")
    } else if system {
        t(locale, "system.emptyAll")
    } else {
        t(locale, "updates.emptyAll")
    }
}

/// Builds one display row for the Updates table.
fn build_update_row(app: &App, row: &UpdateRow) -> Option<Row<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    match row {
        UpdateRow::ProviderHeader {
            provider,
            count,
            collapsed,
        } => {
            let arrow = if *collapsed { "▸" } else { "▾" };
            Some(
                Row::new(vec![
                    Cell::from(arrow).style(Style::new().fg(theme.accent)),
                    Cell::from(format!("{provider} ({count})"))
                        .style(theme.provider_style(provider).add_modifier(Modifier::BOLD)),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ])
                .style(Style::new().bg(theme.bg_elevated)),
            )
        }
        UpdateRow::WslDistroHeader {
            distro,
            count,
            collapsed,
        } => {
            let arrow = if *collapsed { "▸" } else { "▾" };
            Some(
                Row::new(vec![
                    Cell::from(arrow).style(Style::new().fg(theme.fam_wsl)),
                    Cell::from(format!(
                        "{} · {distro} ({count})",
                        t(locale, "updates.wslGroup")
                    ))
                    .style(Style::new().fg(theme.fam_wsl).add_modifier(Modifier::BOLD)),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ])
                .style(Style::new().bg(theme.bg_elevated)),
            )
        }
        UpdateRow::SkippedHeader { count, collapsed } => {
            let arrow = if *collapsed { "▸" } else { "▾" };
            Some(
                Row::new(vec![
                    Cell::from(arrow).style(theme.muted()),
                    Cell::from(format!("{} ({count})", t(locale, "updates.skippedGroup")))
                        .style(theme.muted().add_modifier(Modifier::BOLD)),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ])
                .style(Style::new().bg(theme.bg_elevated)),
            )
        }
        UpdateRow::Active(_) | UpdateRow::WslUpdate(_) | UpdateRow::Skipped(_) => {
            let update = row_update(app.results(), row)?;
            Some(build_update_item_row(
                app,
                update,
                matches!(row, UpdateRow::Skipped(_)),
            ))
        }
    }
}

/// Builds a single update item row with selection/reboot state and version cells.
fn build_update_item_row(
    app: &App,
    update: &chipacabra_core::model::AppUpdate,
    is_skipped: bool,
) -> Row<'static> {
    let theme = app.theme();
    let locale = app.locale();
    let key = chipacabra_app::update_key(update);
    let selected = app.is_selected(app.section(), &key);
    let is_pending_reboot = update.is_pending_reboot();
    let (mark, mark_style) = if is_skipped {
        (" - ", theme.muted())
    } else if is_pending_reboot {
        (
            " ↻ ",
            Style::new().fg(theme.warn).add_modifier(Modifier::BOLD),
        )
    } else if selected {
        (
            "[x]",
            Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
        )
    } else {
        ("[ ]", theme.muted())
    };
    let installed_raw = update.app.version.as_ref().map(ToString::to_string);
    let installed = format::display_version(installed_raw.as_deref());
    let available_base = format::display_version(Some(&update.available));
    let bump = format::version_bump(installed_raw.as_deref(), &update.available);
    let available = if bump == Some(VersionBump::Major) {
        format!("{available_base} !")
    } else {
        available_base
    };
    let provider = format::provider_label_localized(locale, update);
    let provider_cell = if is_pending_reboot {
        Cell::from(format!(
            "[{provider} · {}]",
            t(locale, "update.restartPending")
        ))
        .style(Style::new().fg(theme.warn))
    } else if update.requires_restart() {
        Cell::from(format!("[{provider} ↻]")).style(theme.provider_style(&update.provider))
    } else {
        Cell::from(format!("[{provider}]")).style(theme.provider_style(&update.provider))
    };
    let name_style = if is_skipped {
        theme.muted()
    } else {
        Style::new().fg(theme.text_strong)
    };
    Row::new(vec![
        Cell::from(mark).style(mark_style),
        Cell::from(update.app.name.clone()).style(name_style),
        Cell::from(installed).style(theme.muted()),
        Cell::from(available).style(theme.bump_style(bump)),
        provider_cell,
    ])
}

/// Registers mouse hit regions for visible rows of the Updates table.
fn register_update_hits(area: Rect, offset: usize, total: usize, hits: &mut HitMap) {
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
        hits.push(
            Rect::new(inner.x, y, 6.min(inner.width), 1),
            HitTarget::RowCheck(idx),
        );
    }
}

/// Contextual bottom action bar for Updates and System.
fn draw_action_bar(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let sel = app.selected_count();
    let sel_text = format!(
        " {} ",
        t_fmt(locale, "bar.selected", &[("n", &sel.to_string())])
    );
    let primary_label = if sel > 0 {
        format!(" [u] {} ({sel}) ", t(locale, "updates.updateNow"))
    } else {
        format!(" [u] {} ", t(locale, "updates.updateNow"))
    };

    let mut x = area.x.saturating_add(format::display_width(&sel_text) + 1);
    let p_w = format::display_width(&primary_label);
    hits.push(Rect::new(x, area.y, p_w, 1), HitTarget::PrimaryAction);
    let mut spans = vec![
        Span::styled(sel_text, theme.muted()),
        Span::raw(" "),
        Span::styled(primary_label, theme.pill_active()),
    ];
    if app.section() != Section::System {
        let secondary_label = format!(" [i] {} ", t(locale, "updates.skip"));
        let tertiary_label = format!(" [x] {} ", t(locale, "apps.uninstall"));
        x = x.saturating_add(p_w + 1);
        let s_w = format::display_width(&secondary_label);
        hits.push(Rect::new(x, area.y, s_w, 1), HitTarget::SecondaryAction);
        x = x.saturating_add(s_w + 1);
        let t_w = format::display_width(&tertiary_label);
        hits.push(Rect::new(x, area.y, t_w, 1), HitTarget::TertiaryAction);
        spans.push(Span::raw(" "));
        spans.push(Span::styled(secondary_label, theme.pill_muted()));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(tertiary_label, theme.pill_danger()));
    }
    let line = Line::from(spans);
    frame.render_widget(Paragraph::new(line).style(theme.surface_style()), area);
}
