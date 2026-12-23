//! Detail, session-log and help overlays for the TUI.

use chipacabra_core::leftovers::LeftoverRisk;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, row_update};
use crate::tui::format;
use crate::tui::i18n::{self, t};
use crate::tui::model::DetailOverlay;

impl App {
    /// Opens release notes / full details for the highlighted update.
    pub(super) fn open_update_details(&mut self) {
        let Some(row) = self.updates_visible().get(self.cursor()).cloned() else {
            return;
        };
        let Some(update) = row_update(&self.results, &row) else {
            return;
        };
        let installed = update
            .app
            .version
            .as_ref()
            .map_or_else(|| "unknown".to_owned(), ToString::to_string);
        let mut lines = vec![
            format!("{}: {installed} -> {}", update.app.name, update.available),
            format!("provider: {}", format::provider_label(update)),
            format!("package:  {}", update.package),
            format!("cli:      {}", format::cli_command_for_update(update)),
        ];
        if let Some(date) = &update.available_released {
            lines.push(format!("released: {date}"));
        }
        if let Some(url) = &update.release_url {
            lines.push(format!("release:  {url}"));
        }
        lines.push(String::new());
        match &update.release_notes {
            Some(notes) => lines.extend(notes.lines().map(str::to_owned)),
            None => lines.push(t(self.locale(), "inspector.noNotes").to_owned()),
        }
        self.detail = Some(DetailOverlay {
            title: " Release notes (j/k scroll, Esc close) ".to_owned(),
            lines,
            scroll: 0,
        });
    }

    /// Opens details for the highlighted application.
    pub(super) fn open_app_details(&mut self) {
        let rows = self.apps_visible();
        let Some(row) = rows.get(self.cursor()) else {
            return;
        };
        let mut lines = vec![
            format!("name:   {}", row.app.name),
            format!("kind:   {}", row.kind),
            format!("source: {}", row.source),
        ];
        if let Some(version) = &row.app.version {
            lines.push(format!("version:   {version}"));
        }
        if let Some(publisher) = &row.app.publisher {
            lines.push(format!("publisher: {publisher}"));
        }
        if let Some(path) = chipacabra_app::keys::install_path(&row.app) {
            lines.push(format!("path:      {path}"));
        }
        if let Some(bundle) = &row.app.meta.bundle_id {
            lines.push(format!("bundle id: {bundle}"));
        }
        if let Some(update) = &row.update {
            lines.push(format!("package:   {}", update.package));
            lines.push(format!("provider:  {}", update.provider));
            if let Some(notes) = &update.release_notes {
                lines.push(String::new());
                lines.push("Release notes:".to_owned());
                lines.extend(notes.lines().map(str::to_owned));
            }
        }
        if let Some(reason) = &row.reason {
            lines.push(format!("reason:    {reason}"));
        }
        self.detail = Some(DetailOverlay {
            title: format!(" {} (j/k scroll, Esc close) ", row.app.name),
            lines,
            scroll: 0,
        });
    }

    /// Opens details for the highlighted leftover.
    pub(super) fn open_leftover_details(&mut self) {
        let rows = self.leftovers_visible();
        let Some(item) = rows.get(self.cursor()).copied() else {
            return;
        };
        let risk = match item.risk {
            LeftoverRisk::Safe => "safe",
            LeftoverRisk::Review => "review",
            LeftoverRisk::Risky => "risky",
        };
        self.detail = Some(DetailOverlay {
            title: format!(" {} (j/k scroll, Esc close) ", item.name),
            lines: vec![
                format!("id:     {}", item.id),
                format!(
                    "kind:   {}",
                    i18n::leftover_kind_label(self.locale(), item.kind)
                ),
                format!("risk:   {risk}"),
                format!(
                    "size:   {} ({} bytes)",
                    chipacabra_core::storage::human_bytes(item.size_bytes),
                    item.size_bytes
                ),
                format!("reason: {}", item.reason),
                format!("detail: {}", item.detail),
                format!(
                    "path:   {}",
                    item.path
                        .as_ref()
                        .map_or_else(String::new, |path| path.display().to_string())
                ),
            ],
            scroll: 0,
        });
    }

    /// Opens details for the highlighted maintenance action.
    pub(super) fn open_action_details(&mut self) {
        let rows = self.actions_visible();
        let Some(action) = rows.get(self.cursor()).copied() else {
            return;
        };
        let mut lines = vec![
            format!("id:       {}", action.id),
            format!("provider: {}", action.provider),
            format!("kind:     {}", action.kind),
            format!(
                "size:     {}",
                action.size_bytes.map_or_else(
                    || "unknown".to_owned(),
                    chipacabra_core::storage::human_bytes
                )
            ),
        ];
        if action.requires_admin {
            lines.push("requires administrator rights".to_owned());
        }
        if let Some(command) = &action.command {
            lines.push(format!("command:  {command}"));
        }
        for path in &action.paths {
            lines.push(format!("path:     {path}"));
        }
        self.detail = Some(DetailOverlay {
            title: format!(" {} (j/k scroll, Esc close) ", action.id),
            lines,
            scroll: 0,
        });
    }

    /// Opens details for the highlighted history entry.
    pub(super) fn open_history_details(&mut self) {
        let rows = self.history_visible();
        let Some(entry) = rows.get(self.cursor()).copied() else {
            return;
        };
        self.detail = Some(DetailOverlay {
            title: format!(" {} (j/k scroll, Esc close) ", entry.name),
            lines: vec![
                format!("time:    {}", format::format_timestamp(entry.timestamp)),
                format!("action:  {}", entry.action),
                format!("name:    {}", entry.name),
                format!("package: {}", entry.package.as_deref().unwrap_or("-")),
                format!("result:  {}", if entry.ok { "ok" } else { "failed" }),
                format!("detail:  {}", entry.detail),
            ],
            scroll: 0,
        });
    }

    /// Opens the session operation log overlay (`L`).
    pub(super) fn open_log_overlay(&mut self) {
        let mut lines = Vec::new();
        if let Some(path) = &self.log_path {
            lines.push(format!("log file: {}", path.display()));
            lines.push(String::new());
        }
        if !self.errors.is_empty() {
            lines.push("Provider errors:".to_owned());
            for err in &self.errors {
                lines.push(format!("  ! {err}"));
            }
            lines.push(String::new());
        }
        if self.log_lines.is_empty() {
            lines.push("No session log entries yet.".to_owned());
        } else {
            lines.extend(self.log_lines.iter().cloned());
        }
        self.detail = Some(DetailOverlay {
            title: format!(
                " {} (j/k scroll, Esc close) ",
                t(self.locale(), "modal.logTitle")
            ),
            lines,
            scroll: 0,
        });
    }

    /// Opens the keyboard & mouse shortcuts help overlay (`?`).
    pub(super) fn open_help_overlay(&mut self) {
        let lines = vec![
            "Navigation:".to_owned(),
            "  1-4 / Tab / Shift+Tab   Switch main sections (Updates, Apps, Cleanup, Activity)".to_owned(),
            "  j/k or ↑/↓              Move cursor".to_owned(),
            "  J/K                     Scroll right Inspector panel".to_owned(),
            "  [ / ] or ← / →          Switch sub-tabs in Apps & Cleanup".to_owned(),
            "  I                       Toggle right Inspector panel".to_owned(),
            String::new(),
            "Filtering & Grouping:".to_owned(),
            "  / or Ctrl+K             Live search filter (Esc clears)".to_owned(),
            "  p                       Cycle provider filter".to_owned(),
            "  g                       Toggle Flat / By-provider grouping (Updates)".to_owned(),
            String::new(),
            "Actions:".to_owned(),
            "  Space / a               Toggle selection / Toggle all visible".to_owned(),
            "  u                       Install updates / Clean leftovers / Run maintenance".to_owned(),
            "  i                       Skip or restore update".to_owned(),
            "  x                       Uninstall with interactive preview".to_owned(),
            "  Enter / n               Details / Release notes / Find source (unmanaged)".to_owned(),
            "  o / e / y               Open release URL / Reveal path / Copy CLI command".to_owned(),
            "  r / R                   Refresh check / Retry failed updates".to_owned(),
            String::new(),
            "Tools & Modals:".to_owned(),
            "  z                       Quarantine / Undo cleanup picker".to_owned(),
            "  d                       Environment diagnostics (Doctor) & auto-fix".to_owned(),
            "  s                       Settings (Theme, Language, Mouse, GitHub, Gist Sync, Scheduler)".to_owned(),
            "  L                       Session operation log".to_owned(),
            "  ?                       This help".to_owned(),
            "  q / Ctrl+C              Quit (Esc/c cancels active operation)".to_owned(),
            String::new(),
            "Mouse:".to_owned(),
            "  Click Rail / sub-tabs / rows / action bar buttons; wheel scrolls list or Inspector.".to_owned(),
            "  Hold Shift/Option while dragging to select terminal text.".to_owned(),
        ];
        self.detail = Some(DetailOverlay {
            title: format!(
                " {} (j/k scroll, Esc close) ",
                t(self.locale(), "modal.helpTitle")
            ),
            lines,
            scroll: 0,
        });
    }

    /// Scrolls or closes the active detail overlay.
    pub(super) fn on_detail_key(&mut self, key: KeyEvent) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'n' | '?') => self.detail = None,
            KeyCode::Up | KeyCode::Char('k') => {
                detail.scroll = detail.scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                detail.scroll = detail.scroll.saturating_add(1);
            }
            KeyCode::PageUp => {
                detail.scroll = detail.scroll.saturating_sub(10);
            }
            KeyCode::PageDown => {
                detail.scroll = detail.scroll.saturating_add(10);
            }
            _ => {}
        }
    }
}
