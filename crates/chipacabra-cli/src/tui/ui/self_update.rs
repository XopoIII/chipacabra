//! Self-update modal rendering.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

use super::{SPINNER, popup_rect};
use crate::tui::app::App;
use crate::tui::app::self_update::SelfUpdateModal;
use crate::tui::format;
use crate::tui::i18n::{t, t_fmt};
use crate::tui::model::HitMap;
use crate::tui::theme::Theme;

/// Renders the self-update modal for the active [`SelfUpdateModal`] state.
pub(super) fn draw_self_update(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    modal: &SelfUpdateModal,
    hits: &mut HitMap,
) {
    let theme = app.theme();
    let locale = app.locale();
    let popup = popup_rect(area, 88, 24);
    hits.modal_area = popup;
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            t_fmt(
                locale,
                "selfUpdate.currentVersion",
                &[("version", &current)],
            ),
            Style::new().fg(theme.text),
        )),
    ];
    lines.extend(state_lines(app, modal, spinner));
    lines.push(Line::from(""));
    lines.push(hint_line(app, modal));

    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .alignment(Alignment::Left)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(theme.border_focus))
                .style(theme.surface_style())
                .title(Span::styled(
                    format!(" {} ", t(locale, "selfUpdate.title")),
                    theme.strong(),
                )),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Builds the modal body lines for the current state.
fn state_lines(app: &App, modal: &SelfUpdateModal, spinner: &str) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    match modal {
        SelfUpdateModal::Checking => vec![busy_line(
            theme,
            spinner,
            t(locale, "selfUpdate.checking").to_owned(),
        )],
        SelfUpdateModal::Available { update } => available_lines(app, update),
        SelfUpdateModal::UpToDate => vec![Line::from(Span::styled(
            t(locale, "selfUpdate.upToDate"),
            Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
        ))],
        SelfUpdateModal::Downloading {
            downloaded,
            total,
            version,
        } => downloading_lines(app, *downloaded, *total, version, spinner),
        SelfUpdateModal::Installing { version } => {
            let version = format!("v{version}");
            vec![busy_line(
                theme,
                spinner,
                t_fmt(locale, "selfUpdate.installing", &[("version", &version)]),
            )]
        }
        SelfUpdateModal::Installed { version } => {
            let version = format!("v{version}");
            vec![Line::from(Span::styled(
                t_fmt(locale, "selfUpdate.installed", &[("version", &version)]),
                Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
            ))]
        }
        SelfUpdateModal::Error(error) => vec![Line::from(Span::styled(
            t_fmt(locale, "selfUpdate.error", &[("error", error)]),
            Style::new().fg(theme.danger),
        ))],
    }
}

/// Body lines for an available update (version, asset and release date).
fn available_lines(
    app: &App,
    update: &chipacabra_core::self_update::AvailableUpdate,
) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let version = format!("v{}", update.version());
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            t(locale, "selfUpdate.available"),
            Style::new().fg(theme.fresh).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            t_fmt(locale, "selfUpdate.targetVersion", &[("version", &version)]),
            Style::new().fg(theme.accent),
        )),
        Line::from(Span::styled(
            t_fmt(locale, "selfUpdate.asset", &[("name", &update.asset.name)]),
            Style::new().fg(theme.text),
        )),
    ];
    if let Some(size) = update.asset.size {
        let size = chipacabra_core::storage::human_bytes(size);
        lines.push(Line::from(Span::styled(
            t_fmt(locale, "selfUpdate.assetSize", &[("size", &size)]),
            Style::new().fg(theme.text),
        )));
    }
    if let Some(published) = &update.manifest.published_at {
        lines.push(Line::from(Span::styled(
            t_fmt(locale, "selfUpdate.published", &[("date", published)]),
            theme.muted(),
        )));
    }
    lines
}

/// Body lines for an in-progress download with bytes and progress bar.
fn downloading_lines(
    app: &App,
    downloaded: u64,
    total: Option<u64>,
    version: &str,
    spinner: &str,
) -> Vec<Line<'static>> {
    let theme = app.theme();
    let locale = app.locale();
    let version = format!("v{version}");
    let downloaded_text = chipacabra_core::storage::human_bytes(downloaded);
    let line = match total {
        Some(total) => {
            let total_text = chipacabra_core::storage::human_bytes(total);
            t_fmt(
                locale,
                "selfUpdate.downloading",
                &[
                    ("version", &version),
                    ("downloaded", &downloaded_text),
                    ("total", &total_text),
                ],
            )
        }
        None => t_fmt(
            locale,
            "selfUpdate.downloadingUnknown",
            &[("version", &version), ("downloaded", &downloaded_text)],
        ),
    };
    let mut lines = vec![Line::from(""), busy_line(theme, spinner, line)];
    let bar = format::progress_bar(downloaded, total);
    if !bar.is_empty() {
        lines.push(Line::from(Span::styled(bar, Style::new().fg(theme.fresh))));
    }
    lines
}

/// Accent-colored spinner line used by checking/installing/downloading states.
fn busy_line(theme: Theme, spinner: &str, message: String) -> Line<'static> {
    Line::from(Span::styled(
        format!("{spinner} {message}"),
        Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
    ))
}

/// Key hint line matching the active modal state.
fn hint_line(app: &App, modal: &SelfUpdateModal) -> Line<'static> {
    let theme = app.theme();
    let locale = app.locale();
    if modal.is_busy() {
        return Line::from(Span::styled(
            t(locale, "selfUpdate.hintBusy"),
            Style::new().fg(theme.warn),
        ));
    }
    let key = if matches!(modal, SelfUpdateModal::Available { .. }) {
        "selfUpdate.hintAvailable"
    } else {
        "selfUpdate.hintChecking"
    };
    Line::from(Span::styled(t(locale, key), theme.muted()))
}
