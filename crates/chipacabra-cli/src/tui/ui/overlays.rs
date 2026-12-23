//! Detail, confirmation, quarantine undo and Doctor diagnostics overlays.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

use super::popup_rect;
use crate::tui::app::App;
use crate::tui::format;
use crate::tui::i18n::t;
use crate::tui::model::{ConfirmState, DetailOverlay, DoctorModal, HitMap, QuarantineModal};

/// Renders the scrollable detail, log or help overlay.
pub(super) fn draw_detail(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    detail: &DetailOverlay,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let popup = popup_rect(area, 100, 32);
    hits.modal_area = popup;
    let lines: Vec<Line> = detail
        .lines
        .iter()
        .map(|line| Line::from(Span::styled(line.clone(), Style::new().fg(theme.text))))
        .collect();
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((detail.scroll, 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(Span::styled(detail.title.clone(), theme.strong())),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Renders the destructive-action confirmation modal.
pub(super) fn draw_confirm(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    confirm: &ConfirmState,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 80, 8);
    hits.modal_area = popup;
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(confirm.prompt.clone(), theme.strong())),
        Line::from(""),
        Line::from(Span::styled(
            t(locale, "modal.confirmHint"),
            Style::new().fg(theme.warn),
        )),
    ];
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.warn))
                .style(theme.surface_style())
                .title(Span::styled(
                    format!(" {} ", t(locale, "modal.confirm")),
                    Style::new().fg(theme.warn).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Renders the Quarantine / Undo Cleanup picker modal.
pub(super) fn draw_quarantine(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    modal: &QuarantineModal,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 92, 22);
    hits.modal_area = popup;
    let mut lines = Vec::new();
    if modal.entries.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            t(locale, "modal.quarantineEmpty"),
            theme.muted(),
        )));
    } else {
        for (idx, entry) in modal.entries.iter().enumerate() {
            let active = idx == modal.cursor;
            let marker = if active { "▸ " } else { "  " };
            let when = format::format_timestamp(entry.created_at);
            let style = if active {
                theme.row_highlight()
            } else {
                Style::new().fg(theme.text)
            };
            lines.push(Line::from(Span::styled(
                format!(
                    "{marker}{when}  {:<36}  {} item(s)",
                    format::truncate(&entry.label, 36),
                    entry.items.len()
                ),
                style,
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "modal.quarantineHint"),
        theme.muted(),
    )));

    let footer_lines = 2usize;
    let visible = usize::from(popup.height.saturating_sub(2)).saturating_sub(footer_lines);
    let scroll = modal.cursor.saturating_sub(visible.saturating_sub(1));
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(Span::styled(
                    format!(" {} ", t(locale, "modal.quarantineTitle")),
                    theme.strong(),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Renders the Environment Diagnostics (Doctor) modal.
pub(super) fn draw_doctor(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    modal: &DoctorModal,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 104, 28);
    hits.modal_area = popup;
    let mut lines = Vec::new();

    if app.doctor_checks().is_empty() {
        lines.push(Line::from(Span::styled(
            "Running environment diagnostics...",
            theme.muted(),
        )));
    } else {
        for (idx, check) in app.doctor_checks().iter().enumerate() {
            let active = idx == modal.cursor;
            let (badge, color) = match check.status.as_str() {
                "ok" => ("[ok]  ", theme.fresh),
                "warn" => ("[warn]", theme.warn),
                _ => ("[fail]", theme.danger),
            };
            let marker = if active { "▸ " } else { "  " };
            let text_style = if active {
                theme.row_highlight()
            } else {
                Style::new().fg(theme.text)
            };
            lines.push(Line::from(vec![
                Span::styled(marker, text_style),
                Span::styled(badge, Style::new().fg(color).add_modifier(Modifier::BOLD)),
                Span::raw(" "),
                Span::styled(format!("{:<24} ", check.label), text_style),
                Span::styled(check.detail.clone(), theme.muted()),
            ]));
        }
    }

    if !app.errors().is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            t(locale, "doctor.errorsHeading"),
            Style::new().fg(theme.danger).add_modifier(Modifier::BOLD),
        )));
        for error in app.errors() {
            lines.push(Line::from(Span::styled(
                format!("  ✗ {error}"),
                Style::new().fg(theme.danger),
            )));
        }
    }

    if let Some(report) = &modal.last_report {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(
                "Fix report: {} fixed, {} manual, {} failed",
                report.fixed.len(),
                report.manual.len(),
                report.failed.len()
            ),
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        )));
        for item in &report.fixed {
            lines.push(Line::from(Span::styled(
                format!("  ✓ {item}"),
                Style::new().fg(theme.fresh),
            )));
        }
        for item in &report.manual {
            lines.push(Line::from(Span::styled(
                format!("  ▲ {item}"),
                Style::new().fg(theme.warn),
            )));
        }
        for item in &report.failed {
            lines.push(Line::from(Span::styled(
                format!("  ✗ {item}"),
                Style::new().fg(theme.danger),
            )));
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "doctor.hint"),
        theme.muted(),
    )));

    let scroll = modal
        .cursor
        .saturating_sub(usize::from(popup.height.saturating_sub(6)));
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(Span::styled(
                    format!(" {} ", t(locale, "doctor.title")),
                    theme.strong(),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}
