//! Interactive modals: Uninstall Preview and Find Source (learn).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

use super::{SPINNER, popup_rect};
use crate::tui::app::App;
use crate::tui::app::learn::LearnState;
use crate::tui::app::uninstall::{UninstallModal, UninstallModalRow};
use crate::tui::format;
use crate::tui::i18n::{t, t_fmt};
use crate::tui::model::HitMap;

/// Renders the interactive Uninstall Preview modal (single or batch).
pub(super) fn draw_uninstall(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    modal: &UninstallModal,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 102, 28);
    hits.modal_area = popup;
    let rows = modal.rows();
    let mut lines = Vec::new();
    let mut cursor_line = 0usize;

    for (idx, row) in rows.iter().enumerate() {
        if idx == modal.cursor {
            cursor_line = lines.len();
        }
        push_uninstall_row(app, modal, idx, row, &mut lines);
    }

    let bytes = modal.selected_bytes();
    lines.push(Line::from(""));
    if bytes > 0 {
        lines.push(Line::from(Span::styled(
            t_fmt(
                locale,
                "modal.uninstallSelected",
                &[("size", &chipacabra_core::storage::human_bytes(bytes))],
            ),
            Style::new().fg(theme.warn),
        )));
    }
    let footer_lines = if bytes > 0 { 3usize } else { 2usize };
    lines.push(Line::from(Span::styled(
        t(locale, "modal.uninstallHint"),
        theme.muted(),
    )));

    let visible = usize::from(popup.height.saturating_sub(2)).saturating_sub(footer_lines);
    let scroll = cursor_line.saturating_sub(visible.saturating_sub(1));
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.danger))
                .style(theme.surface_style())
                .title(Span::styled(
                    format!(
                        " {} ({}) ",
                        t(locale, "modal.uninstallTitle"),
                        modal.plans.len()
                    ),
                    Style::new().fg(theme.danger).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Appends the display lines for one row of the uninstall preview modal.
fn push_uninstall_row(
    app: &App,
    modal: &UninstallModal,
    idx: usize,
    row: &UninstallModalRow,
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let active = idx == modal.cursor;
    let marker = if active { "▸ " } else { "  " };
    match row {
        UninstallModalRow::AppHeader {
            name,
            method,
            requires_admin,
            command,
            warning,
        } => {
            let admin = if *requires_admin { " [admin]" } else { "" };
            let style = if active {
                theme.row_highlight()
            } else {
                theme.strong()
            };
            lines.push(Line::from(Span::styled(
                format!("{marker}{name}  ({method}){admin}"),
                style,
            )));
            if let Some(cmd) = command {
                lines.push(Line::from(Span::styled(
                    format!("    $ {cmd}"),
                    Style::new().fg(theme.accent),
                )));
            }
            if let Some(note) = warning {
                lines.push(Line::from(Span::styled(
                    format!("    ▲ {note}"),
                    Style::new().fg(theme.warn),
                )));
            }
        }
        UninstallModalRow::Item {
            app_index,
            id,
            label,
            path,
            size,
            risky,
            requires_admin,
        } => {
            let checked = modal.is_item_selected(*app_index, id);
            let box_str = if checked { "[x]" } else { "[ ]" };
            let size_str = chipacabra_core::storage::human_bytes(*size);
            let mut tags = String::new();
            if *risky {
                tags.push_str(" [RISKY]");
            }
            if *requires_admin {
                tags.push_str(" [admin]");
            }
            let path_part = path
                .as_deref()
                .map_or_else(String::new, |p| format!("  {}", format::truncate(p, 44)));
            let style = if active {
                theme.row_highlight()
            } else if *risky {
                Style::new().fg(theme.danger)
            } else {
                Style::new().fg(theme.text)
            };
            lines.push(Line::from(Span::styled(
                format!("{marker}  {box_str} {label}  ({size_str}){tags}{path_part}"),
                style,
            )));
        }
    }
}

/// Renders the Find Source (`learn`) modal including searching, candidates, release preview and manual input.
pub(super) fn draw_learn(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &LearnState,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let popup = popup_rect(area, 102, 28);
    hits.modal_area = popup;
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let (title, lines, scroll) = learn_state_view(app, state, spinner, popup.height);

    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(Span::styled(title, theme.strong())),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Builds the title, lines and scroll offset for one [`LearnState`].
fn learn_state_view(
    app: &App,
    state: &LearnState,
    spinner: &str,
    height: u16,
) -> (String, Vec<Line<'static>>, usize) {
    let theme = app.theme();
    let locale = app.locale();
    match state {
        LearnState::Searching { app_name } => (
            format!(" {app_name} "),
            vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("  {spinner} {}", t(locale, "modal.learnSearching")),
                    Style::new().fg(theme.accent),
                )),
                Line::from(""),
                Line::from(Span::styled("  Esc cancel", theme.muted())),
            ],
            0,
        ),
        LearnState::Previewing { app_name, repo } => (
            format!(" {app_name} -> {repo} "),
            vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("  {spinner} {}", t(locale, "modal.learnPreviewing")),
                    Style::new().fg(theme.accent),
                )),
            ],
            0,
        ),
        LearnState::Candidates {
            app_name,
            matches,
            packages,
            cursor,
        } => candidates_view(app, app_name, matches, packages, *cursor, height),
        LearnState::Preview {
            app_name,
            preview,
            asset_cursor,
            error,
        } => preview_view(
            app,
            app_name,
            preview,
            *asset_cursor,
            error.as_deref(),
            height,
        ),
        LearnState::Asset {
            app_name,
            repo,
            input,
            error,
        } => {
            let mut lines = vec![
                Line::from(format!("Asset substring for {app_name} -> {repo}")),
                Line::from(Span::styled(
                    "Leave empty to let chipacabra choose the asset automatically.",
                    theme.muted(),
                )),
                Line::from(""),
                Line::from(Span::styled(format!("> {input}_"), theme.strong())),
            ];
            push_error_line(error.as_deref(), theme.danger, &mut lines);
            (
                " Asset substring (Enter add, Esc cancel) ".to_owned(),
                lines,
                0,
            )
        }
        LearnState::Manual {
            app_name,
            input,
            error,
        } => {
            let mut lines = vec![
                Line::from(format!(
                    "GitHub repository URL or owner/repo for {app_name}"
                )),
                Line::from(""),
                Line::from(Span::styled(format!("> {input}_"), theme.strong())),
            ];
            push_error_line(error.as_deref(), theme.danger, &mut lines);
            (
                " Paste URL or owner/repo (Enter preview, Esc cancel) ".to_owned(),
                lines,
                0,
            )
        }
    }
}

/// Appends a red validation error line when present.
fn push_error_line(
    error: Option<&str>,
    color: ratatui::style::Color,
    lines: &mut Vec<Line<'static>>,
) {
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            err.to_owned(),
            Style::new().fg(color),
        )));
    }
}

fn candidates_view(
    app: &App,
    app_name: &str,
    matches: &[chipacabra_core::matching::RepoMatch],
    packages: &[chipacabra_core::ops::PackageCandidate],
    cursor: usize,
    height: u16,
) -> (String, Vec<Line<'static>>, usize) {
    let theme = app.theme();
    let mut lines = Vec::new();
    let mut cursor_line = 0usize;
    for (index, matched) in matches.iter().enumerate() {
        if index == cursor {
            cursor_line = lines.len();
        }
        let active = index == cursor;
        let marker = if active { "▸ " } else { "  " };
        let c = &matched.candidate;
        let lang = c.language.as_deref().unwrap_or("unknown");
        let pushed = c
            .pushed_at
            .as_deref()
            .map_or("unknown", |date| date.get(..10).unwrap_or(date));
        let mut text = format!(
            "{marker}{}  score {}  ★ {}  {lang}  {pushed}",
            c.full_name, matched.score, c.stars
        );
        if c.archived {
            text.push_str("  [archived]");
        }
        if c.fork {
            text.push_str("  [fork]");
        }
        let style = if active {
            theme.row_highlight()
        } else {
            Style::new().fg(theme.text)
        };
        lines.push(Line::from(Span::styled(text, style)));
        if let Some(desc) = &c.description {
            lines.push(Line::from(Span::styled(
                format!("     {desc}"),
                theme.muted(),
            )));
        }
    }
    if !packages.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Package managers:",
            theme.strong(),
        )));
        for (offset, pkg) in packages.iter().enumerate() {
            let index = matches.len() + offset;
            if index == cursor {
                cursor_line = lines.len();
            }
            let active = index == cursor;
            let marker = if active { "▸ " } else { "  " };
            let ver = pkg.version.as_deref().unwrap_or("unknown");
            let style = if active {
                theme.row_highlight()
            } else {
                Style::new().fg(theme.text)
            };
            lines.push(Line::from(Span::styled(
                format!(
                    "{marker}{}  {}  {}  [{}]",
                    pkg.name, pkg.id, ver, pkg.source
                ),
                style,
            )));
        }
    }
    let visible = usize::from(height.saturating_sub(2));
    let scroll = cursor_line.saturating_sub(visible.saturating_sub(1));
    (
        format!(" Source for {app_name} (Enter preview/add, a asset, u URL, Esc cancel) "),
        lines,
        scroll,
    )
}

fn preview_view(
    app: &App,
    app_name: &str,
    preview: &chipacabra_core::providers::github::RepoPreview,
    asset_cursor: usize,
    error: Option<&str>,
    height: u16,
) -> (String, Vec<Line<'static>>, usize) {
    let theme = app.theme();
    let tag = preview.latest_tag.as_deref().unwrap_or("none");
    let mut lines = vec![
        Line::from(Span::styled(
            format!("{}  ★ {}", preview.full_name, preview.stars),
            theme.strong(),
        )),
        Line::from(Span::styled(
            format!("Latest release: {tag}"),
            Style::new().fg(theme.accent),
        )),
    ];
    if let Some(desc) = &preview.description {
        lines.push(Line::from(Span::styled(desc.clone(), theme.muted())));
    }
    if let Some(warn) = &preview.warning {
        lines.push(Line::from(Span::styled(
            format!("▲ {warn}"),
            Style::new().fg(theme.warn),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Select installer asset (Enter adds source, a custom substring, o open repo):",
        theme.strong(),
    )));

    let auto_label = preview.selected_asset.as_deref().map_or_else(
        || "Auto-select by platform".to_owned(),
        |name| format!("Auto ({name})"),
    );
    let auto_style = if asset_cursor == 0 {
        theme.row_highlight()
    } else {
        Style::new().fg(theme.text)
    };
    let auto_line = lines.len();
    lines.push(Line::from(Span::styled(
        format!(
            "{}{auto_label}",
            if asset_cursor == 0 { "▸ " } else { "  " }
        ),
        auto_style,
    )));
    let mut cursor_line = auto_line;
    for (idx, asset) in preview.compatible_assets.iter().enumerate() {
        let active = asset_cursor == idx + 1;
        if active {
            cursor_line = lines.len();
        }
        let style = if active {
            theme.row_highlight()
        } else {
            Style::new().fg(theme.text)
        };
        lines.push(Line::from(Span::styled(
            format!("{}{asset}", if active { "▸ " } else { "  " }),
            style,
        )));
    }
    if let Some(err) = error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            err.to_owned(),
            Style::new().fg(theme.danger),
        )));
    }
    let visible = usize::from(height.saturating_sub(2));
    let scroll = cursor_line.saturating_sub(visible.saturating_sub(1));
    (format!(" Preview source for {app_name} "), lines, scroll)
}
