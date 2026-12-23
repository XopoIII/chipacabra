//! Inspector rendering for one maintenance action.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use super::kv_line;
use crate::tui::app::App;
use crate::tui::i18n::t;

/// Inspector lines for a maintenance action.
pub(super) fn maintenance_lines(
    app: &App,
    action: &chipacabra_core::maintenance::MaintenanceAction,
) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let mut lines = vec![
        Line::from(Span::styled(action.id.clone(), theme.strong())),
        Line::from(Span::styled(
            format!("[{}]", action.provider),
            theme.provider_style(&action.provider),
        )),
        Line::from(""),
        kv_line(
            t(locale, "cleanup.colSize"),
            action
                .size_bytes
                .map_or_else(|| "?".to_owned(), chipacabra_core::storage::human_bytes),
            Style::new().fg(theme.warn),
            theme.muted(),
        ),
    ];
    if action.requires_admin {
        lines.push(Line::from(Span::styled(
            format!("▲ {}", t(locale, "cleanup.admin")),
            Style::new().fg(theme.warn),
        )));
    }
    if let Some(cmd) = &action.command {
        lines.push(kv_line(
            t(locale, "inspector.command"),
            cmd.clone(),
            Style::new().fg(theme.accent),
            theme.muted(),
        ));
    }
    if action.path_details.is_empty() {
        for path in &action.paths {
            lines.push(kv_line(
                t(locale, "inspector.path"),
                path.clone(),
                theme.muted(),
                theme.muted(),
            ));
        }
    } else {
        for detail in &action.path_details {
            let path = if detail.size_bytes > 0 {
                format!(
                    "{} ({})",
                    detail.path,
                    chipacabra_core::storage::human_bytes(detail.size_bytes)
                )
            } else {
                detail.path.clone()
            };
            lines.push(kv_line(
                t(locale, "inspector.path"),
                path,
                theme.muted(),
                theme.muted(),
            ));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "inspector.hintsMaintenance"),
        Style::new().fg(theme.accent),
    )));
    lines
}
