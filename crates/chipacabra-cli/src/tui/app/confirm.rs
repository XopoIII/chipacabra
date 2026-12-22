//! Confirmation flows and skip/blocker actions for the TUI.

use chipacabra_app::OperationContext;
use chipacabra_app::cleanup::LeftoverChoice;
use chipacabra_core::leftovers::LeftoverRisk;

use super::rows::UpdateRow;
use super::{App, action_key, row_update};
use crate::tui::model::{ConfirmState, PendingAction, Phase};
use crate::tui::worker;

impl App {
    /// Builds an uninstall confirmation for selected/current applications.
    pub(super) fn confirm_uninstall(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let rows = self.apps_visible();
        let mut keys: Vec<String> = self
            .selected_apps
            .iter()
            .filter(|key| {
                rows.iter()
                    .any(|row| row.key.as_deref() == Some(key.as_str()))
            })
            .cloned()
            .collect();
        if keys.is_empty() {
            let Some(row) = rows.get(self.cursor()) else {
                return;
            };
            let Some(key) = &row.key else {
                self.set_status("this application has no update source; press Enter to find one");
                return;
            };
            keys.push(key.clone());
        }
        let names: Vec<String> = rows
            .iter()
            .filter(|row| row.key.as_ref().is_some_and(|key| keys.contains(key)))
            .map(|row| row.app.name.clone())
            .collect();
        self.confirm = Some(ConfirmState {
            prompt: format!(
                "Uninstall {} application(s): {}?",
                names.len(),
                names.join(", ")
            ),
            action: PendingAction::Uninstall { keys },
        });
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
        let note = if risky > 0 {
            format!(" ({risky} risky)")
        } else {
            String::new()
        };
        self.confirm = Some(ConfirmState {
            prompt: format!("Clean {} leftover(s){note}?", items.len()),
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

    /// Undoes the newest quarantined cleanup.
    pub(super) fn undo_latest(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        if chipacabra_app::cleanup::quarantine_list().is_empty() {
            self.set_status("quarantine is empty");
            return;
        }
        let context = OperationContext::new();
        let rx = worker::spawn_undo(None, context.clone());
        self.begin_operation(
            rx,
            context,
            Phase::Cleaning,
            "restoring latest cleanup...".to_owned(),
        );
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
                if self.selected_updates().is_empty() {
                    self.set_status("closed blocking processes; select the update and press u");
                    return;
                }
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
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let Some(row) = self.updates_visible().get(self.cursor()).copied() else {
            return;
        };
        let Some(update) = row_update(&self.results, row).cloned() else {
            return;
        };
        match row {
            UpdateRow::Active(_) => {
                if let Err(error) =
                    chipacabra_app::updates::skip_update(&self.profile_path, &update)
                {
                    self.set_status(format!("cannot skip update: {error}"));
                    return;
                }
                if let Ok(profile) = chipacabra_app::profile::load(&self.profile_path) {
                    self.profile = profile;
                }
                self.results.updates.retain(|candidate| {
                    chipacabra_app::update_key(candidate) != chipacabra_app::update_key(&update)
                });
                self.results.skipped.push(update.clone());
                self.update_selected
                    .remove(&chipacabra_app::update_key(&update));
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
        }
    }
}
