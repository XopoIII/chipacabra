//! Background transitions, overlays, skip and blocker actions for the TUI.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use chipacabra_core::model::AppUpdate;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{Action, Phase, WorkerEvent};

impl App {
    /// Marks the start of a background check.
    pub(crate) fn begin_check(&mut self, rx: Receiver<WorkerEvent>) {
        self.phase = Phase::Checking;
        self.rx = Some(rx);
        self.errors.clear();
        self.progress = None;
        self.filter_editing = false;
        self.details_scroll = None;
        self.unmanaged_open = false;
        self.blockers.clear();
        "checking for updates...".clone_into(&mut self.status);
    }

    /// Marks the start of a background installation.
    pub(crate) fn begin_install(
        &mut self,
        rx: Receiver<WorkerEvent>,
        total: usize,
        log_path: PathBuf,
    ) {
        self.phase = Phase::Installing;
        self.rx = Some(rx);
        self.errors.clear();
        self.details_scroll = None;
        self.blockers.clear();
        self.unmanaged_open = false;
        self.log_tail.clear();
        self.progress = Some((0, total, "preparing...".to_owned()));
        self.log_path = Some(log_path);
        self.status = format!("installing {total} update(s)...");
    }

    /// Clones the selected updates in list order.
    pub(crate) fn selected_updates(&self) -> Vec<AppUpdate> {
        self.selected
            .iter()
            .filter_map(|index| self.updates.get(*index).cloned())
            .collect()
    }

    /// The update under the cursor, when one is visible.
    pub(crate) fn current_update(&self) -> Option<&AppUpdate> {
        self.visible
            .get(self.cursor)
            .and_then(|index| self.updates.get(*index))
    }

    /// Scroll offset of the release-notes overlay while it is open.
    pub(crate) fn details_scroll(&self) -> Option<u16> {
        self.details_scroll
    }

    /// Applications without a known update source.
    pub(crate) fn unmanaged(&self) -> &[chipacabra_core::model::InstalledApp] {
        &self.unmanaged
    }

    /// Whether the unmanaged-apps overlay is open.
    pub(crate) fn unmanaged_open(&self) -> bool {
        self.unmanaged_open
    }

    /// Highlighted row of the unmanaged-apps overlay.
    pub(crate) fn unmanaged_cursor(&self) -> usize {
        self.unmanaged_cursor
    }

    /// Closes processes blocking the last failed install and retries it.
    pub(super) fn close_blockers_and_retry(&mut self) -> Action {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return Action::None;
        }
        let blockers = std::mem::take(&mut self.blockers);
        match chipacabra_core::blockers::close(&blockers) {
            Ok(()) => {
                if self.selected.is_empty() {
                    self.set_status("closed blocking processes; select the update and press u");
                    return Action::None;
                }
                "retrying installation...".clone_into(&mut self.status);
                Action::Install
            }
            Err(error) => {
                self.blockers = blockers;
                self.set_status(format!("cannot close blockers: {error}"));
                Action::None
            }
        }
    }

    /// Skips the offered version of the highlighted update and saves the profile.
    pub(super) fn skip_current(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let Some(update) = self.current_update().cloned() else {
            return;
        };
        let mut profile = self.profile.clone();
        profile.skip_update(&update);
        match profile.save(&self.profile_path) {
            Ok(()) => {
                self.profile = profile;
                self.updates.retain(|candidate| {
                    !(candidate.provider == update.provider
                        && candidate.package == update.package
                        && candidate.scope == update.scope
                        && candidate.app.entry_id == update.app.entry_id)
                });
                self.selected.clear();
                self.refresh_visible();
                self.set_status(format!("skipped {} {}", update.app.name, update.available));
            }
            Err(error) => self.set_status(format!("cannot save profile: {error}")),
        }
    }

    /// Opens the unmanaged-apps overlay when there is anything to show.
    pub(super) fn open_unmanaged(&mut self) {
        if self.unmanaged.is_empty() {
            self.set_status("every installed app has an update source");
            return;
        }
        self.unmanaged_open = true;
        self.unmanaged_cursor = 0;
    }

    /// Handles keys in the unmanaged-apps overlay.
    pub(super) fn on_unmanaged_key(&mut self, key: KeyEvent) -> Action {
        let last = self.unmanaged.len().saturating_sub(1);
        match key.code {
            KeyCode::Esc | KeyCode::Char('l' | 'q') => self.unmanaged_open = false,
            KeyCode::Up | KeyCode::Char('k') => {
                self.unmanaged_cursor = self.unmanaged_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.unmanaged_cursor = self.unmanaged_cursor.saturating_add(1).min(last);
            }
            KeyCode::Enter => return self.learn_current_unmanaged(),
            _ => {}
        }
        Action::None
    }

    /// Adds a GitHub rule for the highlighted unmanaged app and refreshes.
    fn learn_current_unmanaged(&mut self) -> Action {
        let Some(app) = self.unmanaged.get(self.unmanaged_cursor).cloned() else {
            return Action::None;
        };
        let mut profile = self.profile.clone();
        let apps = std::slice::from_ref(&app);
        match chipacabra_core::ops::learn_github(&mut profile, apps, &app.name, None, None, None) {
            Ok(result) => match profile.save(&self.profile_path) {
                Ok(()) => {
                    self.profile = profile;
                    let _ = chipacabra_core::gist_sync::auto_sync(&self.profile_path);
                    self.unmanaged_open = false;
                    self.phase = Phase::Checking;
                    self.status = format!(
                        "learned {} -> github {}; refreshing...",
                        app.name, result.repo
                    );
                    Action::Refresh
                }
                Err(error) => {
                    self.set_status(format!("cannot save profile: {error}"));
                    Action::None
                }
            },
            Err(error) => {
                self.set_status(format!("{}: {error}", app.name));
                Action::None
            }
        }
    }

    /// Opens the release-notes overlay for the highlighted update.
    pub(super) fn open_details(&mut self) {
        if self.current_update().is_some() {
            self.details_scroll = Some(0);
        }
    }

    /// Handles scrolling and closing while the details overlay is open.
    pub(super) fn on_details_key(&mut self, key: KeyEvent) {
        let Some(scroll) = self.details_scroll else {
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('n' | 'q') => self.details_scroll = None,
            KeyCode::Up | KeyCode::Char('k') => {
                self.details_scroll = Some(scroll.saturating_sub(1));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.details_scroll = Some(scroll.saturating_add(1));
            }
            KeyCode::PageUp => {
                self.details_scroll = Some(scroll.saturating_sub(10));
            }
            KeyCode::PageDown => {
                self.details_scroll = Some(scroll.saturating_add(10));
            }
            _ => {}
        }
    }
}
