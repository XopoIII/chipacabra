//! Interactive uninstall preview modal state and key handling.

use std::collections::BTreeSet;

use chipacabra_app::BatchUninstallPlan;
use chipacabra_app::removal::UninstallSelection;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{OperationResult, Phase, WorkerEvent};
use crate::tui::worker;

/// Flattened row inside the uninstall preview modal.
#[derive(Debug, Clone)]
pub(in crate::tui) enum UninstallModalRow {
    /// Header for one application in the plan.
    AppHeader {
        name: String,
        method: String,
        requires_admin: bool,
        command: Option<String>,
        warning: Option<String>,
    },
    /// Selectable leftover item (macOS).
    Item {
        app_index: usize,
        id: String,
        label: String,
        path: Option<String>,
        size: u64,
        risky: bool,
        requires_admin: bool,
    },
}

/// State of the open Uninstall Preview modal.
#[derive(Debug, Clone)]
pub(in crate::tui) struct UninstallModal {
    /// Planned single or batch uninstall entries.
    pub plans: Vec<BatchUninstallPlan>,
    /// Selected item ids per app index.
    pub selected: Vec<BTreeSet<String>>,
    /// Highlighted row index over flattened rows.
    pub cursor: usize,
}

impl UninstallModal {
    /// Builds the modal state from a completed plan with default item selections.
    pub(super) fn from_plans(plans: Vec<BatchUninstallPlan>) -> Self {
        let selected = plans
            .iter()
            .map(|entry| {
                entry
                    .plan
                    .items
                    .iter()
                    .filter(|item| item.enabled)
                    .map(|item| item.id.clone())
                    .collect()
            })
            .collect();
        Self {
            plans,
            selected,
            cursor: 0,
        }
    }

    /// Flattens all apps and their selectable items into display rows.
    pub(in crate::tui) fn rows(&self) -> Vec<UninstallModalRow> {
        let mut out = Vec::new();
        for (app_index, entry) in self.plans.iter().enumerate() {
            out.push(UninstallModalRow::AppHeader {
                name: entry.plan.name.clone(),
                method: entry.plan.method.clone(),
                requires_admin: entry.plan.admin_required,
                command: entry.plan.command.clone(),
                warning: entry.plan.notes.first().cloned(),
            });
            for item in &entry.plan.items {
                out.push(UninstallModalRow::Item {
                    app_index,
                    id: item.id.clone(),
                    label: item.label.clone(),
                    path: item.path.clone(),
                    size: item.size,
                    risky: item.risky,
                    requires_admin: item.requires_admin,
                });
            }
        }
        out
    }

    /// Whether an item id is checked for `app_index`.
    pub(in crate::tui) fn is_item_selected(&self, app_index: usize, id: &str) -> bool {
        self.selected
            .get(app_index)
            .is_some_and(|set| set.contains(id))
    }

    /// Total bytes of currently selected items across all apps.
    pub(in crate::tui) fn selected_bytes(&self) -> u64 {
        let mut total = 0u64;
        for (app_index, entry) in self.plans.iter().enumerate() {
            let Some(set) = self.selected.get(app_index) else {
                continue;
            };
            for item in &entry.plan.items {
                if set.contains(&item.id) {
                    total = total.saturating_add(item.size);
                }
            }
        }
        total
    }

    /// Selects all non-risky items, or clears all if every non-risky item is already selected.
    fn toggle_all_non_risky(&mut self) {
        let any_unselected = self.plans.iter().enumerate().any(|(idx, entry)| {
            let set = &self.selected[idx];
            entry
                .plan
                .items
                .iter()
                .any(|item| !item.risky && !set.contains(&item.id))
        });
        for (idx, entry) in self.plans.iter().enumerate() {
            let set = &mut self.selected[idx];
            set.clear();
            if !any_unselected {
                continue;
            }
            let safe_ids = entry
                .plan
                .items
                .iter()
                .filter(|item| !item.risky)
                .map(|item| item.id.clone());
            set.extend(safe_ids);
        }
    }

    /// Converts modal state into `(keys, selections)` ready for `uninstall_batch`.
    fn into_execution(self) -> (Vec<String>, Vec<UninstallSelection>) {
        let mut keys = Vec::new();
        let mut selections = Vec::new();
        for (entry, set) in self.plans.into_iter().zip(self.selected) {
            let selected = (!entry.plan.items.is_empty()).then(|| set.into_iter().collect());
            keys.push(entry.key.clone());
            selections.push(UninstallSelection {
                key: entry.key,
                selected,
            });
        }
        (keys, selections)
    }
}

impl App {
    /// Opens the uninstall preview modal for selected or highlighted application(s).
    pub(super) fn request_uninstall_preview(&mut self, keys: Vec<String>) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let updates: Vec<_> = keys
            .iter()
            .filter_map(|key| self.results.find_target(key))
            .collect();
        if updates.is_empty() {
            self.set_status("nothing to uninstall");
            return;
        }
        self.phase = Phase::Planning;
        self.set_status(format!(
            "preparing uninstall preview for {} application(s)...",
            updates.len()
        ));
        if self.workers_enabled() {
            worker::spawn_plan_uninstall(updates, self.tx.clone());
        } else {
            let plan = chipacabra_app::removal::plan_uninstall_batch(&updates)
                .map_err(|error| error.to_string());
            self.apply_event(WorkerEvent::UninstallPlanned(plan));
        }
    }

    /// Handles keys while the uninstall preview modal is open.
    pub(super) fn on_uninstall_modal_key(&mut self, key: KeyEvent) {
        let Some(mut modal) = self.uninstall_modal.take() else {
            return;
        };
        let rows = modal.rows();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'n') => {
                self.set_status("uninstall cancelled");
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                modal.cursor = modal.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if !rows.is_empty() {
                    modal.cursor = (modal.cursor + 1).min(rows.len() - 1);
                }
            }
            KeyCode::Char(' ') => {
                if let Some(UninstallModalRow::Item { app_index, id, .. }) = rows.get(modal.cursor)
                    && let Some(set) = modal.selected.get_mut(*app_index)
                    && !set.remove(id)
                {
                    set.insert(id.clone());
                }
            }
            KeyCode::Char('a') => {
                modal.toggle_all_non_risky();
            }
            KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                let (keys, selections) = modal.into_execution();
                self.start_uninstall(keys, selections);
                return;
            }
            _ => {}
        }
        self.uninstall_modal = Some(modal);
    }

    /// Starts the background uninstall batch with the confirmed selections.
    pub(super) fn start_uninstall(
        &mut self,
        keys: Vec<String>,
        selections: Vec<UninstallSelection>,
    ) {
        let updates: Vec<_> = keys
            .iter()
            .filter_map(|key| self.results.find_target(key))
            .collect();
        if updates.is_empty() {
            self.set_status("nothing to uninstall");
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let needs_admin = updates.iter().any(|update| {
                matches!(update.provider.as_str(), "linux" | "snap")
                    || chipacabra_core::uninstall::linux::plan(&update.app)
                        .is_some_and(|plan| plan.admin_required)
            });
            if needs_admin && let Err(error) = crate::tui::authorize_privileged() {
                self.set_status(&error);
                return;
            }
        }
        let total = updates.len();
        let context = chipacabra_app::OperationContext::new();
        self.begin_operation(
            context.clone(),
            Phase::Uninstalling,
            format!("uninstalling {total} application(s)..."),
        );
        self.progress = Some((0, total, "preparing...".to_owned()));
        if self.workers_enabled() {
            worker::spawn_uninstall(updates, selections, context, self.tx.clone());
        } else {
            let _ = OperationResult::Uninstall(chipacabra_app::UninstallBatchSummary::default());
        }
    }
}
