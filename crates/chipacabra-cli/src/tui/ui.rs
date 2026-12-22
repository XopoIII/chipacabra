//! Rendering of the terminal UI.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Table, TableState, Wrap};

use super::app::App;
use super::app::learn::LearnState;
use super::model::Phase;

/// Spinner frames while a background check runs.
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Renders one frame of the terminal UI.
pub(super) fn draw(frame: &mut Frame, app: &App, table_state: &mut TableState) {
    let [header, body, log_area, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(5),
        Constraint::Length(2),
    ])
    .areas(frame.area());

    draw_header(frame, header, app);
    match app.phase() {
        Phase::Ready => draw_table(frame, body, app, table_state),
        Phase::Checking => draw_checking(frame, body, app),
        Phase::Installing => draw_installing(frame, body, app),
    }
    draw_log(frame, log_area, app);
    draw_footer(frame, footer, app);
    if let Some(scroll) = app.details_scroll() {
        draw_details(frame, frame.area(), app, scroll);
    }
    if app.unmanaged_open() {
        draw_unmanaged(frame, frame.area(), app);
    }
    if let Some(state) = app.learn_state() {
        draw_learn(frame, frame.area(), state);
    }
}

/// Centered GitHub repository picker or manual URL prompt.
fn draw_learn(frame: &mut Frame, area: Rect, state: &LearnState) {
    let width = (area.width.saturating_sub(4)).min(100);
    let height = (area.height.saturating_sub(4)).min(28);
    let popup = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    let (title, lines, scroll) = match state {
        LearnState::Candidates {
            app_name,
            matches,
            cursor,
        } => {
            let mut lines = Vec::new();
            for (index, matched) in matches.iter().enumerate() {
                let marker = if index == *cursor { "> " } else { "  " };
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
                let style = if index == *cursor {
                    Style::new().add_modifier(Modifier::REVERSED)
                } else {
                    Style::new()
                };
                lines.push(Line::from(Span::styled(text, style)));
                if let Some(description) = &candidate.description {
                    lines.push(Line::from(format!("     {description}")));
                }
            }
            let visible = usize::from(popup.height.saturating_sub(2));
            let scroll = cursor.saturating_sub(visible.saturating_sub(1));
            (
                format!(" GitHub source for {app_name} (Enter add, u paste URL, Esc cancel) "),
                lines,
                scroll,
            )
        }
        LearnState::Manual {
            app_name,
            input,
            error,
        } => {
            let mut lines = vec![
                Line::from(format!("GitHub repository for {app_name}")),
                Line::from(""),
                Line::from(format!("> {input}_")),
            ];
            if let Some(error) = error {
                lines.push(Line::from(Span::styled(
                    error.clone(),
                    Style::new().fg(Color::Red),
                )));
            }
            (
                " Paste URL or owner/repo (Enter add, Esc cancel) ".to_owned(),
                lines,
                0,
            )
        }
    };
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(ratatui::widgets::Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Centered list of applications without an update source.
fn draw_unmanaged(frame: &mut Frame, area: Rect, app: &App) {
    let width = (area.width.saturating_sub(4)).min(90);
    let height = (area.height.saturating_sub(4)).min(26);
    let popup = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    let cursor = app.unmanaged_cursor();
    let mut lines: Vec<Line> = Vec::new();
    for (index, item) in app.unmanaged().iter().enumerate() {
        let marker = if index == cursor { "> " } else { "  " };
        let detail = item
            .meta
            .bundle_id
            .as_deref()
            .or(item.meta.cask_token.as_deref())
            .unwrap_or("");
        let text = if detail.is_empty() {
            format!("{marker}{}", item.name)
        } else {
            format!("{marker}{}  ({detail})", item.name)
        };
        let style = if index == cursor {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::from(Span::styled(text, style)));
    }
    let visible = usize::from(popup.height.saturating_sub(2));
    let scroll = cursor.saturating_sub(visible.saturating_sub(1));
    let title = " Without update source (Enter: find GitHub repo, Esc close) ";
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(ratatui::widgets::Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Centered release-notes overlay for the highlighted update.
fn draw_details(frame: &mut Frame, area: Rect, app: &App, scroll: u16) {
    let Some(update) = app.current_update() else {
        return;
    };
    let width = (area.width.saturating_sub(4)).min(100);
    let height = (area.height.saturating_sub(4)).min(30);
    let popup = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    let installed = update
        .app
        .version
        .as_ref()
        .map_or_else(|| "unknown".to_owned(), ToString::to_string);
    let mut text = vec![
        Line::from(Span::styled(
            format!("{}: {installed} -> {}", update.app.name, update.available),
            Style::new().add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("provider: {}", update.provider)),
    ];
    if let Some(date) = &update.available_released {
        text.push(Line::from(format!("released: {date}")));
    }
    if let Some(url) = &update.release_url {
        text.push(Line::from(format!("release: {url}")));
    }
    text.push(Line::from(""));
    match &update.release_notes {
        Some(notes) => {
            for line in notes.lines() {
                text.push(Line::from(line.to_owned()));
            }
        }
        None => text.push(Line::from("No release notes provided.")),
    }
    let title = " Release notes (j/k scroll, Esc close) ";
    let paragraph = Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0))
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(ratatui::widgets::Clear, popup);
    frame.render_widget(paragraph, popup);
}

/// Top line with phase and counts.
fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let phase = match app.phase() {
        Phase::Checking => "checking",
        Phase::Ready => "ready",
        Phase::Installing => "installing",
    };
    let title = format!(
        " chipacabra | {phase} | {} update(s) | {} selected",
        app.updates().len(),
        app.selected_count()
    );
    let style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(Span::styled(title, style)), area);
}

/// Centered spinner while providers are queried.
fn draw_checking(frame: &mut Frame, area: Rect, app: &App) {
    let spinner = SPINNER[app.ticks() % SPINNER.len()];
    let text = format!("{spinner} checking installed software and update providers...");
    let paragraph = Paragraph::new(text)
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::ALL).title(" Check "));
    frame.render_widget(paragraph, area);
}

/// Progress while selected updates are installed.
fn draw_installing(frame: &mut Frame, area: Rect, app: &App) {
    let (done, total, current) = app
        .progress()
        .cloned()
        .unwrap_or_else(|| (0, 1, "preparing...".to_owned()));
    let ratio = if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0)
    };
    let label = format!("installing {}/{}: {current}", done + 1, total);
    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::ALL).title(" Installing "))
        .gauge_style(Style::new().fg(Color::Cyan))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, area);
}

/// Table of updates with cursor highlighting.
fn draw_table(frame: &mut Frame, area: Rect, app: &App, table_state: &mut TableState) {
    if app.visible().is_empty() {
        let message = if app.updates().is_empty() {
            "No updates for the configured providers."
        } else {
            "No updates match the filter."
        };
        let paragraph = Paragraph::new(message)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL).title(" Updates "));
        frame.render_widget(paragraph, area);
        return;
    }

    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Application"),
        Cell::from("Installed"),
        Cell::from("Available"),
        Cell::from("Provider"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .visible()
        .iter()
        .filter_map(|index| {
            let update = app.updates().get(*index)?;
            let selected = app.is_selected(*index);
            let mark = if selected { "[x]" } else { "[ ]" };
            let mark_style = if selected {
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let installed = update
                .app
                .version
                .as_ref()
                .map_or_else(|| "?".to_owned(), ToString::to_string);
            let provider = update.scope.wsl_distro().map_or_else(
                || update.provider.clone(),
                |distro| format!("{}:{distro}", update.provider),
            );
            Some(Row::new(vec![
                Cell::from(mark).style(mark_style),
                Cell::from(update.app.name.clone()),
                Cell::from(installed),
                Cell::from(update.available.clone()),
                Cell::from(provider),
            ]))
        })
        .collect();

    let widths = [
        Constraint::Length(4),
        Constraint::Min(18),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(14),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Updates ({}) ", app.visible().len())),
        );
    frame.render_stateful_widget(table, area, table_state);
}

/// Operation log tail and provider errors.
fn draw_log(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines: Vec<Line> = Vec::new();
    if let Some(error) = app.errors().first() {
        lines.push(Line::from(Span::styled(
            format!("error: {error}"),
            Style::new().fg(Color::Red),
        )));
    }
    let tail: Vec<&String> = app.log_tail().iter().rev().take(2).collect();
    for line in tail.into_iter().rev() {
        lines.push(Line::from(Span::styled(
            line.clone(),
            Style::new().fg(Color::DarkGray),
        )));
    }
    let title = app
        .log_path()
        .and_then(|path| path.file_name())
        .map_or_else(
            || "Operations".to_owned(),
            |name| format!("Operations ({})", name.to_string_lossy()),
        );
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(paragraph, area);
}

/// Status or filter prompt, plus the key help line.
fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let [status_area, help_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    let (status, style) = if app.filter_editing() {
        (
            format!("/ {}", app.filter()),
            Style::new().fg(Color::Yellow),
        )
    } else if !app.filter().is_empty() {
        (
            format!("filter: {} (Esc clears)   {}", app.filter(), app.status()),
            Style::new(),
        )
    } else {
        (app.status().to_owned(), Style::new())
    };
    let status = match app.sync_error() {
        Some(error) => format!("{status}   sync error: {}", error.replace('\n', "; ")),
        None => status,
    };
    frame.render_widget(Paragraph::new(Span::styled(status, style)), status_area);
    let help =
        "↑/↓ move  space select  a all  / filter  n notes  i skip  u install  r refresh  q quit";
    let help_style = Style::new().fg(Color::DarkGray);
    frame.render_widget(Paragraph::new(Span::styled(help, help_style)), help_area);
}

#[cfg(test)]
mod tests {
    use chipacabra_core::config::Profile;
    use chipacabra_core::model::{
        AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };
    use chipacabra_core::ops::CheckReport;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::widgets::TableState;

    use super::draw;
    use crate::tui::app::App;
    use crate::tui::model::WorkerEvent;

    fn update(name: &str, package: &str) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new(package),
                name: name.to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::WindowsRegistry,
                install: InstallInfo::default(),
                uninstall: None,

                meta: chipacabra_core::model::AppMeta::default(),
            },
            package: package.to_owned(),
            available: "2.0".to_owned(),
            provider: "winget".to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: chipacabra_core::model::Scope::Host,
        }
    }

    #[test]
    fn renders_updates_and_status() {
        let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
        app.apply_event(WorkerEvent::Checked(CheckReport {
            updates: vec![update("Krita", "KDE.krita")],
            skipped: Vec::new(),
            up_to_date: Vec::new(),
            errors: Vec::new(),
            leftovers: Vec::new(),
            unmanaged: Vec::new(),
            wsl_packages: Vec::new(),
        }));
        let mut terminal = Terminal::new(TestBackend::new(90, 24)).expect("test terminal");
        let mut state = TableState::default();
        state.select(Some(0));

        terminal
            .draw(|frame| draw(frame, &app, &mut state))
            .expect("frame draws");

        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(text.contains("Krita"));
        assert!(text.contains("2.0"));
        assert!(text.contains("winget"));
        assert!(text.contains("1 update(s)"));
        assert!(text.contains("q quit"));
    }

    #[test]
    fn renders_an_empty_state() {
        let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
        app.apply_event(WorkerEvent::Checked(CheckReport::default()));
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).expect("test terminal");
        let mut state = TableState::default();

        terminal
            .draw(|frame| draw(frame, &app, &mut state))
            .expect("frame draws");

        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(text.contains("No updates"));
        assert!(text.contains("up to date"));
    }
}
