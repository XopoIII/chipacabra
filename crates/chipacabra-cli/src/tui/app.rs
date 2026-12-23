//! TUI state and key handling, independent of the terminal backend.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use chipacabra_app::{CheckResults, OperationContext};
use chipacabra_core::config::Profile;
use chipacabra_core::doctor::Check;
use chipacabra_core::journal::InterruptedBatch;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::quarantine::Manifest;
use chipacabra_core::state::HistoryEntry;

use super::i18n::{Language, Locale};
use super::model::{
    AppsSubTab, CleanupSubTab, ConfirmState, DetailOverlay, DoctorModal, FilterState, GroupMode,
    HitMap, InspectorPane, Phase, QuarantineModal, Section, UiPrefs, WorkerEvent,
};
use super::theme::{Theme, ThemeMode};

mod actions;
mod confirm;
mod details;
pub(super) mod doctor;
mod events;
mod keys;
pub(super) mod learn;
mod mouse;
mod rows;
mod select;
pub(super) mod settings;
mod settings_events;
#[cfg(test)]
mod tests;
pub(super) mod uninstall;

use learn::LearnState;
pub(super) use rows::{AppRow, NO_SOURCE_PROVIDER, UpdateRow, provider_counts};
use settings::SettingsModal;
use uninstall::UninstallModal;

/// All mutable TUI state.
#[derive(Debug)]
pub(super) struct App {
    profile: Profile,
    profile_path: PathBuf,
    results: CheckResults,
    section: Section,
    apps_sub_tab: AppsSubTab,
    cleanup_sub_tab: CleanupSubTab,
    group_mode: GroupMode,
    provider_filter: Option<String>,
    collapsed_groups: BTreeSet<String>,
    phase: Phase,
    status: String,
    errors: Vec<String>,
    failed_updates: Vec<(String, String)>,
    failed_operations: Vec<String>,
    interrupted: Option<InterruptedBatch>,
    log_lines: Vec<String>,
    log_path: Option<PathBuf>,
    tick: usize,
    quit: bool,
    filter: FilterState,
    cursors: [usize; 4],
    inspector: InspectorPane,
    update_selected: BTreeSet<String>,
    selected_apps: BTreeSet<String>,
    leftover_selected: BTreeSet<String>,
    action_selected: BTreeSet<String>,
    detail: Option<DetailOverlay>,
    confirm: Option<ConfirmState>,
    learn: Option<LearnState>,
    uninstall_modal: Option<UninstallModal>,
    quarantine_modal: Option<QuarantineModal>,
    doctor_modal: Option<DoctorModal>,
    settings_modal: Option<SettingsModal>,
    blockers: Vec<chipacabra_core::blockers::Blocker>,
    maintenance_actions: Vec<MaintenanceAction>,
    maintenance_loading: bool,
    history: Vec<HistoryEntry>,
    quarantine: Vec<Manifest>,
    doctor_checks: Vec<Check>,
    check_percent: u8,
    check_stages: Vec<(u8, String)>,
    wsl_progress: Option<(u8, String)>,
    progress: Option<(usize, usize, String)>,
    install_stage: Option<String>,
    stage_started: Option<Instant>,
    operation_context: Option<OperationContext>,
    prefs: UiPrefs,
    mouse_error: Option<String>,
    pub(super) hit_map: HitMap,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
    #[cfg(test)]
    gist_push: learn::GistPush,
    #[cfg(test)]
    pub(super) workers_enabled: bool,
}

impl App {
    /// Creates the initial state, loading persisted TUI preferences.
    pub(super) fn new(profile: Profile, profile_path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let prefs = UiPrefs::load();
        let interrupted = chipacabra_app::activity::recover_interrupted();
        let history = chipacabra_app::activity::history();
        let quarantine = chipacabra_app::cleanup::quarantine_list();

        let mut collapsed_groups = BTreeSet::new();
        collapsed_groups.insert("skipped".to_owned());

        Self {
            profile,
            profile_path,
            results: CheckResults::default(),
            section: Section::Updates,
            apps_sub_tab: AppsSubTab::All,
            cleanup_sub_tab: CleanupSubTab::Leftovers,
            group_mode: GroupMode::Flat,
            provider_filter: None,
            collapsed_groups,
            phase: Phase::Checking,
            status: "starting check...".to_owned(),
            errors: Vec::new(),
            failed_updates: Vec::new(),
            failed_operations: Vec::new(),
            interrupted,
            log_lines: Vec::new(),
            log_path: None,
            tick: 0,
            quit: false,
            filter: FilterState::default(),
            cursors: [0; 4],
            inspector: InspectorPane::default(),
            update_selected: BTreeSet::new(),
            selected_apps: BTreeSet::new(),
            leftover_selected: BTreeSet::new(),
            action_selected: BTreeSet::new(),
            detail: None,
            confirm: None,
            learn: None,
            uninstall_modal: None,
            quarantine_modal: None,
            doctor_modal: None,
            settings_modal: None,
            blockers: Vec::new(),
            maintenance_actions: Vec::new(),
            maintenance_loading: false,
            history,
            quarantine,
            doctor_checks: Vec::new(),
            check_percent: 0,
            check_stages: Vec::new(),
            wsl_progress: None,
            progress: None,
            install_stage: None,
            stage_started: None,
            operation_context: None,
            prefs,
            mouse_error: None,
            hit_map: HitMap::default(),
            tx,
            rx,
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

    #[cfg(test)]
    pub(super) fn set_test_locale_en(&mut self) {
        self.prefs.language = Language::En;
        self.prefs.locale = Locale::En;
    }

    pub(super) fn theme(&self) -> Theme {
        Theme::for_mode(self.prefs.theme_mode)
    }

    pub(super) fn theme_mode(&self) -> ThemeMode {
        self.prefs.theme_mode
    }

    pub(super) fn language(&self) -> Language {
        self.prefs.language
    }

    pub(super) fn locale(&self) -> Locale {
        self.prefs.locale
    }

    pub(super) fn mouse_enabled(&self) -> bool {
        self.prefs.mouse_enabled
    }

    /// Records or clears the last terminal mouse-capture error.
    pub(in crate::tui) fn set_mouse_error(&mut self, error: Option<String>) {
        self.mouse_error = error;
    }

    /// Last terminal mouse-capture error, if any.
    pub(super) fn mouse_error(&self) -> Option<&str> {
        self.mouse_error.as_deref()
    }

    /// Returns `Some(enabled)` when the user toggled mouse support in Settings.
    pub(super) fn take_mouse_change(&mut self) -> Option<bool> {
        if self.prefs.mouse_dirty {
            self.prefs.mouse_dirty = false;
            Some(self.prefs.mouse_enabled)
        } else {
            None
        }
    }

    pub(super) fn show_inspector(&self) -> bool {
        self.inspector.visible
    }

    pub(super) fn inspector_scroll(&self) -> u16 {
        self.inspector.scroll
    }

    pub(super) fn results(&self) -> &CheckResults {
        &self.results
    }

    pub(super) fn section(&self) -> Section {
        self.section
    }

    pub(super) fn apps_sub_tab(&self) -> AppsSubTab {
        self.apps_sub_tab
    }

    pub(super) fn cleanup_sub_tab(&self) -> CleanupSubTab {
        self.cleanup_sub_tab
    }

    pub(super) fn group_mode(&self) -> GroupMode {
        self.group_mode
    }

    pub(super) fn provider_filter(&self) -> Option<&str> {
        self.provider_filter.as_deref()
    }

    pub(super) fn available_providers(&self) -> Vec<(String, usize)> {
        provider_counts(&self.results, self.section)
    }

    pub(super) fn phase(&self) -> Phase {
        self.phase
    }

    pub(super) fn status(&self) -> &str {
        &self.status
    }

    pub(super) fn errors(&self) -> &[String] {
        &self.errors
    }

    pub(super) fn failed_updates(&self) -> &[(String, String)] {
        &self.failed_updates
    }

    pub(super) fn failed_operations(&self) -> &[String] {
        &self.failed_operations
    }

    pub(super) fn blockers(&self) -> &[chipacabra_core::blockers::Blocker] {
        &self.blockers
    }

    pub(super) fn interrupted(&self) -> Option<&InterruptedBatch> {
        self.interrupted.as_ref()
    }

    pub(super) fn log_path(&self) -> Option<&Path> {
        self.log_path.as_deref()
    }

    pub(super) fn filter(&self) -> &str {
        &self.filter.text
    }

    pub(super) fn filter_editing(&self) -> bool {
        self.filter.editing
    }

    pub(super) fn check_percent(&self) -> u8 {
        self.check_percent
    }

    pub(super) fn check_stages(&self) -> &[(u8, String)] {
        &self.check_stages
    }

    pub(super) fn wsl_checking(&self) -> bool {
        self.wsl_progress.is_some()
    }

    pub(super) fn wsl_progress(&self) -> Option<(u8, &str)> {
        self.wsl_progress
            .as_ref()
            .map(|(p, label)| (*p, label.as_str()))
    }

    pub(super) fn progress(&self) -> Option<&(usize, usize, String)> {
        self.progress.as_ref()
    }

    pub(super) fn install_stage(&self) -> Option<&str> {
        self.install_stage.as_deref()
    }

    pub(super) fn stage_elapsed_secs(&self) -> Option<u64> {
        self.stage_started.map(|t| t.elapsed().as_secs())
    }

    pub(super) fn maintenance_loading(&self) -> bool {
        self.maintenance_loading
    }

    pub(super) fn quarantine(&self) -> &[Manifest] {
        &self.quarantine
    }

    pub(super) fn doctor_checks(&self) -> &[Check] {
        &self.doctor_checks
    }

    pub(super) fn detail(&self) -> Option<&DetailOverlay> {
        self.detail.as_ref()
    }

    pub(super) fn confirm_state(&self) -> Option<&ConfirmState> {
        self.confirm.as_ref()
    }

    pub(super) fn learn_state(&self) -> Option<&LearnState> {
        self.learn.as_ref()
    }

    pub(super) fn uninstall_modal(&self) -> Option<&UninstallModal> {
        self.uninstall_modal.as_ref()
    }

    pub(super) fn quarantine_modal(&self) -> Option<&QuarantineModal> {
        self.quarantine_modal.as_ref()
    }

    pub(super) fn doctor_modal(&self) -> Option<&DoctorModal> {
        self.doctor_modal.as_ref()
    }

    pub(super) fn settings_modal(&self) -> Option<&SettingsModal> {
        self.settings_modal.as_ref()
    }

    pub(super) fn has_modal_open(&self) -> bool {
        self.confirm.is_some()
            || self.uninstall_modal.is_some()
            || self.learn.is_some()
            || self.settings_modal.is_some()
            || self.doctor_modal.is_some()
            || self.quarantine_modal.is_some()
            || self.detail.is_some()
    }

    pub(super) fn cursor(&self) -> usize {
        self.cursors[self.section_index()]
    }

    fn section_index(&self) -> usize {
        self.section.number().saturating_sub(1)
    }

    pub(super) fn updates_visible(&self) -> Vec<UpdateRow> {
        rows::update_rows(
            &self.results,
            &self.filter.text,
            self.provider_filter.as_deref(),
            self.group_mode,
            &self.collapsed_groups,
        )
    }

    pub(super) fn apps_visible(&self) -> Vec<AppRow> {
        rows::app_rows(
            &self.results,
            &self.filter.text,
            self.apps_sub_tab,
            self.provider_filter.as_deref(),
            self.prefs.locale,
        )
    }

    pub(super) fn leftovers_visible(&self) -> Vec<&chipacabra_core::leftovers::Leftover> {
        rows::leftover_rows(&self.results, &self.filter.text, self.prefs.locale)
    }

    pub(super) fn actions_visible(&self) -> Vec<&MaintenanceAction> {
        rows::action_rows(
            &self.maintenance_actions,
            &self.filter.text,
            self.prefs.locale,
        )
    }

    pub(super) fn history_visible(&self) -> Vec<&HistoryEntry> {
        rows::history_rows(&self.history, &self.filter.text, self.prefs.locale)
    }

    pub(super) fn history_len(&self) -> usize {
        self.history.len()
    }

    pub(super) fn maintenance_total(&self) -> usize {
        self.maintenance_actions.len()
    }

    pub(super) fn leftover_total_bytes(&self) -> u64 {
        self.results
            .leftovers
            .iter()
            .map(|item| item.size_bytes)
            .sum()
    }

    pub(super) fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    pub(super) fn ticks(&self) -> usize {
        self.tick
    }

    pub(super) fn should_quit(&self) -> bool {
        self.quit
    }

    pub(super) fn busy(&self) -> bool {
        self.phase != Phase::Ready
    }

    pub(super) fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into();
    }

    /// Appends one operation line, keeping a bounded tail.
    pub(super) fn push_log(&mut self, line: String) {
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
pub(super) fn row_update<'a>(results: &'a CheckResults, row: &UpdateRow) -> Option<&'a AppUpdate> {
    match row {
        UpdateRow::Active(index) | UpdateRow::WslUpdate(index) => results.updates.get(*index),
        UpdateRow::Skipped(index) => results.skipped.get(*index),
        UpdateRow::ProviderHeader { .. }
        | UpdateRow::WslDistroHeader { .. }
        | UpdateRow::SkippedHeader { .. } => None,
    }
}
