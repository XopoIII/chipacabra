//! Right split-pane Inspector panel showing live metadata, release notes and system overview.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

use crate::tui::app::{App, AppRow, UpdateRow, row_update};
use crate::tui::format;
use crate::tui::i18n::{self, t};
use crate::tui::model::{CleanupSubTab, HitMap, Section};

/// Draws the right Inspector panel for the currently highlighted item (or System Overview).
pub(super) fn draw_inspector(frame: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
    hits.inspector_area = area;
    let theme = app.theme();
    let locale = app.locale();
    let (title, lines) = build_inspector_content(app);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .style(theme.surface_style())
        .title(Span::styled(
            format!(" {title} "),
            Style::new()
                .fg(theme.text_muted)
                .add_modifier(Modifier::BOLD),
        ));
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.inspector_scroll(), 0))
        .block(block);
    frame.render_widget(paragraph, area);
    let _ = locale;
}

/// Builds `(title, lines)` for the currently focused item or fallback System Overview.
fn build_inspector_content(app: &App) -> (&'static str, Vec<Line<'static>>) {
    let locale = app.locale();
    match app.section() {
        Section::Updates => {
            let visible = app.updates_visible();
            if let Some(row) = visible.get(app.cursor())
                && let Some(update) = row_update(app.results(), row)
            {
                let is_skipped = matches!(row, UpdateRow::Skipped(_));
                return (
                    t(locale, "inspector.title"),
                    update_lines(app, update, is_skipped),
                );
            }
        }
        Section::Apps => {
            let visible = app.apps_visible();
            if let Some(row) = visible.get(app.cursor()) {
                return (t(locale, "inspector.title"), app_lines(app, row));
            }
        }
        Section::Cleanup => match app.cleanup_sub_tab() {
            CleanupSubTab::Leftovers => {
                let visible = app.leftovers_visible();
                if let Some(item) = visible.get(app.cursor()).copied() {
                    return (t(locale, "inspector.title"), leftover_lines(app, item));
                }
            }
            CleanupSubTab::Maintenance => {
                let visible = app.actions_visible();
                if let Some(action) = visible.get(app.cursor()).copied() {
                    return (t(locale, "inspector.title"), maintenance_lines(app, action));
                }
            }
        },
        Section::Activity => {
            let visible = app.history_visible();
            if let Some(entry) = visible.get(app.cursor()).copied() {
                return (t(locale, "inspector.title"), activity_lines(app, entry));
            }
        }
    }
    (t(locale, "inspector.overview"), overview_lines(app))
}

/// System overview shown when no item is focused.
fn overview_lines(app: &App) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let r = app.results();
    let reclaimable = if app.leftover_total_bytes() > 0 {
        chipacabra_core::storage::human_bytes(app.leftover_total_bytes())
    } else {
        r.leftovers.len().to_string()
    };
    let mut lines = vec![
        kv_line(
            t(locale, "inspector.statPending"),
            r.updates.len().to_string(),
            if r.updates.is_empty() {
                Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
            },
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.statUpToDate"),
            r.up_to_date.len().to_string(),
            Style::new().fg(theme.fresh),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.statReclaimable"),
            reclaimable,
            Style::new().fg(theme.warn),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.statNoSource"),
            r.unmanaged.len().to_string(),
            Style::new().fg(theme.text),
            theme.muted(),
        ),
        Line::from(""),
        Line::from(Span::styled(
            t(locale, "inspector.providers"),
            theme.strong(),
        )),
    ];
    let providers = crate::tui::app::provider_counts(r, Section::Activity);
    if providers.is_empty() {
        lines.push(Line::from(Span::styled("—", theme.muted())));
    } else {
        for (provider, count) in providers {
            lines.push(Line::from(vec![
                Span::styled(format!(" [{provider}]"), theme.provider_style(&provider)),
                Span::styled(format!(" · {count}"), theme.muted()),
            ]));
        }
    }
    lines
}

/// Inspector lines for an active or skipped update.
fn update_lines(
    app: &App,
    update: &chipacabra_core::model::AppUpdate,
    is_skipped: bool,
) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let installed_raw = update.app.version.as_ref().map(ToString::to_string);
    let installed = format::display_version(installed_raw.as_deref());
    let available = format::display_version(Some(&update.available));
    let bump = format::version_bump(installed_raw.as_deref(), &update.available);
    let provider = format::provider_label(update);

    let mut chips = vec![Span::styled(
        format!("[{provider}]"),
        theme.provider_style(&update.provider),
    )];
    if let Some(kind) = bump {
        chips.push(Span::raw(" "));
        chips.push(Span::styled(
            format!("[{}]", i18n::bump_label(locale, kind)),
            theme.bump_style(Some(kind)),
        ));
    }

    let mut lines = vec![
        Line::from(Span::styled(update.app.name.clone(), theme.strong())),
        Line::from(chips),
        Line::from(""),
        kv_line(
            t(locale, "inspector.installed"),
            installed,
            Style::new().fg(theme.text),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.available"),
            available,
            theme.bump_style(bump),
            theme.muted(),
        ),
    ];
    if let Some(date) = &update.available_released {
        lines.push(kv_line(
            t(locale, "inspector.released"),
            date.clone(),
            theme.muted(),
            theme.muted(),
        ));
    }
    lines.push(Line::from(""));
    lines.push(kv_line(
        t(locale, "inspector.package"),
        update.package.clone(),
        Style::new().fg(theme.text),
        theme.muted(),
    ));
    if let Some(pub_name) = &update.app.publisher {
        lines.push(kv_line(
            t(locale, "inspector.publisher"),
            pub_name.clone(),
            Style::new().fg(theme.text),
            theme.muted(),
        ));
    }
    if let Some(path) = chipacabra_app::keys::install_path(&update.app) {
        lines.push(kv_line(
            t(locale, "inspector.path"),
            path,
            theme.muted(),
            theme.muted(),
        ));
    }
    lines.push(kv_line(
        t(locale, "inspector.cli"),
        format::cli_command_for_update(update),
        Style::new().fg(theme.accent),
        theme.muted(),
    ));
    push_update_footer(app, update, is_skipped, &mut lines);
    lines
}

/// Appends action hints and release notes to an update's Inspector lines.
fn push_update_footer(
    app: &App,
    update: &chipacabra_core::model::AppUpdate,
    is_skipped: bool,
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let locale = app.locale();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if is_skipped {
            t(locale, "inspector.hintsSkipped")
        } else {
            t(locale, "inspector.hintsUpdate")
        },
        Style::new().fg(theme.accent),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "inspector.releaseNotes"),
        theme.strong(),
    )));
    match &update.release_notes {
        Some(notes) => {
            for line in notes.lines().take(60) {
                lines.push(Line::from(Span::styled(
                    line.to_owned(),
                    Style::new().fg(theme.text),
                )));
            }
        }
        None => lines.push(Line::from(Span::styled(
            t(locale, "inspector.noNotes"),
            theme.muted(),
        ))),
    }
}

/// Inspector lines for an application row in Apps.
fn app_lines(app: &App, row: &AppRow) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let mut lines = vec![
        Line::from(Span::styled(row.app.name.clone(), theme.strong())),
        Line::from(Span::styled(
            format!("[{}]", row.source),
            theme.provider_style(&row.provider),
        )),
        Line::from(""),
    ];
    if let Some(version) = &row.app.version {
        lines.push(kv_line(
            t(locale, "apps.colVersion"),
            version.to_string(),
            Style::new().fg(theme.text),
            theme.muted(),
        ));
    }
    if let Some(publisher) = &row.app.publisher {
        lines.push(kv_line(
            t(locale, "inspector.publisher"),
            publisher.clone(),
            Style::new().fg(theme.text),
            theme.muted(),
        ));
    }
    if let Some(bundle) = &row.app.meta.bundle_id {
        lines.push(kv_line(
            t(locale, "inspector.bundleId"),
            bundle.clone(),
            theme.muted(),
            theme.muted(),
        ));
    }
    if let Some(path) = chipacabra_app::keys::install_path(&row.app) {
        lines.push(kv_line(
            t(locale, "inspector.path"),
            path,
            theme.muted(),
            theme.muted(),
        ));
    }
    if let Some(reason) = &row.reason {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            t(locale, "inspector.reason"),
            Style::new().fg(theme.warn).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            reason.clone(),
            Style::new().fg(theme.text),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if row.managed() {
            t(locale, "inspector.hintsApp")
        } else {
            t(locale, "inspector.hintsUnmanaged")
        },
        Style::new().fg(theme.accent),
    )));
    lines
}

/// Inspector lines for a leftover item.
fn leftover_lines(app: &App, item: &chipacabra_core::leftovers::Leftover) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let mut lines = vec![
        Line::from(Span::styled(item.name.clone(), theme.strong())),
        Line::from(vec![
            Span::styled(
                format!("[{}]", i18n::leftover_kind_label(locale, item.kind)),
                theme.muted(),
            ),
            Span::raw(" "),
            Span::styled(
                format!("[{}]", i18n::leftover_risk_label(locale, item.risk)),
                theme.risk_style(item.risk),
            ),
        ]),
        Line::from(""),
        kv_line(
            t(locale, "cleanup.colSize"),
            chipacabra_core::storage::human_bytes(item.size_bytes),
            Style::new().fg(theme.warn),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.reason"),
            item.reason.clone(),
            Style::new().fg(theme.text),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.detail"),
            item.detail.clone(),
            theme.muted(),
            theme.muted(),
        ),
    ];
    if let Some(path) = &item.path {
        lines.push(kv_line(
            t(locale, "inspector.path"),
            path.display().to_string(),
            theme.muted(),
            theme.muted(),
        ));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "inspector.hintsLeftover"),
        Style::new().fg(theme.accent),
    )));
    lines
}

/// Inspector lines for a maintenance action.
fn maintenance_lines(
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
    for path in &action.paths {
        lines.push(kv_line(
            t(locale, "inspector.path"),
            path.clone(),
            theme.muted(),
            theme.muted(),
        ));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        t(locale, "inspector.hintsMaintenance"),
        Style::new().fg(theme.accent),
    )));
    lines
}

/// Inspector lines for an activity history entry.
fn activity_lines(app: &App, entry: &chipacabra_core::state::HistoryEntry) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let (badge, badge_style) = if entry.ok {
        (t(locale, "activity.ok"), Style::new().fg(theme.fresh))
    } else {
        (t(locale, "activity.failed"), Style::new().fg(theme.danger))
    };
    vec![
        Line::from(Span::styled(entry.name.clone(), theme.strong())),
        Line::from(Span::styled(format!("[{badge}]"), badge_style)),
        Line::from(""),
        kv_line(
            t(locale, "activity.colTime"),
            format::format_timestamp(entry.timestamp),
            theme.muted(),
            theme.muted(),
        ),
        kv_line(
            t(locale, "activity.colAction"),
            entry.action.clone(),
            Style::new().fg(theme.text),
            theme.muted(),
        ),
        kv_line(
            t(locale, "inspector.package"),
            entry.package.clone().unwrap_or_else(|| "—".to_owned()),
            theme.muted(),
            theme.muted(),
        ),
        Line::from(""),
        Line::from(Span::styled(
            entry.detail.clone(),
            Style::new().fg(theme.text),
        )),
        Line::from(""),
        Line::from(Span::styled(
            t(locale, "inspector.hintsActivity"),
            Style::new().fg(theme.accent),
        )),
    ]
}

/// Formats a compact `Label  Value` line.
fn kv_line(label: &str, value: String, value_style: Style, label_style: Style) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<11} "), label_style),
        Span::styled(value, value_style),
    ])
}
