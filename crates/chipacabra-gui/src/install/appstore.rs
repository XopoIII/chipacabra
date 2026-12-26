//! Batched App Store installations under one administrator prompt.

use std::time::Instant;

use chipacabra_core::config::Profile;
use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use chipacabra_core::progress::{ProgressEvent, ProgressSink};
use chipacabra_core::providers::appstore::{AppStore, AppStoreEvent};
use tauri::{AppHandle, Emitter};

use super::{
    InstallProgress, InstallStageEvent, InstallSummary, record_install_result, result_for,
};
use crate::update_key;

/// A single update or all selected App Store updates in one batch.
enum Job {
    Single(Box<AppUpdate>),
    AppStore(Vec<AppUpdate>),
}

/// Installs selected updates, grouping App Store items into one batch.
pub(super) fn install_selected(
    profile: &Profile,
    updates: &[AppUpdate],
    app: &AppHandle,
) -> InstallSummary {
    let mut state = InstallState::new(updates.len());
    for job in build_jobs(updates) {
        match job {
            Job::Single(update) => install_single(profile, &update, app, &mut state),
            Job::AppStore(batch) => install_batch(&batch, app, &mut state),
        }
    }
    state.into_summary()
}

/// Preserves provider order while grouping all App Store updates together.
fn build_jobs(updates: &[AppUpdate]) -> Vec<Job> {
    let mut jobs = Vec::new();
    let mut appstore = Vec::new();
    let mut appstore_index = None;
    for update in updates {
        if update.provider == "appstore" {
            if appstore_index.is_none() {
                appstore_index = Some(jobs.len());
            }
            appstore.push(update.clone());
        } else {
            jobs.push(Job::Single(Box::new(update.clone())));
        }
    }
    if !appstore.is_empty() {
        let index = appstore_index.unwrap_or(jobs.len());
        jobs.insert(index, Job::AppStore(appstore));
    }
    jobs
}

/// Installs a non-App Store update through its provider.
fn install_single(
    profile: &Profile,
    update: &AppUpdate,
    app: &AppHandle,
    state: &mut InstallState,
) {
    state.announce(app, update);
    let done = state.position.saturating_sub(1);
    let total = state.total;
    let key = update_key(update);
    let name = update.app.name.clone();
    let package = update.package.clone();
    let (result, detect_blockers) = {
        let mut progress = |event: ProgressEvent| {
            let _ = app.emit(
                "install-stage",
                InstallStageEvent {
                    done,
                    total,
                    name: name.clone(),
                    package: package.clone(),
                    key: key.clone(),
                    stage: event.stage.as_str().to_owned(),
                    downloaded: event.downloaded,
                    total_bytes: event.total,
                    bytes_per_second: event.bytes_per_second,
                    detail: event.detail,
                },
            );
        };
        match install_host_update(profile, update, &mut progress) {
            Ok(()) => (Ok(()), false),
            Err(error) => {
                let (message, detect_blockers) = split_error(error);
                (Err(message), detect_blockers)
            }
        }
    };
    state.finish(app, update, result, detect_blockers);
}

/// Runs one host update while forwarding provider progress events.
fn install_host_update(
    profile: &Profile,
    update: &AppUpdate,
    progress: ProgressSink<'_>,
) -> Result<(), chipacabra_core::providers::ProviderError> {
    ops::install_with_progress(profile, update, progress)
}

/// Converts a provider error into its text and whether blockers apply.
fn split_error(error: chipacabra_core::providers::ProviderError) -> (String, bool) {
    (error.to_string(), super::error_allows_blockers(&error))
}

/// Installs all App Store updates with one prompt, forwarding each event.
fn install_batch(batch: &[AppUpdate], app: &AppHandle, state: &mut InstallState) {
    let store = AppStore::new(chipacabra_core::cache::cache_dir());
    let mut started = vec![false; batch.len()];
    let mut pending = vec![true; batch.len()];
    let outcome = store.install_many(batch, |event| {
        handle_event(event, batch, app, state, &mut started, &mut pending);
    });
    let fallback = outcome.err().map(split_error);
    for (index, update) in batch.iter().enumerate() {
        if !started[index] {
            state.announce(app, update);
        }
        if pending[index] {
            let (message, detect_blockers) = fallback
                .clone()
                .unwrap_or_else(|| ("App Store batch did not report a result".to_owned(), false));
            state.finish(app, update, Err(message), detect_blockers);
        }
    }
}

/// Applies one batch event to the progress state.
fn handle_event(
    event: AppStoreEvent,
    batch: &[AppUpdate],
    app: &AppHandle,
    state: &mut InstallState,
    started: &mut [bool],
    pending: &mut [bool],
) {
    match event {
        AppStoreEvent::Started(index) => mark_started(index, batch, app, state, started),
        AppStoreEvent::Finished(index, result) => {
            let Some(update) = batch.get(index) else {
                return;
            };
            if !pending.get(index).copied().unwrap_or(false) {
                return;
            }
            mark_started(index, batch, app, state, started);
            pending[index] = false;
            let (result, detect_blockers) = match result {
                Ok(()) => (Ok(()), false),
                Err(error) => {
                    let (message, detect_blockers) = split_error(error);
                    (Err(message), detect_blockers)
                }
            };
            state.finish(app, update, result, detect_blockers);
        }
    }
}

/// Emits progress once for a batch item that started.
fn mark_started(
    index: usize,
    batch: &[AppUpdate],
    app: &AppHandle,
    state: &mut InstallState,
    started: &mut [bool],
) {
    let Some(update) = batch.get(index) else {
        return;
    };
    if started.get(index).copied().unwrap_or(false) {
        return;
    }
    started[index] = true;
    state.announce(app, update);
}
/// Shared progress, log, journal and result state for macOS App Store batches.
#[cfg(target_os = "macos")]
pub(crate) struct InstallState {
    total: usize,
    position: usize,
    succeeded: usize,
    failed: usize,
    log: Option<OperationLog>,
    journal: ActiveBatch,
    item_started: Instant,
}

#[cfg(target_os = "macos")]
impl InstallState {
    /// Creates the state for a run of `total` updates.
    pub(crate) fn new(total: usize) -> Self {
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("start installing {total} update(s)"));
        }
        let journal = ActiveBatch::new_scoped(
            "install",
            log.as_ref().map(|log| log.path().display().to_string()),
            total,
        );
        let _ = journal.save();
        Self {
            total,
            position: 0,
            succeeded: 0,
            failed: 0,
            log,
            journal,
            item_started: Instant::now(),
        }
    }

    fn log_line(&mut self, message: &str) {
        if let Some(log) = self.log.as_mut() {
            log.record(message);
        }
    }

    /// Announces an item and emits its progress event.
    pub(crate) fn announce(&mut self, app: &AppHandle, update: &AppUpdate) {
        let label = format!("{} ({})", update.app.name, update.package);
        let _ = app.emit(
            "install-progress",
            InstallProgress {
                done: self.position,
                total: self.total,
                name: update.app.name.clone(),
                package: update.package.clone(),
                key: update_key(update),
            },
        );
        self.log_line(&format!(
            "{}/{} installing {label}",
            self.position + 1,
            self.total
        ));
        self.position += 1;
        self.item_started = Instant::now();
        self.journal.current = Some(label);
        let _ = self.journal.save();
    }

    /// Finishes one item with its outcome.
    pub(crate) fn finish(
        &mut self,
        app: &AppHandle,
        update: &AppUpdate,
        result: Result<(), String>,
        detect_blockers: bool,
    ) {
        let label = format!("{} ({})", update.app.name, update.package);
        let elapsed_ms = u64::try_from(self.item_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let seconds = elapsed_ms / 1000;
        match &result {
            Ok(()) => self.log_line(&format!("ok {label} ({seconds}s)")),
            Err(message) => self.log_line(&format!("failed {label}: {message} ({seconds}s)")),
        }
        let outcome = result_for(update, result, detect_blockers, elapsed_ms);
        if outcome.ok {
            self.succeeded += 1;
        } else {
            self.failed += 1;
        }
        self.journal.current = None;
        self.journal.completed = self.journal.completed.saturating_add(1);
        let _ = self.journal.save();
        record_install_result(app, Some(update), outcome);
    }

    /// Finishes the run, clears the journal and returns its summary.
    pub(crate) fn into_summary(mut self) -> InstallSummary {
        self.log_line(&format!(
            "finished: {} succeeded, {} failed",
            self.succeeded, self.failed
        ));
        let log_path = self
            .log
            .as_ref()
            .map(|log| log.path().display().to_string());
        self.journal.remove_file();
        InstallSummary {
            succeeded: self.succeeded,
            failed: self.failed,
            log_path,
            cancelled: false,
        }
    }
}
