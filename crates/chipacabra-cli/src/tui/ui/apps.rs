//! Rendering of the Apps section with segmented sub-tabs and action bar.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Paragraph, Row, Table, TableState};

use super::sections::{draw_empty, register_table_hits};
use crate::tui::app::App;
use crate::tui::format;
use crate::tui::i18n::{t, t_fmt};
use crate::tui::model::{AppsSubTab, HitMap, HitTarget, Section};

/// Draws the Apps section with segmented sub-tabs, table and action bar.
pub(super) fn draw_apps(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let [sub_area, table_area, bar_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_sub_tabs(frame, sub_area, app, hits);
    draw_apps_table(frame, table_area, app, table_state, hits);
    draw_apps_bar(frame, bar_area, app, hits);
}

fn draw_sub_tabs(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let r = app.results();
    let packages_len = r.wsl_packages.len() + r.system_packages.len();
    let total_all = r.up_to_date.len() + packages_len + r.unmanaged.len();

    let tabs = [
        (AppsSubTab::All, t(locale, "apps.subAll"), total_all),
        (
            AppsSubTab::UpToDate,
            t(locale, "apps.subUpToDate"),
            r.up_to_date.len(),
        ),
        (
            AppsSubTab::Wsl,
            t(
                locale,
                if cfg!(target_os = "linux") {
                    "apps.subSystem"
                } else {
                    "apps.subWsl"
                },
            ),
            packages_len,
        ),
        (
            AppsSubTab::Unmanaged,
            t(locale, "apps.subUnmanaged"),
            r.unmanaged.len(),
        ),
    ];
    let mut spans = vec![Span::raw(" ")];
    let mut x = area.x.saturating_add(1);
    for (tab, label, count) in tabs {
        let text = format!(" {label} ({count}) ");
        let w = format::display_width(&text);
        hits.push(Rect::new(x, area.y, w, 1), HitTarget::AppsSubTab(tab));
        x = x.saturating_add(w + 1);
        let style = if app.apps_sub_tab() == tab {
            theme.pill_active()
        } else {
            theme.pill_muted()
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled("  [/] switch", theme.muted()));
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(theme.surface_style()),
        area,
    );
}

fn draw_apps_table(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    table_state: &mut TableState,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let visible = app.apps_visible();
    if visible.is_empty() {
        draw_empty(
            frame,
            area,
            app,
            &format!(" {} ", t(locale, "nav.apps")),
            t(locale, "apps.empty"),
        );
        return;
    }
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from(t(locale, "updates.colApp")),
        Cell::from(t(locale, "apps.colVersion")),
        Cell::from(t(locale, "apps.colSource")),
        Cell::from(t(locale, "apps.colKind")),
    ])
    .style(theme.muted().add_modifier(Modifier::BOLD));
    let rows: Vec<Row> = visible
        .iter()
        .map(|row| {
            let selected = row
                .key
                .as_deref()
                .is_some_and(|key| app.is_selected(Section::Apps, key));
            let (mark, style) = if !row.managed() {
                (" - ", theme.muted())
            } else if selected {
                (
                    "[x]",
                    Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
                )
            } else {
                ("[ ]", theme.muted())
            };
            let ver = format::display_version(
                row.app.version.as_ref().map(ToString::to_string).as_deref(),
            );
            let kind_style = if row.managed() {
                Style::new().fg(theme.fresh)
            } else {
                Style::new().fg(theme.warn)
            };
            Row::new(vec![
                Cell::from(mark).style(style),
                Cell::from(row.app.name.clone()).style(Style::new().fg(theme.text_strong)),
                Cell::from(ver).style(theme.muted()),
                Cell::from(row.source.clone()).style(theme.provider_style(&row.provider)),
                Cell::from(t(locale, row.kind)).style(kind_style),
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
        .row_highlight_style(theme.row_highlight())
        .highlight_symbol("▸ ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(format!(" {} ({}) ", t(locale, "nav.apps"), visible.len())),
        );
    frame.render_stateful_widget(table, area, table_state);
    register_table_hits(area, table_state.offset(), visible.len(), true, hits);
}

fn draw_apps_bar(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let sel = app.selected_count();
    let sel_text = format!(
        " {} ",
        t_fmt(locale, "bar.selected", &[("n", &sel.to_string())])
    );
    let primary_label = if sel > 0 {
        format!(" [x] {} ({sel}) ", t(locale, "apps.uninstall"))
    } else {
        format!(" [x] {} ", t(locale, "apps.uninstall"))
    };
    let unmanaged = app
        .apps_visible()
        .get(app.cursor())
        .is_some_and(|row| !row.managed());
    let secondary_label = if unmanaged {
        format!(" [l] {} ", t(locale, "apps.findSource"))
    } else {
        format!(" [n] {} ", t(locale, "apps.details"))
    };
    let mut bx = area.x.saturating_add(format::display_width(&sel_text) + 1);
    let p_w = format::display_width(&primary_label);
    hits.push(Rect::new(bx, area.y, p_w, 1), HitTarget::PrimaryAction);
    bx = bx.saturating_add(p_w + 1);
    let s_w = format::display_width(&secondary_label);
    hits.push(Rect::new(bx, area.y, s_w, 1), HitTarget::SecondaryAction);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(sel_text, theme.muted()),
            Span::raw(" "),
            Span::styled(primary_label, theme.pill_danger()),
            Span::raw(" "),
            Span::styled(secondary_label, theme.pill_muted()),
        ]))
        .style(theme.surface_style()),
        area,
    );
}
