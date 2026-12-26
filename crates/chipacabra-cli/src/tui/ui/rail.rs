//! Left Navigation Rail (wide terminals) and compact top bar (narrow terminals).

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

use super::{SPINNER, brand_ui};
use crate::tui::app::App;
use crate::tui::app::doctor::DoctorHealth;
use crate::tui::i18n::{t, t_fmt};
use crate::tui::model::{HitMap, HitTarget, Section};

/// Draws the left Navigation Rail on wide terminals (`>= 96` cols).
pub(super) fn draw_rail(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .style(theme.surface_style());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 6 || inner.width < 10 {
        return;
    }

    let footer_height = if app.available_self_update().is_some() {
        6
    } else {
        5
    };
    let show_mascot = inner.height >= footer_height + 13 && inner.width >= 13;
    let brand_height = if show_mascot { 8 } else { 3 };
    let [brand_area, nav_area, _, footer_area] = Layout::vertical([
        Constraint::Length(brand_height),
        Constraint::Length(5),
        Constraint::Min(0),
        Constraint::Length(footer_height),
    ])
    .areas(inner);

    draw_brand(frame, brand_area, app, show_mascot);
    draw_nav_items(frame, nav_area, app, hits);
    draw_rail_footer(frame, footer_area, app, hits);
}

/// Draws the pixel-art Chupacabra brand block at the top of the Rail.
fn draw_brand(frame: &mut Frame, area: Rect, app: &App, show_mascot: bool) {
    let theme = app.theme();
    let lines = if show_mascot {
        let mut out = brand_ui::mascot_lines(area.width, app.theme_mode(), app.icon_color(), theme);
        let title = "chipacabra";
        let ver = format!(" v{}", env!("CARGO_PKG_VERSION"));
        let label_len = title.len() + ver.len();
        let pad = usize::from(area.width).saturating_sub(label_len) / 2;
        out.push(Line::from(vec![
            Span::raw(" ".repeat(pad)),
            Span::styled(title, theme.strong()),
            Span::styled(ver, theme.muted()),
        ]));
        out
    } else {
        vec![
            Line::from(vec![
                Span::styled(" cp ", theme.pill_active()),
                Span::raw(" "),
                Span::styled("chipacabra", theme.strong()),
            ]),
            Line::from(Span::styled(
                format!("    v{}", env!("CARGO_PKG_VERSION")),
                theme.muted(),
            )),
        ]
    };
    frame.render_widget(Paragraph::new(lines), area);
}

/// Draws the primary navigation items with live count badges.
fn draw_nav_items(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let updates_count = app
        .results()
        .updates
        .iter()
        .filter(|update| !update.is_system())
        .count();
    let system_count = app
        .results()
        .updates
        .iter()
        .filter(|update| update.is_system())
        .count();
    let apps_count = app.results().up_to_date.len()
        + app.results().wsl_packages.len()
        + app.results().unmanaged.len();
    let leftover_bytes = app.leftover_total_bytes();
    let cleanup_badge = if leftover_bytes > 0 {
        chipacabra_core::storage::human_bytes(leftover_bytes)
    } else {
        app.results().leftovers.len().to_string()
    };
    let activity_count = app.history_len();

    let nav_specs = [
        (
            Section::Updates,
            updates_count.to_string(),
            updates_count > 0,
            false,
        ),
        (
            Section::System,
            system_count.to_string(),
            system_count > 0,
            false,
        ),
        (Section::Apps, apps_count.to_string(), false, false),
        (
            Section::Cleanup,
            cleanup_badge,
            false,
            !app.results().leftovers.is_empty(),
        ),
        (Section::Activity, activity_count.to_string(), false, false),
    ];

    for (idx, (section, badge, is_accent, is_warn)) in nav_specs.into_iter().enumerate() {
        let y = area.y.saturating_add(idx as u16);
        if y >= area.y.saturating_add(area.height) {
            break;
        }
        let row_rect = Rect::new(area.x, y, area.width, 1);
        hits.push(row_rect, HitTarget::Nav(section));

        let active = app.section() == section;
        let marker = if active { "▸" } else { " " };
        let label = format!(
            "{marker} {} {}",
            section.number(),
            t(locale, section.title_key())
        );
        let badge_text = format!(" {badge} ");
        let pad = usize::from(row_rect.width).saturating_sub(
            usize::from(crate::tui::format::display_width(&label))
                + usize::from(crate::tui::format::display_width(&badge_text)),
        );

        let row_style = if active {
            theme.row_highlight()
        } else {
            Style::new().fg(theme.text)
        };
        let badge_style = if active {
            theme.pill_active()
        } else if is_accent {
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else if is_warn {
            Style::new().fg(theme.warn)
        } else {
            theme.muted()
        };

        let line = Line::from(vec![
            Span::styled(label, row_style),
            Span::styled(" ".repeat(pad), row_style),
            Span::styled(badge_text, badge_style),
        ]);
        frame.render_widget(Paragraph::new(line), row_rect);
    }
}

/// Draws the Rail footer utilities: WSL scan indicator, Undo, Doctor and Settings.
fn draw_rail_footer(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let sep_rect = Rect::new(area.x, area.y, area.width, 1);
    frame.render_widget(
        Paragraph::new(Span::styled(
            "─".repeat(usize::from(area.width)),
            Style::new().fg(theme.border),
        )),
        sep_rect,
    );

    let mut y = area.y.saturating_add(1);
    let max_y = area.y.saturating_add(area.height);

    if app.wsl_checking() && y < max_y {
        let spinner = SPINNER[app.ticks() % SPINNER.len()];
        let pct = app.wsl_progress().map_or(0, |(p, _)| p);
        let rect = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!(" {spinner} "), Style::new().fg(theme.fam_wsl)),
                Span::styled(t(locale, "nav.wslScan"), theme.muted()),
                Span::styled(format!(" {pct}%"), Style::new().fg(theme.fam_wsl)),
            ])),
            rect,
        );
        y = y.saturating_add(1);
    }

    if let Some(update) = app.available_self_update()
        && y < max_y
    {
        let rect = Rect::new(area.x, y, area.width, 1);
        hits.push(rect, HitTarget::SelfUpdate);
        let version = format!("v{}", update.version());
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                footer_icon(ICON_UPDATE, theme.fresh),
                Span::styled(
                    t_fmt(locale, "nav.selfUpdate", &[("version", &version)]),
                    Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
                ),
            ])),
            rect,
        );
        y = y.saturating_add(1);
    }

    if y < max_y {
        let rect = Rect::new(area.x, y, area.width, 1);
        hits.push(rect, HitTarget::Undo);
        let q_count = app.quarantine().len();
        let style = if q_count > 0 {
            Style::new().fg(theme.text)
        } else {
            theme.muted()
        };
        let badge = if q_count > 0 {
            format!(" [{q_count}]")
        } else {
            String::new()
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                footer_icon(ICON_UNDO, theme.accent),
                Span::styled(t(locale, "nav.undo"), style),
                Span::styled(badge, theme.muted()),
            ])),
            rect,
        );
        y = y.saturating_add(1);
    }

    if y < max_y {
        let rect = Rect::new(area.x, y, area.width, 1);
        hits.push(rect, HitTarget::Doctor);
        let (dot_color, status_text) = match app.doctor_health() {
            DoctorHealth::Ok => (theme.fresh, t(locale, "doctor.statusOk")),
            DoctorHealth::Warn => (theme.warn, t(locale, "doctor.statusWarn")),
            DoctorHealth::Fail => (theme.danger, t(locale, "doctor.statusFail")),
            DoctorHealth::Unknown => (theme.text_muted, "…"),
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                footer_icon(ICON_DOCTOR, dot_color),
                Span::styled(t(locale, "nav.doctor"), Style::new().fg(theme.text)),
                Span::styled(format!(" {status_text}"), Style::new().fg(dot_color)),
            ])),
            rect,
        );
        y = y.saturating_add(1);
    }

    if y < max_y {
        let rect = Rect::new(area.x, y, area.width, 1);
        hits.push(rect, HitTarget::Settings);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                footer_icon(ICON_SETTINGS, theme.text_muted),
                Span::styled(t(locale, "nav.settings"), Style::new().fg(theme.text)),
            ])),
            rect,
        );
    }
}

/// Update arrow shown in the rail footer.
const ICON_UPDATE: &str = "↑";
/// Undo/rollback arrow shown in the rail footer.
const ICON_UNDO: &str = "↺";
/// Diagnostics status dot shown in the rail footer.
const ICON_DOCTOR: &str = "●";
/// Settings gear; the text variation selector keeps it the same width as the
/// other footer icons instead of switching terminals to a wide emoji glyph.
const ICON_SETTINGS: &str = "⚙\u{fe0e}";

/// Builds one fixed-width rail footer icon cell so every action aligns.
fn footer_icon(glyph: &'static str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" {glyph} "), Style::new().fg(color))
}

/// Draws a compact 1-line top tab bar for narrow terminals (`< 96` cols).
pub(super) fn draw_top_tabs(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    let theme = app.theme();
    let locale = app.locale();
    let mut x = area.x;
    let mut spans = Vec::new();
    for section in Section::ALL {
        let active = app.section() == section;
        let label = format!(" {} {} ", section.number(), t(locale, section.title_key()));
        let width = crate::tui::format::display_width(&label);
        hits.push(Rect::new(x, area.y, width, 1), HitTarget::Nav(section));
        x = x.saturating_add(width);
        let style = if active {
            theme.pill_active()
        } else {
            theme.muted()
        };
        spans.push(Span::styled(label, style));
    }
    if let Some(update) = app.available_self_update() {
        let version = format!("v{}", update.version());
        let update_label = format!(
            " ↑ {} ",
            t_fmt(locale, "nav.selfUpdate", &[("version", &version)])
        );
        let update_w = crate::tui::format::display_width(&update_label);
        hits.push(Rect::new(x, area.y, update_w, 1), HitTarget::SelfUpdate);
        x = x.saturating_add(update_w);
        spans.push(Span::styled(
            update_label,
            Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
        ));
    }
    let doctor_label = format!(" [d] {} ", t(locale, "nav.doctor"));
    let doctor_w = crate::tui::format::display_width(&doctor_label);
    hits.push(Rect::new(x, area.y, doctor_w, 1), HitTarget::Doctor);
    x = x.saturating_add(doctor_w);
    let settings_label = format!(" [s] {} ", t(locale, "nav.settings"));
    let settings_w = crate::tui::format::display_width(&settings_label);
    hits.push(Rect::new(x, area.y, settings_w, 1), HitTarget::Settings);
    spans.push(Span::styled(doctor_label, theme.muted()));
    spans.push(Span::styled(settings_label, theme.muted()));
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(theme.surface_style()),
        area,
    );
}
