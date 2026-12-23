//! Background transitions, overlays, confirmations and section actions for the TUI.

use std::time::Instant;

use chipacabra_app::OperationContext;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::rows::UpdateRow;
use super::{App, row_update};
use crate::tui::format;
use crate::tui::model::{AppsSubTab, CleanupSubTab, PendingAction, Phase, Section};
use crate::tui::worker;

impl App {
    /// Remembers a failed startup profile sync for the banner.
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

    /// Starts a background host check (plus WSL2 on Windows and Doctor health check).
    pub(in crate::tui) fn start_check(&mut self) {
        self.phase = Phase::Checking;
        self.operation_context = None;
        self.errors.clear();
        self.failed_updates.clear();
        self.failed_operations.clear();
        self.progress = None;
        self.check_percent = 0;
        self.check_stages.clear();
        self.install_stage = None;
        self.stage_started = None;
        self.blockers.clear();
        self.confirm = None;
        self.detail = None;
        self.learn = None;
        self.uninstall_modal = None;
        self.filter.editing = false;
        "checking for updates...".clone_into(&mut self.status);

        if self.workers_enabled() {
            worker::spawn_check_host(self.profile_path.clone(), self.tx.clone());
            if cfg!(windows) {
                self.wsl_progress = Some((0, "preparing WSL2 check...".to_owned()));
                worker::spawn_check_wsl(self.profile_path.clone(), self.tx.clone());
            }
            if self.doctor_checks.is_empty() {
                worker::spawn_doctor(self.tx.clone());
            }
        }
    }

    /// Starts installing selected updates (or the highlighted update if none are checked).
    pub(super) fn start_install(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let mut selected = self.selected_updates();
        if selected.is_empty()
            && let Some(row) = self.updates_visible().get(self.cursor()).cloned()
            && let Some(update) = row_update(&self.results, &row)
            && matches!(row, UpdateRow::Active(_) | UpdateRow::WslUpdate(_))
        {
            selected.push(update.clone());
        }
        if selected.is_empty() {
            self.set_status("nothing selected: press space to toggle an update");
            return;
        }
        self.run_install_batch(selected);
    }

    /// Retries updates that failed in the previous install batch.
    pub(super) fn retry_failed_updates(&mut self) {
        if self.busy() || self.failed_updates.is_empty() {
            return;
        }
        let keys: Vec<String> = self
            .failed_updates
            .iter()
            .map(|(key, _)| key.clone())
            .collect();
        let updates: Vec<_> = keys
            .iter()
            .filter_map(|key| self.results.find_target(key))
            .collect();
        if updates.is_empty() {
            self.failed_updates.clear();
            return;
        }
        self.run_install_batch(updates);
    }

    /// Starts an install batch for the given list of updates.
    fn run_install_batch(&mut self, updates: Vec<chipacabra_core::model::AppUpdate>) {
        if let Err(error) = crate::tui::authorize_updates(&updates) {
            self.set_status(&error);
            return;
        }
        let total = updates.len();
        let context = OperationContext::new();
        self.failed_updates.clear();
        self.begin_operation(
            context.clone(),
            Phase::Installing,
            format!("installing {total} update(s)..."),
        );
        self.progress = Some((0, total, "preparing...".to_owned()));
        self.stage_started = Some(Instant::now());
        if self.workers_enabled() {
            worker::spawn_install(self.profile.clone(), updates, context, self.tx.clone());
        }
    }

    /// Starts a mutating background operation with a common phase/status setup.
    pub(super) fn begin_operation(
        &mut self,
        context: OperationContext,
        phase: Phase,
        status: String,
    ) {
        self.operation_context = Some(context);
        self.phase = phase;
        self.errors.clear();
        self.failed_operations.clear();
        self.progress = None;
        self.install_stage = None;
        self.stage_started = Some(Instant::now());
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

    /// Loads maintenance plan asynchronously if not loaded yet.
    pub(super) fn ensure_maintenance_loaded(&mut self) {
        if self.cleanup_sub_tab == CleanupSubTab::Maintenance
            && self.maintenance_actions.is_empty()
            && !self.maintenance_loading
        {
            self.reload_maintenance();
        }
    }

    /// Reloads lazily loaded section data when first opened.
    pub(super) fn reload_section_if_needed(&mut self) {
        match self.section {
            Section::Cleanup => self.ensure_maintenance_loaded(),
            Section::Activity if self.history.is_empty() => self.reload_history(),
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
            Section::Updates | Section::Apps => self.start_check(),
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.start_check(),
                CleanupSubTab::Maintenance => self.reload_maintenance(),
            },
            Section::Activity => {
                self.reload_history();
                self.set_status(format!("loaded {} history entries", self.history.len()));
            }
        }
    }

    /// Loads maintenance actions asynchronously for all known providers.
    pub(super) fn reload_maintenance(&mut self) {
        self.action_selected.clear();
        if self.workers_enabled() {
            self.maintenance_loading = true;
            let providers = chipacabra_app::cleanup::default_maintenance_providers();
            worker::spawn_maintenance_plan(providers, self.tx.clone());
        } else {
            let providers = chipacabra_app::cleanup::default_maintenance_providers();
            self.maintenance_actions = chipacabra_app::cleanup::maintenance_plan(&providers);
            self.maintenance_loading = false;
            self.clamp_cursor();
        }
    }

    /// Loads history entries from disk.
    pub(super) fn reload_history(&mut self) {
        self.history = chipacabra_app::activity::history();
        self.clamp_cursor();
    }

    /// Triggers the primary action bar button for the active section.
    pub(super) fn trigger_primary_action(&mut self) {
        match self.section {
            Section::Updates => self.start_install(),
            Section::Apps => self.start_uninstall_flow(),
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.confirm_clean(),
                CleanupSubTab::Maintenance => self.confirm_maintenance(),
            },
            Section::Activity => self.open_history_details(),
        }
    }

    /// Triggers the secondary action bar button for the active section.
    pub(super) fn trigger_secondary_action(&mut self) {
        match self.section {
            Section::Updates => self.toggle_skip_current(),
            Section::Apps => {
                let unmanaged = self
                    .apps_visible()
                    .get(self.cursor())
                    .is_some_and(|row| !row.managed());
                if unmanaged {
                    self.learn_current_unmanaged();
                } else {
                    self.open_app_details();
                }
            }
            Section::Cleanup => self.open_quarantine_modal(),
            Section::Activity => self.open_log_overlay(),
        }
    }

    /// Triggers the tertiary action bar button for the active section.
    pub(super) fn trigger_tertiary_action(&mut self) {
        if self.section == Section::Updates {
            self.start_uninstall_flow();
        }
    }

    /// Handles keys specific to the active section.
    pub(super) fn on_section_key(&mut self, key: KeyEvent) {
        match self.section {
            Section::Updates => self.on_updates_key(key),
            Section::Apps => self.on_apps_key(key),
            Section::Cleanup => self.on_cleanup_key(key),
            Section::Activity => self.on_activity_key(key),
        }
    }

    /// Updates-section key bindings.
    fn on_updates_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('n') => self.open_update_details(),
            KeyCode::Char('i') => self.toggle_skip_current(),
            KeyCode::Char('x') => self.start_uninstall_flow(),
            KeyCode::Char('g') => self.toggle_group_mode(),
            KeyCode::Char('p') => self.cycle_provider_filter(),
            KeyCode::Char('o') => self.open_current_release_url(),
            KeyCode::Char('y') => self.copy_current_cli(),
            KeyCode::Char('R') => self.retry_failed_updates(),
            KeyCode::Char('l') => {
                if !self.busy() {
                    self.switch_to_unmanaged();
                }
            }
            KeyCode::Char('c') if !self.blockers.is_empty() => self.close_blockers_and_retry(),
            KeyCode::Char('u') => self.start_install(),
            KeyCode::Enter if !self.toggle_current_group() => self.open_update_details(),
            _ => {}
        }
    }

    /// Jumps to the unmanaged applications sub-tab in Apps.
    fn switch_to_unmanaged(&mut self) {
        self.section = Section::Apps;
        self.apps_sub_tab = AppsSubTab::Unmanaged;
        self.provider_filter = None;
        self.filter.text.clear();
        self.filter.editing = false;
        self.clamp_cursor();
        self.set_status("unmanaged applications: press Enter to find a source");
    }

    /// Apps-section key bindings.
    fn on_apps_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('[') | KeyCode::Left => {
                let tab = self.apps_sub_tab.previous();
                self.set_apps_sub_tab(tab);
            }
            KeyCode::Char(']') | KeyCode::Right => {
                let tab = self.apps_sub_tab.next();
                self.set_apps_sub_tab(tab);
            }
            KeyCode::Char('p') => self.cycle_provider_filter(),
            KeyCode::Char('e') => self.reveal_current_path(),
            KeyCode::Char('n') => self.open_app_details(),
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
            KeyCode::Char('x') => self.start_uninstall_flow(),
            _ => {}
        }
    }

    /// Cleanup-section key bindings.
    fn on_cleanup_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('[' | ']') | KeyCode::Left | KeyCode::Right => {
                self.cleanup_sub_tab = self.cleanup_sub_tab.toggle();
                self.ensure_maintenance_loaded();
                self.clamp_cursor();
            }
            KeyCode::Char('u') => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.confirm_clean(),
                CleanupSubTab::Maintenance => self.confirm_maintenance(),
            },
            KeyCode::Char('e') => self.reveal_current_path(),
            KeyCode::Enter | KeyCode::Char('n') => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.open_leftover_details(),
                CleanupSubTab::Maintenance => self.open_action_details(),
            },
            _ => {}
        }
    }

    /// Activity-section key bindings.
    fn on_activity_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Enter | KeyCode::Char('n')) {
            self.open_history_details();
        }
    }

    /// Opens the highlighted update's release URL in the default browser.
    fn open_current_release_url(&mut self) {
        let Some(row) = self.updates_visible().get(self.cursor()).cloned() else {
            return;
        };
        let Some(update) = row_update(&self.results, &row) else {
            return;
        };
        let Some(url) = &update.release_url else {
            self.set_status("no release URL available for this update");
            return;
        };
        match chipacabra_app::settings::open_browser(url) {
            Ok(()) => self.set_status(format!("opened {url}")),
            Err(error) => self.set_status(format!("cannot open browser: {error}")),
        }
    }

    /// Copies the highlighted update's CLI upgrade command via OSC 52.
    fn copy_current_cli(&mut self) {
        let Some(row) = self.updates_visible().get(self.cursor()).cloned() else {
            return;
        };
        let Some(update) = row_update(&self.results, &row) else {
            return;
        };
        let cmd = format::cli_command_for_update(update);
        format::copy_osc52(&cmd);
        self.set_status(format!("copied: {cmd}"));
    }

    /// Reveals the highlighted app or leftover's path in the OS file manager.
    fn reveal_current_path(&mut self) {
        let path = match self.section {
            Section::Apps => self
                .apps_visible()
                .get(self.cursor())
                .and_then(|row| chipacabra_app::keys::install_path(&row.app)),
            Section::Cleanup if self.cleanup_sub_tab == CleanupSubTab::Leftovers => self
                .leftovers_visible()
                .get(self.cursor())
                .and_then(|item| item.path.as_ref().map(|p| p.display().to_string())),
            _ => None,
        };
        let Some(path) = path else {
            self.set_status("no local path available to reveal");
            return;
        };
        match format::reveal_path(&path) {
            Ok(()) => self.set_status(format!("revealed {path}")),
            Err(error) => self.set_status(format!("cannot reveal path: {error}")),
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
