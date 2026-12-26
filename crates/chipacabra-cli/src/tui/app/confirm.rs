//! Confirmation flows, skip/unskip, blocker retry and quarantine undo picker.

use chipacabra_app::OperationContext;
use chipacabra_app::cleanup::LeftoverChoice;
use chipacabra_core::leftovers::LeftoverRisk;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::rows::UpdateRow;
use super::{App, action_key, row_update};
use crate::tui::model::{ConfirmState, PendingAction, Phase, QuarantineModal, Section};
use crate::tui::worker;

impl App {
    /// Opens the uninstall preview modal for selected/current applications.
    pub(super) fn start_uninstall_flow(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let keys = match self.section {
            Section::Updates => {
                let selected = self.selected_updates();
                if selected.is_empty() {
                    let Some(row) = self.updates_visible().get(self.cursor()).cloned() else {
                        return;
                    };
                    let Some(update) = row_update(&self.results, &row) else {
                        self.set_status("select an application row to uninstall");
                        return;
                    };
                    vec![chipacabra_app::update_key(update)]
                } else {
                    selected.iter().map(chipacabra_app::update_key).collect()
                }
            }
            Section::Apps => {
                let rows = self.apps_visible();
                let mut keys: Vec<String> = rows
                    .iter()
                    .filter_map(|row| row.key.as_deref())
                    .filter(|key| self.selected_apps.contains(*key))
                    .map(str::to_owned)
                    .collect();
                if keys.is_empty() {
                    let Some(row) = rows.get(self.cursor()) else {
                        return;
                    };
                    let Some(key) = &row.key else {
                        self.set_status(
                            "this application has no update source; press Enter to find one",
                        );
                        return;
                    };
                    keys.push(key.clone());
                }
                keys
            }
            Section::System | Section::Cleanup | Section::Activity => return,
        };
        self.request_uninstall_preview(keys);
    }

    /// Builds a leftover cleanup confirmation.
    pub(super) fn confirm_clean(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let mut ids: Vec<String> = self.leftover_selected.iter().cloned().collect();
        if ids.is_empty()
            && let Some(item) = self.leftovers_visible().get(self.cursor())
        {
            ids.push(item.id.clone());
        }
        let items: Vec<LeftoverChoice> = self
            .results
            .leftovers
            .iter()
            .filter(|item| ids.contains(&item.id))
            .map(|item| LeftoverChoice {
                id: item.id.clone(),
                name: item.name.clone(),
                allow_risky: item.risk == LeftoverRisk::Risky,
            })
            .collect();
        if items.is_empty() {
            self.set_status("nothing selected to clean");
            return;
        }
        let risky = self
            .results
            .leftovers
            .iter()
            .filter(|item| ids.contains(&item.id) && item.risk == LeftoverRisk::Risky)
            .count();
        let bytes: u64 = self
            .results
            .leftovers
            .iter()
            .filter(|item| ids.contains(&item.id))
            .map(|item| item.size_bytes)
            .sum();
        let size_note = if bytes > 0 {
            format!(" ({})", chipacabra_core::storage::human_bytes(bytes))
        } else {
            String::new()
        };
        let risky_note = if risky > 0 {
            format!(" · {risky} risky")
        } else {
            String::new()
        };
        self.confirm = Some(ConfirmState {
            prompt: format!("Clean {} leftover(s){size_note}{risky_note}?", items.len()),
            action: PendingAction::Clean { items },
        });
    }

    /// Builds a maintenance confirmation.
    pub(super) fn confirm_maintenance(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let visible = self.actions_visible();
        let mut keys: Vec<String> = self.action_selected.iter().cloned().collect();
        if keys.is_empty()
            && let Some(action) = visible.get(self.cursor())
        {
            keys.push(action_key(action));
        }
        let actions: Vec<(String, String)> = self
            .maintenance_actions
            .iter()
            .filter(|action| keys.contains(&action_key(action)))
            .map(|action| (action.provider.clone(), action.id.clone()))
            .collect();
        if actions.is_empty() {
            self.set_status("nothing selected to clean");
            return;
        }
        self.confirm = Some(ConfirmState {
            prompt: format!("Run {} maintenance action(s)?", actions.len()),
            action: PendingAction::Maintenance { actions },
        });
    }

    /// Opens the Quarantine / Undo picker modal.
    pub(super) fn open_quarantine_modal(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        self.quarantine = chipacabra_app::cleanup::quarantine_list();
        let mut entries = self.quarantine.clone();
        entries.reverse();
        self.quarantine_modal = Some(QuarantineModal { entries, cursor: 0 });
    }

    /// Handles keys while the Quarantine / Undo modal is open.
    pub(super) fn on_quarantine_key(&mut self, key: KeyEvent) {
        let Some(mut modal) = self.quarantine_modal.take() else {
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'z') => return,
            KeyCode::Up | KeyCode::Char('k') => {
                modal.cursor = modal.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if !modal.entries.is_empty() {
                    modal.cursor = (modal.cursor + 1).min(modal.entries.len() - 1);
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = modal.entries.get(modal.cursor) {
                    let id = Some(entry.id.clone());
                    let label = entry.label.clone();
                    let context = OperationContext::new();
                    self.begin_operation(
                        context.clone(),
                        Phase::Cleaning,
                        format!("restoring {label}..."),
                    );
                    if self.workers_enabled() {
                        worker::spawn_undo(id, context, self.tx.clone());
                    }
                    return;
                }
            }
            _ => {}
        }
        self.quarantine_modal = Some(modal);
    }

    /// Closes blocking processes and retries selected updates.
    pub(super) fn close_blockers_and_retry(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let blockers = std::mem::take(&mut self.blockers);
        match chipacabra_app::updates::close_blockers(&blockers) {
            Ok(()) => {
                self.start_install();
            }
            Err(error) => {
                self.blockers = blockers;
                self.set_status(format!("cannot close blockers: {error}"));
            }
        }
    }

    /// Skips or unskips the highlighted update.
    pub(super) fn toggle_skip_current(&mut self) {
        if self.section == Section::System {
            self.set_status("system updates cannot be skipped");
            return;
        }
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let Some(row) = self.updates_visible().get(self.cursor()).cloned() else {
            return;
        };
        let Some(update) = row_update(&self.results, &row).cloned() else {
            return;
        };
        match row {
            UpdateRow::Active(_) | UpdateRow::WslUpdate(_) => {
                if let Err(error) =
                    chipacabra_app::updates::skip_update(&self.profile_path, &update)
                {
                    self.set_status(format!("cannot skip update: {error}"));
                    return;
                }
                if let Ok(profile) = chipacabra_app::profile::load(&self.profile_path) {
                    self.profile = profile;
                }
                let key = chipacabra_app::update_key(&update);
                self.results
                    .updates
                    .retain(|candidate| chipacabra_app::update_key(candidate) != key);
                self.results.skipped.push(update.clone());
                self.update_selected.remove(&key);
                self.set_status(format!("skipped {} {}", update.app.name, update.available));
                self.clamp_cursor();
            }
            UpdateRow::Skipped(_) => {
                match chipacabra_app::updates::unskip_update(&self.profile_path, &update) {
                    Ok(true) => {
                        if let Ok(profile) = chipacabra_app::profile::load(&self.profile_path) {
                            self.profile = profile;
                        }
                        let key = chipacabra_app::update_key(&update);
                        self.results
                            .skipped
                            .retain(|candidate| chipacabra_app::update_key(candidate) != key);
                        self.results.updates.push(update.clone());
                        self.results.updates.sort_by(|left, right| {
                            left.app
                                .name
                                .to_lowercase()
                                .cmp(&right.app.name.to_lowercase())
                                .then_with(|| left.package.cmp(&right.package))
                        });
                        self.set_status(format!(
                            "unskipped {} {}",
                            update.app.name, update.available
                        ));
                        self.clamp_cursor();
                    }
                    Ok(false) => {
                        self.set_status("skipped version was not found in the profile");
                    }
                    Err(error) => self.set_status(format!("cannot unskip update: {error}")),
                }
            }
            UpdateRow::ProviderHeader { .. }
            | UpdateRow::WslDistroHeader { .. }
            | UpdateRow::SkippedHeader { .. } => {}
        }
    }
}

impl App {
    /// Confirmation-modal key bindings.
    pub(super) fn on_confirm_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                if let Some(confirm) = self.confirm.take() {
                    self.execute_confirmed(confirm.action);
                }
            }
            KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => {
                self.confirm = None;
                self.set_status("cancelled");
            }
            _ => {}
        }
    }

    /// Executes a confirmed destructive action.
    fn execute_confirmed(&mut self, action: PendingAction) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        match action {
            PendingAction::Clean { items } => {
                if let Err(error) = crate::tui::authorize_leftovers(&items) {
                    self.set_status(&error);
                    return;
                }
                let context = OperationContext::new();
                self.begin_operation(
                    context.clone(),
                    Phase::Cleaning,
                    "cleaning leftovers...".to_owned(),
                );
                if self.workers_enabled() {
                    worker::spawn_cleanup(items, context, self.tx.clone());
                }
            }
            PendingAction::Maintenance { actions } => {
                if let Err(error) = crate::tui::authorize_maintenance(&actions) {
                    self.set_status(&error);
                    return;
                }
                let count = actions.len();
                let context = OperationContext::new();
                self.begin_operation(
                    context.clone(),
                    Phase::Maintaining,
                    format!("running {count} maintenance action(s)..."),
                );
                if self.workers_enabled() {
                    worker::spawn_maintenance(actions, context, self.tx.clone());
                }
            }
            PendingAction::DoctorFix => {
                let context = OperationContext::new();
                self.begin_operation(
                    context.clone(),
                    Phase::Fixing,
                    "applying doctor fixes...".to_owned(),
                );
                if self.workers_enabled() {
                    worker::spawn_doctor_fix(self.profile_path.clone(), context, self.tx.clone());
                }
            }
            PendingAction::DeleteGist => {
                if let Some(modal) = self.settings_modal.as_mut() {
                    modal.busy = true;
                    modal.message = Some("deleting Gist on GitHub...".to_owned());
                }
                if self.workers_enabled() {
                    worker::spawn_sync_remove(true, self.tx.clone());
                }
            }
        }
    }
}
