//! Rendering of the terminal UI.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, TableState};

use super::app::App;
use super::model::{Phase, Section};

mod overlays;
mod sections;
mod updates;

/// Spinner frames while a background operation runs.
pub(super) const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Renders one frame of the terminal UI.
pub(super) fn draw(frame: &mut Frame, app: &App, table_state: &mut TableState) {
    let [header, tabs, body, log_area, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(5),
        Constraint::Length(2),
    ])
    .areas(frame.area());

    draw_header(frame, header, app);
    draw_tabs(frame, tabs, app);
    match app.section() {
        Section::Updates => updates::draw_body(frame, body, app, table_state),
        section => sections::draw_body(frame, body, app, section),
    }
    draw_log(frame, log_area, app);
    draw_footer(frame, footer, app);
    if let Some(detail) = app.detail() {
        overlays::draw_detail(frame, frame.area(), detail);
    }
    if let Some(confirm) = app.confirm_state() {
        overlays::draw_confirm(frame, frame.area(), confirm);
    }
    if let Some(state) = app.learn_state() {
        overlays::draw_learn(frame, frame.area(), state);
    }
}

/// Human-readable phase label.
pub(super) fn phase_label(phase: Phase) -> &'static str {
    match phase {
        Phase::Checking => "checking",
        Phase::Ready => "ready",
        Phase::Installing => "installing",
        Phase::Uninstalling => "uninstalling",
        Phase::Cleaning => "cleaning",
        Phase::Maintaining => "maintaining",
        Phase::Fixing => "fixing",
    }
}

/// Top line with section, phase and counts.
fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(
        " chipacabra | {} | {} updates | {} selected",
        phase_label(app.phase()),
        app.results().updates.len(),
        app.selected_count()
    );
    let style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(Span::styled(title, style)), area);
}

/// Section tab bar.
fn draw_tabs(frame: &mut Frame, area: Rect, app: &App) {
    let mut spans = Vec::new();
    for (index, section) in Section::ALL.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let active = *section == app.section();
        let label = format!(" {} {} ", section.number(), section.title());
        let style = if active {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        spans.push(Span::styled(label, style));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Operation log tail and first provider error.
fn draw_log(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines: Vec<Line> = Vec::new();
    for error in app.errors().iter().take(2) {
        lines.push(Line::from(Span::styled(
            format!("error: {error}"),
            Style::new().fg(Color::Red),
        )));
    }
    let remaining = usize::from(area.height.saturating_sub(2)).saturating_sub(lines.len());
    let tail: Vec<&String> = app.log_lines().iter().rev().take(remaining).collect();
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
    let paragraph = Paragraph::new(lines).block(
        ratatui::widgets::Block::default()
            .borders(ratatui::widgets::Borders::ALL)
            .title(title),
    );
    frame.render_widget(paragraph, area);
}

/// Key help for the active section.
fn section_help(section: Section) -> &'static str {
    match section {
        Section::Updates => {
            "↑/↓ move  space select  a all  / filter  n notes  i skip  u install  r refresh  q quit"
        }
        Section::Apps => {
            "↑/↓ move  space select  a all  / filter  Enter details/source  x uninstall  r refresh  q quit"
        }
        Section::Cleanup => {
            "↑/↓ move  space select  a safe  / filter  u clean  z undo  Enter details  q quit"
        }
        Section::Maintenance => {
            "↑/↓ move  space select  a all  / filter  u run  Enter details  r reload  q quit"
        }
        Section::Activity => "↑/↓ move  / filter  Enter details  r reload  q quit",
        Section::Doctor => "↑/↓ move  / filter  f fix  Enter details  r recheck  q quit",
    }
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
    let status = match app.results().sync_error.as_deref() {
        Some(error) => format!("{status}   sync error: {}", error.replace('\n', "; ")),
        None => status,
    };
    frame.render_widget(Paragraph::new(Span::styled(status, style)), status_area);
    let help_style = Style::new().fg(Color::DarkGray);
    frame.render_widget(
        Paragraph::new(Span::styled(section_help(app.section()), help_style)),
        help_area,
    );
}

/// Centered popup rectangle with a margin.
pub(super) fn popup_rect(area: Rect, max_width: u16, max_height: u16) -> Rect {
    let width = area.width.saturating_sub(4).min(max_width);
    let height = area.height.saturating_sub(4).min(max_height);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use chipacabra_app::CheckResults;
    use chipacabra_core::config::Profile;
    use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};
    use chipacabra_core::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };
    use chipacabra_core::ops::UpToDateApp;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::widgets::TableState;

    use super::draw;
    use crate::tui::app::App;
    use crate::tui::model::WorkerEvent;

    fn update() -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("KDE.krita"),
                name: "Krita".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::WindowsRegistry,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: "KDE.krita".to_owned(),
            available: "2.0".to_owned(),
            provider: "winget".to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: Some("New brushes".to_owned()),
            release_url: None,
            scope: Scope::Host,
        }
    }

    fn ready_app() -> App {
        let mut results = CheckResults::default();
        results.updates.push(update());
        results.leftovers.push(Leftover {
            id: "leftover:1".to_owned(),
            kind: LeftoverKind::OrphanedApp,
            name: "Orphan".to_owned(),
            detail: "files are gone".to_owned(),
            path: None,
            reason: "missing files".to_owned(),
            size_bytes: 1024,
            risk: LeftoverRisk::Safe,
            detail_message: None,
            reason_message: None,
        });
        results.up_to_date.push(UpToDateApp {
            app: InstalledApp {
                entry_id: EntryId::new("test:krita"),
                name: "Krita Stable".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::MacApplication,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            provider: "brew".to_owned(),
            source: Some("krita".to_owned()),
        });
        let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
        app.apply_event(WorkerEvent::Checked(Ok(results)));
        app
    }

    fn draw_text(app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 32)).expect("terminal");
        let mut state = TableState::default();
        terminal
            .draw(|frame| draw(frame, app, &mut state))
            .expect("frame draws");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn renders_updates_tabs_and_details_overlay() {
        let mut app = ready_app();
        let text = draw_text(&app);
        assert!(text.contains("Krita"));
        assert!(text.contains("2.0"));
        assert!(text.contains("winget"));
        assert!(text.contains("Updates"));
        assert!(text.contains("Apps"));
        assert!(text.contains("Cleanup"));

        app.on_key(key(KeyCode::Char('n')));
        let text = draw_text(&app);
        assert!(text.contains("Release notes"));
        assert!(text.contains("New brushes"));
    }

    #[test]
    fn renders_apps_and_cleanup_confirmation() {
        let mut app = ready_app();
        app.on_key(key(KeyCode::Char('2')));
        let text = draw_text(&app);
        assert!(text.contains("Krita Stable"));
        assert!(text.contains("up to date"));
        assert!(text.contains("Apps"));

        app.on_key(key(KeyCode::Char('3')));
        let text = draw_text(&app);
        assert!(text.contains("Orphan"));
        assert!(text.contains("safe"));
        app.on_key(key(KeyCode::Char(' ')));
        app.on_key(key(KeyCode::Char('u')));
        let text = draw_text(&app);
        assert!(text.contains("Confirm"));
        assert!(text.contains("Clean 1 leftover"));
    }

    #[test]
    fn renders_empty_update_state() {
        let mut app = App::new(Profile::default(), std::path::PathBuf::from("apps.toml"));
        app.apply_event(WorkerEvent::Checked(Ok(CheckResults::default())));
        let text = draw_text(&app);
        assert!(text.contains("No updates"));
        assert!(text.contains("up to date"));
    }
}
