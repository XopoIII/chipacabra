//! Background transitions, overlays, confirmations and section actions for the TUI.

use std::sync::mpsc::Receiver;

use chipacabra_app::OperationContext;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{ConfirmState, PendingAction, Phase, Section, WorkerEvent};
use crate::tui::worker;

impl App {
    /// Remembers a failed startup profile sync for the footer.
    pub(in crate::tui) fn set_sync_error(&mut self, error: String) {
        self.results.sync_error = Some(error);
    }

    /// Exposes the number of visible rows in the active section.
    pub(in crate::tui) fn visible_count(&self) -> usize {
        self.visible_len_state()
    }

    /// Requests cancellation of the active mutating operation.
    pub(super) fn cancel_current_operation(&mut self) -> bool {
        if self.phase == Phase::Checking {
            return false;
        }
        if let Some(context) = &self.operation_context {
            context.cancel();
            self.set_status("cancelling current operation...");
            return true;
        }
        false
    }

    /// Starts a background provider check.
    pub(in crate::tui) fn start_check(&mut self) {
        self.phase = Phase::Checking;
        self.operation_context = None;
        if self.workers_enabled() {
            self.rx = Some(worker::spawn_check(self.profile_path.clone()));
        }
        self.errors.clear();
        self.progress = None;
        self.blockers.clear();
        self.confirm = None;
        self.detail = None;
        self.learn = None;
        self.filter_editing = false;
        "checking for updates...".clone_into(&mut self.status);
    }

    /// Starts installing currently selected updates.
    pub(super) fn start_install(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let selected = self.selected_updates();
        if selected.is_empty() {
            self.set_status("nothing selected: press space to toggle an update");
            return;
        }
        let total = selected.len();
        self.phase = Phase::Installing;
        let context = OperationContext::new();
        self.operation_context = Some(context.clone());
        if self.workers_enabled() {
            self.rx = Some(worker::spawn_install(
                self.profile.clone(),
                selected,
                context,
            ));
        }
        self.errors.clear();
        self.progress = Some((0, total, "preparing...".to_owned()));
        self.log_lines.clear();
        self.blockers.clear();
        self.confirm = None;
        self.detail = None;
        self.set_status(format!("installing {total} update(s)..."));
    }

    /// Starts another background operation with a common phase/status setup.
    pub(super) fn begin_operation(
        &mut self,
        rx: Receiver<WorkerEvent>,
        context: OperationContext,
        phase: Phase,
        status: String,
    ) {
        self.operation_context = Some(context);
        if self.workers_enabled() {
            self.rx = Some(rx);
        }
        self.phase = phase;
        self.errors.clear();
        self.progress = None;
        self.blockers.clear();
        self.confirm = None;
        self.detail = None;
        self.log_lines.clear();
        self.status = status;
    }

    /// Test/helper path that changes phase without spawning a worker.
    fn begin_operation_fake(&mut self, context: OperationContext, phase: Phase, status: String) {
        self.operation_context = Some(context);
        self.phase = phase;
        self.errors.clear();
        self.progress = None;
        self.blockers.clear();
        self.confirm = None;
        self.detail = None;
        self.log_lines.clear();
        self.status = status;
    }

    /// Selected updates in result order.
    pub(super) fn selected_updates(&self) -> Vec<chipacabra_core::model::AppUpdate> {
        self.results
            .updates
            .iter()
            .filter(|update| {
                self.update_selected
                    .contains(&chipacabra_app::update_key(update))
            })
            .cloned()
            .collect()
    }

    /// Reloads lazily loaded section data when first opened.
    pub(super) fn reload_section_if_needed(&mut self) {
        match self.section {
            Section::Maintenance if self.maintenance_actions.is_empty() => {
                self.reload_maintenance();
            }
            Section::Activity if self.history.is_empty() => {
                self.reload_history();
            }
            Section::Doctor if self.doctor_checks.is_empty() => {
                self.reload_doctor();
            }
            _ => {}
        }
    }

    /// Refreshes the current section on `r`.
    pub(super) fn refresh_current_section(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        match self.section {
            Section::Updates | Section::Apps | Section::Cleanup => self.start_check(),
            Section::Maintenance => {
                self.reload_maintenance();
                self.set_status(format!(
                    "loaded {} maintenance action(s)",
                    self.maintenance_actions.len()
                ));
            }
            Section::Activity => {
                self.reload_history();
                self.set_status(format!("loaded {} history entries", self.history.len()));
            }
            Section::Doctor => {
                self.reload_doctor();
                self.set_status(format!(
                    "loaded {} diagnostic checks",
                    self.doctor_checks.len()
                ));
            }
        }
    }

    /// Loads maintenance actions for all known providers.
    fn reload_maintenance(&mut self) {
        let providers = chipacabra_app::cleanup::default_maintenance_providers();
        self.maintenance_actions = chipacabra_app::cleanup::maintenance_plan(&providers);
        self.action_selected.clear();
        self.clamp_cursor();
    }

    /// Loads history entries from disk.
    fn reload_history(&mut self) {
        self.history = chipacabra_app::activity::history();
        self.clamp_cursor();
    }

    /// Runs doctor checks synchronously.
    fn reload_doctor(&mut self) {
        self.doctor_checks = chipacabra_app::diagnostics::doctor_checks();
        self.clamp_cursor();
    }

    /// Handles keys specific to the active section.
    pub(super) fn on_section_key(&mut self, key: KeyEvent) {
        match self.section {
            Section::Updates => self.on_updates_key(key),
            Section::Apps => self.on_apps_key(key),
            Section::Cleanup => self.on_cleanup_key(key),
            Section::Maintenance => self.on_maintenance_key(key),
            Section::Activity => self.on_activity_key(key),
            Section::Doctor => self.on_doctor_key(key),
        }
    }

    /// Updates-section key bindings.
    fn on_updates_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('n') => self.open_update_details(),
            KeyCode::Char('i') => self.toggle_skip_current(),
            KeyCode::Char('l') => {
                if !self.busy() {
                    self.switch_to_unmanaged();
                }
            }
            KeyCode::Char('c') if !self.blockers.is_empty() => self.close_blockers_and_retry(),
            KeyCode::Char('u') | KeyCode::Enter => self.start_install(),
            _ => {}
        }
    }

    /// Jumps to the unmanaged applications in the Apps section.
    fn switch_to_unmanaged(&mut self) {
        self.section = Section::Apps;
        "no source".clone_into(&mut self.filter);
        self.filter_editing = false;
        self.reload_section_if_needed();
        self.clamp_cursor();
        self.set_status("unmanaged applications: press Enter to find a source");
    }

    /// Apps-section key bindings.
    fn on_apps_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char('l') => {
                if self
                    .apps_visible()
                    .get(self.cursor())
                    .is_some_and(|row| !row.managed())
                {
                    self.learn_current_unmanaged();
                } else if matches!(key.code, KeyCode::Enter) {
                    self.open_app_details();
                }
            }
            KeyCode::Char('x') | KeyCode::Char('u') => self.confirm_uninstall(),
            _ => {}
        }
    }

    /// Cleanup-section key bindings.
    fn on_cleanup_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('u') => self.confirm_clean(),
            KeyCode::Char('z') => self.undo_latest(),
            KeyCode::Enter => self.open_leftover_details(),
            _ => {}
        }
    }

    /// Maintenance-section key bindings.
    fn on_maintenance_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('u') => self.confirm_maintenance(),
            KeyCode::Enter => self.open_action_details(),
            _ => {}
        }
    }

    /// Activity-section key bindings.
    fn on_activity_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Enter) {
            self.open_history_details();
        }
    }

    /// Doctor-section key bindings.
    fn on_doctor_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('f') => {
                if self.busy() {
                    self.set_status("wait for the current operation to finish");
                    return;
                }
                self.confirm = Some(ConfirmState {
                    prompt: "Apply safe automatic fixes for failing checks?".to_owned(),
                    action: PendingAction::DoctorFix,
                });
            }
            KeyCode::Enter => self.open_doctor_details(),
            _ => {}
        }
    }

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
            PendingAction::Uninstall { keys } => {
                let updates: Vec<_> = keys
                    .iter()
                    .filter_map(|key| self.results.find_target(key))
                    .collect();
                if updates.is_empty() {
                    self.set_status("nothing to uninstall");
                    return;
                }
                let selections: Vec<chipacabra_app::removal::UninstallSelection> = updates
                    .iter()
                    .map(|update| chipacabra_app::removal::UninstallSelection {
                        key: chipacabra_app::update_key(update),
                        selected: None,
                    })
                    .collect();
                let context = OperationContext::new();
                let status = format!("uninstalling {} application(s)...", keys.len());
                if self.workers_enabled() {
                    let rx = worker::spawn_uninstall(updates, selections, context.clone());
                    self.begin_operation(rx, context, Phase::Uninstalling, status);
                } else {
                    self.begin_operation_fake(context, Phase::Uninstalling, status);
                }
            }
            PendingAction::Clean { items } => {
                let context = OperationContext::new();
                let status = "cleaning leftovers...".to_owned();
                if self.workers_enabled() {
                    let rx = worker::spawn_cleanup(items, context.clone());
                    self.begin_operation(rx, context, Phase::Cleaning, status);
                } else {
                    self.begin_operation_fake(context, Phase::Cleaning, status);
                }
            }
            PendingAction::Maintenance { actions } => {
                let count = actions.len();
                let context = OperationContext::new();
                let status = format!("running {count} maintenance action(s)...");
                if self.workers_enabled() {
                    let rx = worker::spawn_maintenance(actions, context.clone());
                    self.begin_operation(rx, context, Phase::Maintaining, status);
                } else {
                    self.begin_operation_fake(context, Phase::Maintaining, status);
                }
            }
            PendingAction::DoctorFix => {
                let context = OperationContext::new();
                let status = "applying doctor fixes...".to_owned();
                if self.workers_enabled() {
                    let rx = worker::spawn_doctor_fix(self.profile_path.clone(), context.clone());
                    self.begin_operation(rx, context, Phase::Fixing, status);
                } else {
                    self.begin_operation_fake(context, Phase::Fixing, status);
                }
            }
        }
    }
}
