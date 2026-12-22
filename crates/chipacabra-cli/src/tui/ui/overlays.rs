//! Detail, confirmation and GitHub source picker overlays.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use super::popup_rect;
use crate::tui::app::learn::LearnState;
use crate::tui::model::{ConfirmState, DetailOverlay};

/// Renders the scrollable detail/release-notes overlay.
pub(super) fn draw_detail(frame: &mut Frame, area: Rect, detail: &DetailOverlay) {
    let popup = popup_rect(area, 100, 30);
    let lines: Vec<Line> = detail
        .lines
        .iter()
        .map(|line| Line::from(line.clone()))
        .collect();
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((detail.scroll, 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(detail.title.clone()),
        );
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Renders the destructive-action confirmation modal.
pub(super) fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &ConfirmState) {
    let popup = popup_rect(area, 80, 8);
    let lines = vec![
        Line::from(confirm.prompt.clone()),
        Line::from(""),
        Line::from(Span::styled(
            "y / Enter confirm    n / Esc cancel",
            Style::new().fg(Color::Yellow),
        )),
    ];
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .alignment(ratatui::layout::Alignment::Center)
        .block(Block::default().borders(Borders::ALL).title(" Confirm "));
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Renders the source picker, asset prompt or manual URL prompt.
pub(super) fn draw_learn(frame: &mut Frame, area: Rect, state: &LearnState) {
    let popup = popup_rect(area, 100, 28);
    let (title, lines, scroll) = match state {
        LearnState::Candidates {
            app_name,
            matches,
            packages,
            cursor,
        } => candidates_view(
            app_name,
            matches,
            packages,
            *cursor,
            popup.height.saturating_sub(2),
        ),
        LearnState::Asset {
            app_name,
            repo,
            input,
            error,
        } => asset_view(app_name, repo, input, error.as_deref()),
        LearnState::Manual {
            app_name,
            input,
            error,
        } => manual_view(app_name, input, error.as_deref()),
    };
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Builds title, lines and scroll offset for ranked candidates.
fn candidates_view(
    app_name: &str,
    matches: &[chipacabra_core::matching::RepoMatch],
    packages: &[chipacabra_core::ops::PackageCandidate],
    cursor: usize,
    height: u16,
) -> (String, Vec<Line<'static>>, usize) {
    let mut lines = Vec::new();
    append_repo_lines(&mut lines, matches, cursor);
    append_package_lines(&mut lines, matches.len(), packages, cursor);
    let visible = usize::from(height);
    let scroll = cursor.saturating_sub(visible.saturating_sub(1));
    (
        format!(" Source for {app_name} (Enter add, a asset, u URL, Esc cancel) "),
        lines,
        scroll,
    )
}

/// Appends GitHub repository candidates to the overlay lines.
fn append_repo_lines(
    lines: &mut Vec<Line<'static>>,
    matches: &[chipacabra_core::matching::RepoMatch],
    cursor: usize,
) {
    for (index, matched) in matches.iter().enumerate() {
        let marker = if index == cursor { "> " } else { "  " };
        let candidate = &matched.candidate;
        let language = candidate.language.as_deref().unwrap_or("unknown");
        let pushed = candidate
            .pushed_at
            .as_deref()
            .map_or("unknown", |date| date.get(..10).unwrap_or(date));
        let mut text = format!(
            "{marker}{}  score {}  ★ {}  {language}  updated {pushed}",
            candidate.full_name, matched.score, candidate.stars
        );
        if candidate.archived {
            text.push_str("  archived");
        }
        if candidate.fork {
            text.push_str("  fork");
        }
        let style = if index == cursor {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::from(Span::styled(text, style)));
        if let Some(description) = &candidate.description {
            lines.push(Line::from(format!("     {description}")));
        }
    }
}

/// Appends package-manager candidates to the overlay lines.
fn append_package_lines(
    lines: &mut Vec<Line<'static>>,
    offset: usize,
    packages: &[chipacabra_core::ops::PackageCandidate],
    cursor: usize,
) {
    if packages.is_empty() {
        return;
    }
    lines.push(Line::from(Span::styled(
        "Package managers:",
        Style::new().add_modifier(Modifier::BOLD),
    )));
    for (package_offset, package) in packages.iter().enumerate() {
        let index = offset + package_offset;
        let marker = if index == cursor { "> " } else { "  " };
        let version = package.version.as_deref().unwrap_or("unknown");
        let text = format!(
            "{marker}{}  {}  {}  [{}]",
            package.name, package.id, version, package.source
        );
        let style = if index == cursor {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::from(Span::styled(text, style)));
    }
}

/// Builds title, lines and scroll offset for the asset prompt.
fn asset_view(
    app_name: &str,
    repo: &str,
    input: &str,
    error: Option<&str>,
) -> (String, Vec<Line<'static>>, usize) {
    let mut lines = vec![
        Line::from(format!("Asset substring for {app_name} -> {repo}")),
        Line::from("Leave empty to let chipacabra choose the asset."),
        Line::from(""),
        Line::from(format!("> {input}_")),
    ];
    if let Some(error) = error {
        lines.push(Line::from(Span::styled(
            error.to_owned(),
            Style::new().fg(Color::Red),
        )));
    }
    (
        " Asset substring (Enter add, Esc cancel) ".to_owned(),
        lines,
        0,
    )
}

/// Builds title, lines and scroll offset for the manual URL prompt.
fn manual_view(
    app_name: &str,
    input: &str,
    error: Option<&str>,
) -> (String, Vec<Line<'static>>, usize) {
    let mut lines = vec![
        Line::from(format!("GitHub repository for {app_name}")),
        Line::from(""),
        Line::from(format!("> {input}_")),
    ];
    if let Some(error) = error {
        lines.push(Line::from(Span::styled(
            error.to_owned(),
            Style::new().fg(Color::Red),
        )));
    }
    (
        " Paste URL or owner/repo (Enter add, Esc cancel) ".to_owned(),
        lines,
        0,
    )
}

#[cfg(test)]
mod tests {
    use chipacabra_core::matching::{RepoCandidate, RepoMatch};
    use chipacabra_core::ops::PackageCandidate;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::draw_learn;
    use crate::tui::app::learn::LearnState;

    fn draw_text(state: &LearnState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).expect("terminal");
        terminal
            .draw(|frame| {
                let area = frame.area();
                draw_learn(frame, area, state);
            })
            .expect("draws");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn draws_repository_and_package_candidates() {
        let state = LearnState::Candidates {
            app_name: "Example".to_owned(),
            matches: vec![RepoMatch {
                candidate: RepoCandidate {
                    full_name: "owner/example".to_owned(),
                    description: Some("An example".to_owned()),
                    stars: 7,
                    archived: false,
                    fork: false,
                    language: Some("Rust".to_owned()),
                    pushed_at: Some("2026-12-01T00:00:00Z".to_owned()),
                    updated_at: None,
                    html_url: None,
                },
                score: 70,
            }],
            packages: vec![PackageCandidate {
                name: "Example".to_owned(),
                id: "Vendor.Example".to_owned(),
                version: Some("1.0".to_owned()),
                source: "winget".to_owned(),
            }],
            cursor: 1,
        };
        let text = draw_text(&state);
        assert!(text.contains("owner/example"));
        assert!(text.contains("Package managers"));
        assert!(text.contains("Vendor.Example"));
    }

    #[test]
    fn draws_asset_prompt() {
        let text = draw_text(&LearnState::Asset {
            app_name: "Example".to_owned(),
            repo: "owner/example".to_owned(),
            input: "macos".to_owned(),
            error: Some("bad asset".to_owned()),
        });
        assert!(text.contains("Asset substring"));
        assert!(text.contains("owner/example"));
        assert!(text.contains("bad asset"));
    }
}
