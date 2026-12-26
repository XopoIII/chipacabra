//! Settings modal rendering (Appearance, Language, Mouse, GitHub, Gist Sync, Scheduler).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

use super::{SPINNER, popup_rect};
use crate::tui::app::App;
use crate::tui::app::settings::{SettingsItem, SettingsModal, SettingsSubMode};
use crate::tui::i18n::{self, Locale, t};
use crate::tui::model::HitMap;
use crate::tui::theme::Theme;

/// Renders the Settings modal.
pub(super) fn draw_settings(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    modal: &SettingsModal,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 92, 28);
    hits.modal_area = popup;
    let mut lines = Vec::new();

    build_submode_lines(app, modal, &mut lines);

    if let Some(msg) = &modal.message {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("● {msg}"),
            Style::new().fg(theme.accent),
        )));
    }
    if matches!(modal.mode, SettingsSubMode::List) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            t(locale, "settings.hint"),
            theme.muted(),
        )));
    }

    let active_line = lines
        .iter()
        .position(|line| {
            line.spans
                .first()
                .is_some_and(|span| span.content.starts_with("▸ "))
        })
        .unwrap_or(0);
    let visible = usize::from(popup.height.saturating_sub(4));
    let scroll = active_line.saturating_sub(visible.saturating_sub(1));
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
                    format!(" {} ", t(locale, "settings.title")),
                    theme.strong(),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Fills `lines` with the content for the active Settings sub-mode.
fn build_submode_lines(app: &App, modal: &SettingsModal, lines: &mut Vec<Line<'static>>) {
    let theme = app.theme();
    match &modal.mode {
        SettingsSubMode::PatInput { input } => push_pat_input_lines(theme, input, lines),
        SettingsSubMode::DeviceFlow { login } => push_device_flow_lines(app, login, lines),
        SettingsSubMode::GistLink {
            input,
            gists,
            cursor,
        } => push_gist_link_lines(theme, input, gists, *cursor, lines),
        SettingsSubMode::List => build_settings_list(app, modal, lines),
    }
}

fn push_pat_input_lines(theme: Theme, input: &str, lines: &mut Vec<Line<'static>>) {
    lines.push(Line::from(Span::styled(
        "Enter GitHub Personal Access Token (classic or fine-grained with gist scope):",
        theme.strong(),
    )));
    lines.push(Line::from(""));
    let masked = "•".repeat(input.chars().count());
    lines.push(Line::from(Span::styled(
        format!("> {masked}_"),
        Style::new().fg(theme.accent),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter save & verify    Esc back",
        theme.muted(),
    )));
}

fn push_device_flow_lines(
    app: &App,
    login: &chipacabra_core::github_device::DeviceLogin,
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    lines.push(Line::from(Span::styled(
        format!("{spinner} GitHub Device Flow Login"),
        Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("1. Open:  ", theme.muted()),
        Span::styled(
            login.verification_uri.clone(),
            Style::new().fg(theme.accent),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("2. Code:  ", theme.muted()),
        Span::styled(login.user_code.clone(), theme.pill_active()),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "o / Enter open browser    y copy code    Esc cancel",
        theme.muted(),
    )));
}

fn push_gist_link_lines(
    theme: Theme,
    input: &str,
    gists: &[chipacabra_core::gist_sync::GistSummary],
    cursor: usize,
    lines: &mut Vec<Line<'static>>,
) {
    lines.push(Line::from(Span::styled(
        "Link existing GitHub Gist (type ID/URL or pick from list):",
        theme.strong(),
    )));
    lines.push(Line::from(Span::styled(
        format!("> {input}_"),
        Style::new().fg(theme.accent),
    )));
    lines.push(Line::from(""));
    for (idx, gist) in gists.iter().enumerate() {
        let active = idx == cursor;
        let style = if active {
            theme.row_highlight()
        } else {
            Style::new().fg(theme.text)
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{}{}  {}",
                if active { "▸ " } else { "  " },
                gist.id,
                gist.description.as_deref().unwrap_or("")
            ),
            style,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "↑/↓ pick    Enter link & sync    Esc back",
        theme.muted(),
    )));
}

fn push_settings_row(
    lines: &mut Vec<Line<'static>>,
    theme: Theme,
    active: bool,
    label: &str,
    value: String,
    danger: bool,
) {
    let marker = if active { "▸ " } else { "  " };
    let style = if active {
        theme.row_highlight()
    } else if danger {
        Style::new().fg(theme.danger)
    } else {
        Style::new().fg(theme.text)
    };
    let val_style = if active {
        style
    } else {
        Style::new().fg(theme.accent)
    };
    lines.push(Line::from(vec![
        Span::styled(format!("{marker}{label:<34} "), style),
        Span::styled(value, val_style),
    ]));
}

fn push_section_header(
    lines: &mut Vec<Line<'static>>,
    theme: Theme,
    locale: Locale,
    title_key: &str,
    summary: &str,
    ok: bool,
) {
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(t(locale, title_key), theme.strong()),
        Span::styled(
            format!("  ({summary})"),
            if ok {
                Style::new().fg(theme.fresh)
            } else {
                theme.muted()
            },
        ),
    ]));
}

fn build_settings_list(app: &App, modal: &SettingsModal, lines: &mut Vec<Line<'static>>) {
    let items = modal.items();
    push_appearance_section(app, modal, &items, lines);
    push_github_section(app, modal, &items, lines);
    push_sync_section(app, modal, &items, lines);
    push_schedule_section(app, modal, &items, lines);
}

fn push_appearance_section(
    app: &App,
    modal: &SettingsModal,
    items: &[SettingsItem],
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let locale = app.locale();
    lines.push(Line::from(Span::styled(
        t(locale, "settings.sectionAppearance"),
        theme.strong(),
    )));
    for (idx, item) in items.iter().enumerate() {
        let active = idx == modal.cursor;
        match item {
            SettingsItem::SelfUpdate => push_settings_row(
                lines,
                theme,
                active,
                t(locale, "settings.selfUpdate"),
                format!("v{}", env!("CARGO_PKG_VERSION")),
                false,
            ),
            SettingsItem::Theme => push_settings_row(
                lines,
                theme,
                active,
                t(locale, "settings.theme"),
                i18n::theme_label(locale, app.theme_mode()).to_owned(),
                false,
            ),
            SettingsItem::IconColor => push_settings_row(
                lines,
                theme,
                active,
                t(locale, "settings.iconColor"),
                i18n::icon_color_label(locale, app.icon_color()).to_owned(),
                false,
            ),
            SettingsItem::Language => push_settings_row(
                lines,
                theme,
                active,
                t(locale, "settings.language"),
                i18n::language_label(locale, app.language()).to_owned(),
                false,
            ),
            SettingsItem::Mouse => push_settings_row(
                lines,
                theme,
                active,
                t(locale, "settings.mouse"),
                t(
                    locale,
                    if app.mouse_enabled() {
                        "settings.on"
                    } else {
                        "settings.off"
                    },
                )
                .to_owned(),
                false,
            ),
            _ => {}
        }
    }
}

fn push_github_section(
    app: &App,
    modal: &SettingsModal,
    items: &[SettingsItem],
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let locale = app.locale();
    let summary = modal.github.as_ref().map_or_else(
        || "loading...".to_owned(),
        |gh| {
            if gh.authenticated {
                let login = gh.login.as_deref().unwrap_or("signed in");
                let quota = gh
                    .remaining
                    .zip(gh.rate_limit)
                    .map_or_else(String::new, |(rem, lim)| format!(" · {rem}/{lim} API"));
                format!("@{login}{quota}")
            } else {
                t(locale, "settings.githubNotSignedIn").to_owned()
            }
        },
    );
    let ok = modal.github.as_ref().is_some_and(|gh| gh.authenticated);
    let mut header_pushed = false;
    for (idx, item) in items.iter().enumerate() {
        let active = idx == modal.cursor;
        let (label_key, danger) = match item {
            SettingsItem::GithubDeviceLogin => ("settings.githubDeviceLogin", false),
            SettingsItem::GithubPatLogin => ("settings.githubPatLogin", false),
            SettingsItem::GithubLogout => ("settings.githubLogout", true),
            _ => continue,
        };
        if !header_pushed {
            push_section_header(lines, theme, locale, "settings.sectionGithub", &summary, ok);
            header_pushed = true;
        }
        push_settings_row(
            lines,
            theme,
            active,
            t(locale, label_key),
            String::new(),
            danger,
        );
    }
}

fn push_sync_section(
    app: &App,
    modal: &SettingsModal,
    items: &[SettingsItem],
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let locale = app.locale();
    let summary = modal.sync.as_ref().map_or_else(
        || "loading...".to_owned(),
        |info| {
            info.gist_id.as_deref().map_or_else(
                || t(locale, "settings.syncDisabled").to_owned(),
                |id| {
                    let short = id.get(..8).unwrap_or(id);
                    format!("Gist {short}…")
                },
            )
        },
    );
    let ok = modal
        .sync
        .as_ref()
        .is_some_and(|info| info.gist_id.is_some());
    let mut header_pushed = false;
    for (idx, item) in items.iter().enumerate() {
        let active = idx == modal.cursor;
        let (label_key, danger) = match item {
            SettingsItem::SyncEnable => ("settings.syncEnable", false),
            SettingsItem::SyncLink => ("settings.syncLink", false),
            SettingsItem::SyncNow => ("settings.syncNow", false),
            SettingsItem::SyncDisconnect => ("settings.syncDisconnect", false),
            SettingsItem::SyncDelete => ("settings.syncDelete", true),
            _ => continue,
        };
        if !header_pushed {
            push_section_header(lines, theme, locale, "settings.sectionSync", &summary, ok);
            header_pushed = true;
        }
        push_settings_row(
            lines,
            theme,
            active,
            t(locale, label_key),
            String::new(),
            danger,
        );
    }
}

fn push_schedule_section(
    app: &App,
    modal: &SettingsModal,
    items: &[SettingsItem],
    lines: &mut Vec<Line<'static>>,
) {
    let theme = app.theme();
    let locale = app.locale();
    let summary = modal.schedule.as_ref().map_or_else(
        || "loading...".to_owned(),
        |st| {
            if st.enabled {
                st.detail.clone()
            } else {
                t(locale, "settings.off").to_owned()
            }
        },
    );
    let ok = modal.schedule.as_ref().is_some_and(|st| st.enabled);
    let mut header_pushed = false;
    for (idx, item) in items.iter().enumerate() {
        let active = idx == modal.cursor;
        let (label_key, danger) = match item {
            SettingsItem::ScheduleNotify => ("settings.scheduleEnableNotify", false),
            SettingsItem::ScheduleAuto => ("settings.scheduleEnableAuto", false),
            SettingsItem::ScheduleDisable => ("settings.scheduleDisable", true),
            _ => continue,
        };
        if !header_pushed {
            push_section_header(
                lines,
                theme,
                locale,
                "settings.sectionSchedule",
                &summary,
                ok,
            );
            header_pushed = true;
        }
        push_settings_row(
            lines,
            theme,
            active,
            t(locale, label_key),
            String::new(),
            danger,
        );
    }
}
