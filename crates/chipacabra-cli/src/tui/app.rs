//! TUI state and key handling, independent of the terminal backend.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use chipacabra_app::{CheckResults, OperationContext};
use chipacabra_core::config::Profile;
use chipacabra_core::doctor::Check;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::state::HistoryEntry;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::model::{ConfirmState, DetailOverlay, Phase, Section, WorkerEvent};

mod actions;
mod confirm;
mod details;
mod events;
pub(super) mod learn;
mod rows;
mod select;
#[cfg(test)]
mod tests;

use learn::LearnState;
pub(super) use rows::AppRow;
pub(super) use rows::UpdateRow;

/// All mutable UI state.
#[derive(Debug)]
pub(super) struct App {
    profile: Profile,
    profile_path: PathBuf,
    results: CheckResults,
    section: Section,
    phase: Phase,
    status: String,
    errors: Vec<String>,
    log_lines: Vec<String>,
    log_path: Option<PathBuf>,
    tick: usize,
    quit: bool,
    filter: String,
    filter_editing: bool,
    cursors: [usize; 6],
    update_selected: BTreeSet<String>,
    selected_apps: BTreeSet<String>,
    leftover_selected: BTreeSet<String>,
    action_selected: BTreeSet<String>,
    detail: Option<DetailOverlay>,
    confirm: Option<ConfirmState>,
    learn: Option<LearnState>,
    blockers: Vec<chipacabra_core::blockers::Blocker>,
    maintenance_actions: Vec<MaintenanceAction>,
    history: Vec<HistoryEntry>,
    doctor_checks: Vec<Check>,
    progress: Option<(usize, usize, String)>,
    operation_context: Option<OperationContext>,
    rx: Option<Receiver<WorkerEvent>>,
    #[cfg(test)]
    gist_push: learn::GistPush,
    #[cfg(test)]
    pub(super) workers_enabled: bool,
}

impl App {
    /// Creates the initial state before the first check starts.
    pub(super) fn new(profile: Profile, profile_path: PathBuf) -> Self {
        Self {
            profile,
            profile_path,
            results: CheckResults::default(),
            section: Section::Updates,
            phase: Phase::Checking,
            status: "starting check...".to_owned(),
            errors: Vec::new(),
            log_lines: Vec::new(),
            log_path: None,
            tick: 0,
            quit: false,
            filter: String::new(),
            filter_editing: false,
            cursors: [0; 6],
            update_selected: BTreeSet::new(),
            selected_apps: BTreeSet::new(),
            leftover_selected: BTreeSet::new(),
            action_selected: BTreeSet::new(),
            detail: None,
            confirm: None,
            learn: None,
            blockers: Vec::new(),
            maintenance_actions: Vec::new(),
            history: Vec::new(),
            doctor_checks: Vec::new(),
            progress: None,
            operation_context: None,
            rx: None,
            #[cfg(test)]
            gist_push: learn::GistPush::Enabled,
            #[cfg(test)]
            workers_enabled: true,
        }
    }

    /// Whether background workers may be spawned (disabled in isolated tests).
    fn workers_enabled(&self) -> bool {
        #[cfg(test)]
        {
            self.workers_enabled
        }
        #[cfg(not(test))]
        {
            let _ = self;
            true
        }
    }

    /// Current GitHub source picker state, when open.
    pub(super) fn learn_state(&self) -> Option<&LearnState> {
        self.learn.as_ref()
    }

    /// Latest check results.
    pub(super) fn results(&self) -> &CheckResults {
        &self.results
    }

    /// Active section.
    pub(super) fn section(&self) -> Section {
        self.section
    }

    /// Current phase.
    pub(super) fn phase(&self) -> Phase {
        self.phase
    }

    /// One-line status message.
    pub(super) fn status(&self) -> &str {
        &self.status
    }

    /// Provider errors from the last check or operation.
    pub(super) fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Recent operation log lines.
    pub(super) fn log_lines(&self) -> &[String] {
        &self.log_lines
    }

    /// Path of the current operation log, when known.
    pub(super) fn log_path(&self) -> Option<&Path> {
        self.log_path.as_deref()
    }

    /// Current filter text.
    pub(super) fn filter(&self) -> &str {
        &self.filter
    }

    /// Whether keystrokes edit the filter.
    pub(super) fn filter_editing(&self) -> bool {
        self.filter_editing
    }

    /// Current install progress: done count, total count and app name.
    pub(super) fn progress(&self) -> Option<&(usize, usize, String)> {
        self.progress.as_ref()
    }

    /// Scrollable overlay, when open.
    pub(super) fn detail(&self) -> Option<&DetailOverlay> {
        self.detail.as_ref()
    }

    /// Confirmation modal, when open.
    pub(super) fn confirm_state(&self) -> Option<&ConfirmState> {
        self.confirm.as_ref()
    }

    /// Loaded maintenance actions.
    #[cfg(test)]
    pub(super) fn maintenance_actions(&self) -> &[MaintenanceAction] {
        &self.maintenance_actions
    }

    /// Loaded doctor checks.
    #[cfg(test)]
    pub(super) fn doctor_checks(&self) -> &[Check] {
        &self.doctor_checks
    }

    /// Active section cursor.
    pub(super) fn cursor(&self) -> usize {
        self.cursors[self.section_index()]
    }

    /// One-based index of the current section.
    fn section_index(&self) -> usize {
        self.section.number().saturating_sub(1)
    }

    /// Visible update rows.
    pub(super) fn updates_visible(&self) -> Vec<UpdateRow> {
        rows::update_rows(&self.results, &self.filter)
    }

    /// Visible application rows.
    pub(super) fn apps_visible(&self) -> Vec<AppRow> {
        rows::app_rows(&self.results, &self.filter)
    }

    /// Visible leftovers.
    pub(super) fn leftovers_visible(&self) -> Vec<&chipacabra_core::leftovers::Leftover> {
        rows::leftover_rows(&self.results, &self.filter)
    }

    /// Visible maintenance actions.
    pub(super) fn actions_visible(&self) -> Vec<&MaintenanceAction> {
        rows::action_rows(&self.maintenance_actions, &self.filter)
    }

    /// Visible history entries.
    pub(super) fn history_visible(&self) -> Vec<&HistoryEntry> {
        rows::history_rows(&self.history, &self.filter)
    }

    /// Visible doctor checks.
    pub(super) fn doctor_visible(&self) -> Vec<&Check> {
        rows::doctor_rows(&self.doctor_checks, &self.filter)
    }

    /// Animation counter, incremented on every frame.
    pub(super) fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    /// Animation counter value.
    pub(super) fn ticks(&self) -> usize {
        self.tick
    }

    /// Whether the user asked to quit.
    pub(super) fn should_quit(&self) -> bool {
        self.quit
    }

    /// Whether a background operation is running.
    pub(super) fn busy(&self) -> bool {
        self.phase != Phase::Ready
    }

    /// Sets a status message.
    pub(super) fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into();
    }

    /// Handles one key press.
    pub(super) fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            self.request_quit();
            return;
        }
        if self.confirm.is_some() {
            self.on_confirm_key(key);
            return;
        }
        if self.learn.is_some() {
            self.on_learn_key(key);
            return;
        }
        if self.detail.is_some() {
            self.on_detail_key(key);
            return;
        }
        if self.filter_editing {
            self.on_filter_key(key);
            return;
        }
        if self.busy()
            && matches!(key.code, KeyCode::Esc | KeyCode::Char('c'))
            && self.cancel_current_operation()
        {
            return;
        }
        match key.code {
            KeyCode::Char('q') => {
                self.request_quit();
                return;
            }
            KeyCode::Char(character @ '1'..='6') => {
                if let Some(number) = character.to_digit(10)
                    && let Some(section) = Section::from_number(number as usize)
                {
                    self.switch_section(section);
                }
                return;
            }
            KeyCode::Tab => {
                self.switch_section(self.section.next());
                return;
            }
            KeyCode::BackTab => {
                self.switch_section(self.section.previous());
                return;
            }
            KeyCode::Esc => {
                if !self.busy() && !self.filter.is_empty() {
                    self.filter.clear();
                    self.clamp_cursor();
                }
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_cursor(-1);
                return;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_cursor(1);
                return;
            }
            KeyCode::PageUp => {
                self.move_cursor(-10);
                return;
            }
            KeyCode::PageDown => {
                self.move_cursor(10);
                return;
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.cursors[self.section_index()] = 0;
                return;
            }
            KeyCode::End | KeyCode::Char('G') => {
                let last = self.visible_len().saturating_sub(1);
                self.cursors[self.section_index()] = last;
                return;
            }
            KeyCode::Char(' ') => {
                self.toggle_current();
                return;
            }
            KeyCode::Char('a') => {
                self.toggle_all_visible();
                return;
            }
            KeyCode::Char('/') => {
                self.start_filter();
                return;
            }
            KeyCode::Char('r') => {
                self.refresh_current_section();
                return;
            }
            _ => {}
        }
        self.on_section_key(key);
    }

    /// Switches to another section and resets the transient filter.
    fn switch_section(&mut self, section: Section) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        self.section = section;
        self.filter.clear();
        self.filter_editing = false;
        self.reload_section_if_needed();
        self.clamp_cursor();
    }

    /// Requests quitting; a mutating operation must finish first.
    fn request_quit(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish before quitting");
        } else {
            self.quit = true;
        }
    }

    /// Appends one operation line, keeping a small tail.
    fn push_log(&mut self, line: String) {
        self.log_lines.push(line);
        if self.log_lines.len() > 200 {
            self.log_lines.remove(0);
        }
    }
}

/// Stable selection key for one maintenance action.
pub(super) fn action_key(action: &MaintenanceAction) -> String {
    format!("{}:{}", action.provider, action.id)
}

/// Helper to fetch an update from a row.
pub(super) fn row_update(results: &CheckResults, row: UpdateRow) -> Option<&AppUpdate> {
    match row {
        UpdateRow::Active(index) => results.updates.get(index),
        UpdateRow::Skipped(index) => results.skipped.get(index),
    }
}
