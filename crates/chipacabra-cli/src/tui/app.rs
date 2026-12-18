//! TUI state and key handling, independent of the terminal backend.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use chipacabra_core::config::Profile;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops::CheckReport;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::model::{Action, Phase, WorkerEvent};

/// All mutable UI state.
#[derive(Debug)]
pub(super) struct App {
    profile: Profile,
    profile_path: PathBuf,
    updates: Vec<AppUpdate>,
    visible: Vec<usize>,
    selected: BTreeSet<usize>,
    cursor: usize,
    filter: String,
    filter_editing: bool,
    phase: Phase,
    status: String,
    errors: Vec<String>,
    progress: Option<(usize, usize, String)>,
    log_tail: Vec<String>,
    log_path: Option<PathBuf>,
    tick: usize,
    quit: bool,
    /// Scroll offset while the release-notes overlay is open.
    details_scroll: Option<u16>,
    /// Processes that blocked the last install and can be closed to retry.
    blockers: Vec<chipacabra_core::blockers::Blocker>,
    /// Applications no provider or rule can update.
    unmanaged: Vec<chipacabra_core::model::InstalledApp>,
    /// Whether the unmanaged-apps overlay is open.
    unmanaged_open: bool,
    /// Highlighted row in the unmanaged-apps overlay.
    unmanaged_cursor: usize,
    rx: Option<Receiver<WorkerEvent>>,
}

impl App {
    /// Creates the initial state before the first check starts.
    pub(super) fn new(profile: Profile, profile_path: PathBuf) -> Self {
        Self {
            profile,
            profile_path,
            updates: Vec::new(),
            visible: Vec::new(),
            selected: BTreeSet::new(),
            cursor: 0,
            filter: String::new(),
            filter_editing: false,
            phase: Phase::Checking,
            status: "starting check...".to_owned(),
            errors: Vec::new(),
            progress: None,
            log_tail: Vec::new(),
            log_path: None,
            tick: 0,
            quit: false,
            details_scroll: None,
            blockers: Vec::new(),
            unmanaged: Vec::new(),
            unmanaged_open: false,
            unmanaged_cursor: 0,
            rx: None,
        }
    }

    /// The loaded profile, shared with worker threads.
    pub(super) fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Updates from the last completed check.
    pub(super) fn updates(&self) -> &[AppUpdate] {
        &self.updates
    }

    /// Indices into [`App::updates`] that pass the current filter.
    pub(super) fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// Index of the highlighted visible row.
    pub(super) fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the update at `index` is selected.
    pub(super) fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    /// How many updates are selected.
    pub(super) fn selected_count(&self) -> usize {
        self.selected.len()
    }

    /// Current filter text.
    pub(super) fn filter(&self) -> &str {
        &self.filter
    }

    /// Whether keystrokes edit the filter.
    pub(super) fn filter_editing(&self) -> bool {
        self.filter_editing
    }

    /// Current phase.
    pub(super) fn phase(&self) -> Phase {
        self.phase
    }

    /// One-line status message.
    pub(super) fn status(&self) -> &str {
        &self.status
    }

    /// Provider errors from the last check.
    pub(super) fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Current install progress: done count, total count and app name.
    pub(super) fn progress(&self) -> Option<&(usize, usize, String)> {
        self.progress.as_ref()
    }

    /// Recent operation lines mirrored from the log.
    pub(super) fn log_tail(&self) -> &[String] {
        &self.log_tail
    }

    /// Path of the operation log for the current or last install run.
    pub(super) fn log_path(&self) -> Option<&Path> {
        self.log_path.as_deref()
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

    /// Marks the start of a background check.
    pub(super) fn begin_check(&mut self, rx: Receiver<WorkerEvent>) {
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
    pub(super) fn begin_install(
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
    pub(super) fn selected_updates(&self) -> Vec<AppUpdate> {
        self.selected
            .iter()
            .filter_map(|index| self.updates.get(*index).cloned())
            .collect()
    }

    /// The update under the cursor, when one is visible.
    pub(super) fn current_update(&self) -> Option<&AppUpdate> {
        self.visible
            .get(self.cursor)
            .and_then(|index| self.updates.get(*index))
    }

    /// Scroll offset of the release-notes overlay while it is open.
    pub(super) fn details_scroll(&self) -> Option<u16> {
        self.details_scroll
    }

    /// Applications without a known update source.
    pub(super) fn unmanaged(&self) -> &[chipacabra_core::model::InstalledApp] {
        &self.unmanaged
    }

    /// Whether the unmanaged-apps overlay is open.
    pub(super) fn unmanaged_open(&self) -> bool {
        self.unmanaged_open
    }

    /// Highlighted row of the unmanaged-apps overlay.
    pub(super) fn unmanaged_cursor(&self) -> usize {
        self.unmanaged_cursor
    }

    /// Handles one key press and reports whether it starts an operation.
    pub(super) fn on_key(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            return self.request_quit();
        }
        if self.unmanaged_open {
            return self.on_unmanaged_key(key);
        }
        if self.details_scroll.is_some() {
            self.on_details_key(key);
            return Action::None;
        }
        if self.filter_editing {
            self.on_filter_key(key);
            return Action::None;
        }
        match key.code {
            KeyCode::Char('q') => return self.request_quit(),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::PageUp => self.move_cursor(-10),
            KeyCode::PageDown => self.move_cursor(10),
            KeyCode::Home | KeyCode::Char('g') => self.cursor = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.cursor = self.visible.len().saturating_sub(1);
            }
            KeyCode::Char(' ') => self.toggle_current(),
            KeyCode::Char('a') => self.toggle_all_visible(),
            KeyCode::Char('/') => self.start_filter(),
            KeyCode::Esc => self.clear_filter(),
            KeyCode::Char('r') => return self.request_refresh(),
            KeyCode::Char('n') => self.open_details(),
            KeyCode::Char('i') => self.skip_current(),
            KeyCode::Char('l') => self.open_unmanaged(),
            KeyCode::Char('c') if !self.blockers.is_empty() => return self.close_blockers_and_retry(),
            KeyCode::Char('u') | KeyCode::Enter => return self.request_install(),
            _ => {}
        }
        Action::None
    }

    /// Closes processes blocking the last failed install and retries it.
    fn close_blockers_and_retry(&mut self) -> Action {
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
    fn skip_current(&mut self) {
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
    fn open_unmanaged(&mut self) {
        if self.unmanaged.is_empty() {
            self.set_status("every installed app has an update source");
            return;
        }
        self.unmanaged_open = true;
        self.unmanaged_cursor = 0;
    }

    /// Handles keys in the unmanaged-apps overlay.
    fn on_unmanaged_key(&mut self, key: KeyEvent) -> Action {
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
        match chipacabra_core::ops::learn_github(
            &mut profile,
            apps,
            &app.name,
            None,
            None,
            None,
        ) {
            Ok(result) => match profile.save(&self.profile_path) {
                Ok(()) => {
                    self.profile = profile;
                    self.unmanaged_open = false;
                    self.phase = Phase::Checking;
                    self.status = format!("learned {} -> github {}; refreshing...", app.name, result.repo);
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
    fn open_details(&mut self) {
        if self.current_update().is_some() {
            self.details_scroll = Some(0);
        }
    }

    /// Handles scrolling and closing while the details overlay is open.
    fn on_details_key(&mut self, key: KeyEvent) {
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

    /// Applies all worker events that are already queued.
    pub(super) fn drain_events(&mut self) {
        let Some(rx) = self.rx.take() else {
            return;
        };
        let mut events = Vec::new();
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        for event in events {
            self.apply_event(event);
        }
        if self.phase == Phase::Ready {
            return;
        }
        if disconnected {
            self.on_worker_lost();
        } else {
            self.rx = Some(rx);
        }
    }

    /// Applies one worker event.
    pub(super) fn apply_event(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Checked(report) => self.on_checked(report),
            WorkerEvent::InstallStarted { done, total, name } => {
                self.progress = Some((done, total, name.clone()));
                self.status = format!("installing {}/{}: {name}", done + 1, total);
                self.push_log(format!("installing {name}"));
            }
            WorkerEvent::InstallFinished {
                name,
                result,
                blockers,
            } => match result {
                Ok(()) => self.push_log(format!("done: {name}")),
                Err(message) => {
                    self.push_log(format!("failed: {name}: {message}"));
                    if !blockers.is_empty() {
                        self.blockers = blockers;
                        let list = chipacabra_core::blockers::describe(&self.blockers);
                        self.push_log(format!("blocked by: {list}"));
                        self.status =
                            format!("{name} is blocked by {list} — press c to close and retry");
                    }
                }
            },
            WorkerEvent::InstallDone { succeeded, failed } => {
                self.phase = Phase::Ready;
                self.progress = None;
                self.status =
                    format!("installation finished: {succeeded} succeeded, {failed} failed");
            }
        }
    }

    /// Handles a completed provider check.
    fn on_checked(&mut self, report: CheckReport) {
        let count = report.updates.len();
        let unmanaged = report.unmanaged.len();
        self.errors = report.errors.iter().map(ToString::to_string).collect();
        self.updates = report.updates;
        self.unmanaged = report.unmanaged;
        self.unmanaged_cursor = 0;
        self.unmanaged_open = false;
        self.selected.clear();
        self.phase = Phase::Ready;
        self.progress = None;
        self.cursor = 0;
        self.refresh_visible();
        let unmanaged_note = if unmanaged > 0 {
            format!("; {unmanaged} without an update source (press l)")
        } else {
            String::new()
        };
        self.status = if !self.errors.is_empty() {
            format!(
                "{count} update(s) available; {} provider error(s) were recorded{unmanaged_note}",
                self.errors.len()
            )
        } else if count == 0 {
            format!("everything is up to date{unmanaged_note}")
        } else {
            format!("{count} update(s) available{unmanaged_note}")
        };
        if count == 0 {
            self.filter_editing = false;
        }
    }

    /// Reports a worker thread that stopped without finishing.
    fn on_worker_lost(&mut self) {
        let message = "background operation stopped unexpectedly".to_owned();
        self.errors.push(message.clone());
        self.phase = Phase::Ready;
        self.progress = None;
        self.status = message;
    }

    /// Handles one key while the filter is being edited.
    fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.filter_editing = false,
            KeyCode::Esc => {
                self.filter.clear();
                self.filter_editing = false;
                self.refresh_visible();
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.refresh_visible();
            }
            KeyCode::Char(character) => {
                self.filter.push(character);
                self.refresh_visible();
            }
            _ => {}
        }
    }

    /// Requests quitting; an installation in progress must finish first.
    fn request_quit(&mut self) -> Action {
        if self.phase == Phase::Installing {
            self.set_status("wait for the installation to finish before quitting");
        } else {
            self.quit = true;
        }
        Action::None
    }

    /// Starts a refresh when idle.
    fn request_refresh(&mut self) -> Action {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return Action::None;
        }
        self.phase = Phase::Checking;
        self.errors.clear();
        self.progress = None;
        "checking for updates...".clone_into(&mut self.status);
        Action::Refresh
    }

    /// Starts installing the selected updates when idle.
    fn request_install(&mut self) -> Action {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return Action::None;
        }
        if self.selected.is_empty() {
            self.set_status("nothing selected: press space to toggle an update");
            return Action::None;
        }
        Action::Install
    }

    /// Moves the highlighted row.
    fn move_cursor(&mut self, delta: isize) {
        let Some(last) = self.visible.len().checked_sub(1) else {
            self.cursor = 0;
            return;
        };
        let next = self.cursor.saturating_add_signed(delta).min(last);
        self.cursor = next;
    }

    /// Toggles selection of the row under the cursor.
    fn toggle_current(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let Some(index) = self.visible.get(self.cursor).copied() else {
            return;
        };
        if !self.selected.remove(&index) {
            self.selected.insert(index);
        }
    }

    /// Selects all visible rows, or clears them when all are already selected.
    fn toggle_all_visible(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let all_selected = !self.visible.is_empty()
            && self
                .visible
                .iter()
                .all(|index| self.selected.contains(index));
        if all_selected {
            for index in &self.visible {
                self.selected.remove(index);
            }
        } else {
            self.selected.extend(self.visible.iter().copied());
        }
    }

    /// Enters filter editing mode.
    fn start_filter(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        self.filter_editing = true;
    }

    /// Clears the filter from normal mode.
    fn clear_filter(&mut self) {
        if self.busy() {
            return;
        }
        if !self.filter.is_empty() {
            self.filter.clear();
            self.refresh_visible();
        }
    }

    /// Rebuilds the visible row list for the current filter.
    fn refresh_visible(&mut self) {
        let needle = self.filter.to_lowercase();
        self.visible = self
            .updates
            .iter()
            .enumerate()
            .filter(|(_, update)| matches_filter(update, &needle))
            .map(|(index, _)| index)
            .collect();
        if self.cursor >= self.visible.len() {
            self.cursor = self.visible.len().saturating_sub(1);
        }
    }

    /// Appends one operation line, keeping a small tail.
    fn push_log(&mut self, line: String) {
        self.log_tail.push(line);
        if self.log_tail.len() > 8 {
            self.log_tail.remove(0);
        }
    }
}

/// Case-insensitive substring match over the columns the user can see.
fn matches_filter(update: &AppUpdate, needle: &str) -> bool {
    needle.is_empty()
        || update.app.name.to_lowercase().contains(needle)
        || update.package.to_lowercase().contains(needle)
        || update.provider.to_lowercase().contains(needle)
        || update.available.to_lowercase().contains(needle)
}

#[cfg(test)]
mod tests;
