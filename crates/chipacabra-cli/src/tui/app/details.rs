//! Detail overlays for updates, apps, leftovers, actions, history and doctor checks.

use chipacabra_core::leftovers::LeftoverRisk;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, row_update};
use crate::tui::model::DetailOverlay;

impl App {
    pub(super) fn open_update_details(&mut self) {
        let Some(row) = self.updates_visible().get(self.cursor()).copied() else {
            return;
        };
        let Some(update) = row_update(&self.results, row) else {
            return;
        };
        let installed = update
            .app
            .version
            .as_ref()
            .map_or_else(|| "unknown".to_owned(), ToString::to_string);
        let mut lines = vec![
            format!("{}: {installed} -> {}", update.app.name, update.available),
            format!("provider: {}", update.provider),
        ];
        if let Some(date) = &update.available_released {
            lines.push(format!("released: {date}"));
        }
        if let Some(url) = &update.release_url {
            lines.push(format!("release: {url}"));
        }
        lines.push(String::new());
        match &update.release_notes {
            Some(notes) => lines.extend(notes.lines().map(str::to_owned)),
            None => lines.push("No release notes provided.".to_owned()),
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
            format!("name: {}", row.app.name),
            format!("kind: {}", row.kind),
            format!("source: {}", row.source),
        ];
        if let Some(version) = &row.app.version {
            lines.push(format!("version: {version}"));
        }
        if let Some(publisher) = &row.app.publisher {
            lines.push(format!("publisher: {publisher}"));
        }
        if let Some(path) = chipacabra_app::keys::install_path(&row.app) {
            lines.push(format!("path: {path}"));
        }
        if let Some(bundle) = &row.app.meta.bundle_id {
            lines.push(format!("bundle id: {bundle}"));
        }
        if let Some(update) = &row.update {
            lines.push(format!("package: {}", update.package));
            lines.push(format!("provider: {}", update.provider));
            if let Some(notes) = &update.release_notes {
                lines.push(String::new());
                lines.push("Release notes:".to_owned());
                lines.extend(notes.lines().map(str::to_owned));
            }
        }
        if let Some(reason) = &row.reason {
            lines.push(format!("reason: {reason}"));
        }
        if row.managed() {
            lines.push(String::new());
            lines.push("press x to uninstall, Esc to close".to_owned());
        } else {
            lines.push(String::new());
            lines.push("press Enter to find an update source, Esc to close".to_owned());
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
                format!("id: {}", item.id),
                format!("kind: {}", crate::tools::leftover_kind_label(item.kind)),
                format!("risk: {risk}"),
                format!("size: {} bytes", item.size_bytes),
                format!("reason: {}", item.reason),
                format!("detail: {}", item.detail),
                format!(
                    "path: {}",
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
            format!("id: {}", action.id),
            format!("provider: {}", action.provider),
            format!("kind: {}", action.kind),
            format!(
                "size: {}",
                action
                    .size_bytes
                    .map_or_else(|| "unknown".to_owned(), |bytes| format!("{bytes} bytes"))
            ),
            format!("title key: {}", action.title_key),
            format!("description key: {}", action.description_key),
        ];
        if action.requires_admin {
            lines.push("requires administrator rights".to_owned());
        }
        if let Some(command) = &action.command {
            lines.push(format!("command: {command}"));
        }
        for path in &action.paths {
            lines.push(format!("path: {path}"));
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
                format!("timestamp: {}", entry.timestamp),
                format!("action: {}", entry.action),
                format!("name: {}", entry.name),
                format!("package: {}", entry.package.as_deref().unwrap_or("")),
                format!("result: {}", if entry.ok { "ok" } else { "failed" }),
                format!("detail: {}", entry.detail),
            ],
            scroll: 0,
        });
    }

    /// Opens details for the highlighted doctor check.
    pub(super) fn open_doctor_details(&mut self) {
        let rows = self.doctor_visible();
        let Some(check) = rows.get(self.cursor()).copied() else {
            return;
        };
        self.detail = Some(DetailOverlay {
            title: format!(" {} (j/k scroll, Esc close) ", check.label),
            lines: vec![
                format!("id: {}", check.id),
                format!("label: {}", check.label),
                format!("status: {}", check.status),
                format!("detail: {}", check.detail),
            ],
            scroll: 0,
        });
    }

    /// Scrolls or closes the active detail overlay.
    pub(super) fn on_detail_key(&mut self, key: KeyEvent) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'n') => self.detail = None,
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
