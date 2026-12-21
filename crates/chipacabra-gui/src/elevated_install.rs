//! Parent-side orchestration of the elevated install helper.
//!
//! One UAC prompt starts `--elevated-install`; the helper owns the operation
//! log, history entries and journal while it runs, so a closed GUI does not
//! lose results. The parent tails the helper's event file to update the UI.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use tauri::{AppHandle, Emitter};

use crate::helper::{HelperEvent, InstallJob, unique_temp_dir};
use crate::install::{
    InstallProgress, InstallResult, InstallStageEvent, InstallSummary, emit_install_result,
    result_for,
};

/// Timeout for the whole elevated helper run.
const HELPER_TIMEOUT: Duration = Duration::from_mins(240);

/// Polling interval while tailing helper events.
const TAIL_INTERVAL: Duration = Duration::from_millis(100);

/// Failure of the elevated install path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ElevatedInstallError {
    /// The user declined the UAC prompt.
    Cancelled,
    /// The helper could not be started or finished abnormally.
    Failed(String),
}

/// Installs host updates through one elevated helper process.
pub(crate) fn install_elevated(
    profile_path: &Path,
    updates: &[AppUpdate],
    app: &AppHandle,
) -> Result<InstallSummary, ElevatedInstallError> {
    let dir =
        unique_temp_dir("chipacabra-elevated-install").map_err(ElevatedInstallError::Failed)?;
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!(
            "start installing {} update(s) (elevated helper)",
            updates.len()
        ));
    }
    let log_path = log
        .as_ref()
        .map(|log| log.path().display().to_string())
        .unwrap_or_default();
    let started_at = chipacabra_core::state::now_unix();
    let events_path = dir.join("events.jsonl");
    let heartbeat_path = dir.join("heartbeat.txt");
    let job_path = dir.join("job.json");
    let cancel_path = dir.join("cancel.flag");
    let mut journal = ActiveBatch::new(
        "install",
        (!log_path.is_empty()).then(|| log_path.clone()),
        updates.len(),
    );
    journal.started_at = started_at;
    journal.events_path = Some(events_path.to_string_lossy().into_owned());
    journal.heartbeat_path = Some(heartbeat_path.to_string_lossy().into_owned());
    journal.job_path = Some(job_path.to_string_lossy().into_owned());
    journal.cancel_path = Some(cancel_path.to_string_lossy().into_owned());
    let _ = journal.save();
    let outcome = run_helper(
        profile_path,
        updates,
        app,
        &log_path,
        started_at,
        &events_path,
        &heartbeat_path,
        &job_path,
        &cancel_path,
    );
    let _ = std::fs::remove_dir_all(&dir);
    outcome
}

/// Writes the job, launches the helper and tails its events until it exits.
#[expect(
    clippy::too_many_arguments,
    reason = "helper paths are written once from the parent batch setup"
)]
fn run_helper(
    profile_path: &Path,
    updates: &[AppUpdate],
    app: &AppHandle,
    log_path: &str,
    started_at: u64,
    events_path: &Path,
    heartbeat_path: &Path,
    job_path: &Path,
    cancel_path: &Path,
) -> Result<InstallSummary, ElevatedInstallError> {
    let job = InstallJob {
        profile_path: profile_path.to_string_lossy().into_owned(),
        updates: updates.to_vec(),
        events_path: events_path.to_string_lossy().into_owned(),
        log_path: log_path.to_owned(),
        started_at,
        heartbeat_path: heartbeat_path.to_string_lossy().into_owned(),
        cancel_path: Some(cancel_path.to_string_lossy().into_owned()),
    };
    let job_json = serde_json::to_vec(&job)
        .map_err(|error| ElevatedInstallError::Failed(error.to_string()))?;
    std::fs::write(job_path, job_json).map_err(|error| {
        ElevatedInstallError::Failed(format!("cannot write helper job: {error}"))
    })?;
    let exe = std::env::current_exe().map_err(|error| {
        ElevatedInstallError::Failed(format!("cannot locate executable: {error}"))
    })?;
    let args = vec![
        "--elevated-install".to_owned(),
        job_path.to_string_lossy().into_owned(),
    ];
    let waiter = std::thread::spawn(move || {
        chipacabra_core::elevate::run_program_elevated(&exe, &args, HELPER_TIMEOUT)
    });
    let mut tail = EventTail::new(events_path.to_path_buf());
    let mut state = BatchState {
        app,
        updates,
        succeeded: 0,
        failed: 0,
    };
    while !waiter.is_finished() {
        for event in tail.read() {
            state.handle(event);
        }
        std::thread::sleep(TAIL_INTERVAL);
    }
    let launch = waiter.join();
    for event in tail.read() {
        state.handle(event);
    }
    let cancelled = cancel_path.exists();
    match launch {
        Err(_) => fail_helper(log_path, started_at, "elevated helper panicked", &state),
        Ok(Err(chipacabra_core::elevate::ElevateError::Cancelled)) => {
            append_failure_log(
                log_path,
                started_at,
                "failed: administrator authorisation was cancelled",
                state.succeeded,
                state.failed,
            );
            ActiveBatch::clear();
            Err(ElevatedInstallError::Cancelled)
        }
        Ok(Err(chipacabra_core::elevate::ElevateError::Timeout)) => {
            fail_helper(log_path, started_at, "elevated helper timed out", &state)
        }
        Ok(Err(chipacabra_core::elevate::ElevateError::Failed(message))) => {
            fail_helper(log_path, started_at, &message, &state)
        }
        Ok(Ok(output)) if !output.status.success() => {
            let message = format!("elevated helper exited with {}", output.status);
            fail_helper(log_path, started_at, &message, &state)
        }
        Ok(Ok(_)) => {
            if !cancelled && state.succeeded + state.failed != updates.len() {
                return fail_helper(
                    log_path,
                    started_at,
                    "elevated helper did not report every update",
                    &state,
                );
            }
            ActiveBatch::clear();
            Ok(InstallSummary {
                succeeded: state.succeeded,
                failed: state.failed,
                log_path: (!log_path.is_empty()).then(|| log_path.to_owned()),
                cancelled,
            })
        }
    }
}

/// Records a terminal helper failure in the log, clears the journal and errors.
fn fail_helper<T>(
    log_path: &str,
    started_at: u64,
    message: &str,
    state: &BatchState<'_>,
) -> Result<T, ElevatedInstallError> {
    append_failure_log(log_path, started_at, message, state.succeeded, state.failed);
    ActiveBatch::clear();
    Err(ElevatedInstallError::Failed(message.to_owned()))
}

/// Appends a failed/finished pair to the shared operation log.
fn append_failure_log(
    log_path: &str,
    started_at: u64,
    message: &str,
    succeeded: usize,
    failed: usize,
) {
    if log_path.is_empty() {
        return;
    }
    let Ok(mut log) = OperationLog::open_existing(Path::new(log_path), started_at) else {
        return;
    };
    if message.starts_with("failed:") {
        log.record(message);
    } else {
        log.record(&format!("failed: {message}"));
    }
    log.record(&format!("finished: {succeeded} succeeded, {failed} failed"));
}

/// State while consuming helper events for UI updates.
struct BatchState<'a> {
    app: &'a AppHandle,
    updates: &'a [AppUpdate],
    succeeded: usize,
    failed: usize,
}

impl BatchState<'_> {
    /// Handles one helper event.
    fn handle(&mut self, event: HelperEvent) {
        match event {
            HelperEvent::Progress {
                done,
                total,
                name,
                package,
                key,
                stage: None,
                ..
            } => {
                let progress = InstallProgress {
                    done,
                    total,
                    name,
                    package,
                    key,
                };
                let _ = self.app.emit("install-progress", progress);
            }
            HelperEvent::Progress {
                done,
                total,
                name,
                package,
                key,
                stage: Some(stage),
                downloaded,
                total_bytes,
                bytes_per_second,
                detail,
            } => {
                let event = InstallStageEvent {
                    done,
                    total,
                    name,
                    package,
                    key,
                    stage,
                    downloaded,
                    total_bytes,
                    bytes_per_second,
                    detail,
                };
                let _ = self.app.emit("install-stage", event);
            }
            HelperEvent::Result {
                package,
                name,
                key,
                ok,
                error,
                elapsed_ms,
            } => {
                let update = self
                    .updates
                    .iter()
                    .find(|update| crate::update_key(update) == key)
                    .cloned();
                let result = if let Some(update) = update.as_ref() {
                    let detect = !ok
                        && error
                            .as_deref()
                            .is_some_and(|message| message.contains("provider command failed"));
                    result_for(
                        update,
                        if ok {
                            Ok(())
                        } else {
                            Err(error.clone().unwrap_or_default())
                        },
                        detect,
                        elapsed_ms,
                    )
                } else {
                    InstallResult {
                        package,
                        name,
                        key,
                        ok,
                        error,
                        blockers: Vec::new(),
                        elapsed_ms,
                    }
                };
                if ok {
                    self.succeeded += 1;
                } else {
                    self.failed += 1;
                }
                emit_install_result(self.app, result);
            }
        }
    }
}

/// Incremental JSON-lines reader for the helper event file.
pub(crate) struct EventTail {
    path: PathBuf,
    offset: u64,
    pending: String,
}

impl EventTail {
    /// Creates a tail reader for `path`.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            pending: String::new(),
        }
    }

    /// Creates a tail reader positioned at `offset`.
    pub(crate) fn at_offset(path: PathBuf, offset: u64) -> Self {
        Self {
            path,
            offset,
            pending: String::new(),
        }
    }

    /// Reads newly appended complete events.
    pub(crate) fn read(&mut self) -> Vec<HelperEvent> {
        let Ok(bytes) = std::fs::read(&self.path) else {
            return Vec::new();
        };
        let length = bytes.len() as u64;
        if length <= self.offset {
            return Vec::new();
        }
        let start = usize::try_from(self.offset).unwrap_or(bytes.len());
        self.offset = length;
        let chunk = String::from_utf8_lossy(&bytes[start..]);
        self.pending.push_str(&chunk);
        let mut events = Vec::new();
        while let Some(position) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=position).collect();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Ok(event) = serde_json::from_str::<HelperEvent>(line) {
                events.push(event);
            }
        }
        events
    }
}
