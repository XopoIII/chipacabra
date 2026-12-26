//! Batch uninstall planning, execution and elevated-helper orchestration.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use std::path::Path;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

use super::UninstallSummary;
use super::helper::{
    BatchPlanItem, BatchUninstallSelection, UninstallBatchSummary, UninstallEventTail,
    UninstallHelperEvent, UninstallJob, UninstallJobTarget, UninstallProgress,
    UninstallResultEvent,
};
use crate::helper::unique_temp_dir;
use crate::install::ELEVATION_CANCELLED;
use crate::{AppState, tray};

/// Timeout for the whole elevated uninstall helper run.
const HELPER_TIMEOUT: Duration = Duration::from_mins(240);
/// Polling interval while tailing helper events.
const TAIL_INTERVAL: Duration = Duration::from_millis(100);

/// Resolved uninstall target.
#[derive(Debug, Clone)]
struct UninstallTarget {
    key: String,
    update: AppUpdate,
    selected: Option<Vec<String>>,
}

/// Builds preview plans for several applications.
#[tauri::command]
pub(crate) async fn plan_uninstall_batch(
    keys: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<BatchPlanItem>, String> {
    let mut resolved = Vec::with_capacity(keys.len());
    for key in keys {
        let update = super::cached_update(&state, &key)?;
        resolved.push((key, update));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut plans = Vec::with_capacity(resolved.len());
        for (key, update) in resolved {
            let plan = super::plan_for_update(&update)?;
            plans.push(BatchPlanItem { key, plan });
        }
        Ok::<_, String>(plans)
    })
    .await
    .map_err(|error| format!("uninstall plan task failed: {error}"))?
}
/// Uninstalls several applications in order, continuing after failures.
#[tauri::command]
pub(crate) async fn uninstall_apps(
    keys: Vec<String>,
    selections: Vec<BatchUninstallSelection>,
    elevate_mode: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UninstallBatchSummary, String> {
    if keys.is_empty() {
        return Err("no applications selected".to_owned());
    }
    let mut targets = Vec::with_capacity(keys.len());
    for key in keys {
        let update = super::cached_update(&state, &key)?;
        let selected = selections
            .iter()
            .find(|selection| selection.key == key)
            .and_then(|selection| selection.selected.clone());
        targets.push(UninstallTarget {
            key,
            update,
            selected,
        });
    }
    let elevated = should_elevate_batch(&targets, elevate_mode.as_deref());
    let mut claims = crate::operations::ClaimSet::default();
    for target in &targets {
        crate::operations::merge(
            &mut claims,
            crate::operations::uninstall_claims(&target.update, &target.key),
        );
    }
    let label = format!("removing {} application(s)", targets.len());
    let handle = state
        .operations
        .begin("uninstall", &label, claims, Some(&app))?;
    let task_app = app.clone();
    let (summary, removed_keys) = tauri::async_runtime::spawn_blocking(move || {
        if elevated {
            run_elevated_batch(targets, &task_app)
        } else {
            Ok(run_local_batch(targets, &task_app))
        }
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    let mut remaining = None;
    for key in removed_keys {
        remaining = Some(state.remove_uninstalled(&key)?);
    }
    let count = remaining.unwrap_or_else(|| state.updates.lock().map_or(0, |cached| cached.len()));
    tray::set_count(&app, count);
    drop(handle);
    Ok(summary)
}

/// Whether a batch should run through the elevated helper on Windows.
fn should_elevate_batch(targets: &[UninstallTarget], mode: Option<&str>) -> bool {
    #[cfg(windows)]
    {
        mode != Some("never") && targets.iter().any(|target| target.update.scope.is_host())
    }
    #[cfg(not(windows))]
    {
        let _ = (targets, mode);
        false
    }
}
/// Runs a batch in-process.
fn run_local_batch(
    targets: Vec<UninstallTarget>,
    app: &AppHandle,
) -> (UninstallBatchSummary, Vec<String>) {
    let total = targets.len();
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!("start uninstalling {total} application(s)"));
    }
    let journal = ActiveBatch::new_scoped(
        "uninstall",
        log.as_ref().map(|log| log.path().display().to_string()),
        total,
    );
    let _ = journal.save();
    let mut recorder = BatchRecorder::new(app, log, journal);
    for (index, target) in targets.iter().enumerate() {
        recorder.handle(UninstallHelperEvent::Progress {
            done: index,
            total,
            key: target.key.clone(),
            name: target.update.app.name.clone(),
            package: target.update.package.clone(),
        });
        let started = Instant::now();
        let outcome = super::run_uninstall(&target.update, target.selected.clone());
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let event = match outcome {
            Ok(summary) => UninstallHelperEvent::Result {
                key: target.key.clone(),
                name: target.update.app.name.clone(),
                ok: true,
                error: None,
                summary: Some(Box::new(summary)),
                elapsed_ms,
            },
            Err(error) => UninstallHelperEvent::Result {
                key: target.key.clone(),
                name: target.update.app.name.clone(),
                ok: false,
                error: Some(error),
                summary: None,
                elapsed_ms,
            },
        };
        recorder.handle(event);
    }
    recorder.finish()
}

/// Runs a batch through the elevated uninstall helper with one UAC prompt.
fn run_elevated_batch(
    targets: Vec<UninstallTarget>,
    app: &AppHandle,
) -> Result<(UninstallBatchSummary, Vec<String>), String> {
    let total = targets.len();
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!(
            "start uninstalling {total} application(s) (elevated helper)"
        ));
    }
    let journal = ActiveBatch::new_scoped(
        "uninstall",
        log.as_ref().map(|log| log.path().display().to_string()),
        total,
    );
    let _ = journal.save();
    let dir = unique_temp_dir("chipacabra-elevated-uninstall")?;
    let result = drive_helper(&targets, app, log, journal, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}
/// Launches the helper and consumes its events until exit.
fn drive_helper(
    targets: &[UninstallTarget],
    app: &AppHandle,
    log: Option<OperationLog>,
    journal: ActiveBatch,
    dir: &Path,
) -> Result<(UninstallBatchSummary, Vec<String>), String> {
    let events_path = dir.join("events.jsonl");
    let job = UninstallJob {
        targets: targets
            .iter()
            .map(|target| UninstallJobTarget {
                key: target.key.clone(),
                update: target.update.clone(),
                selected: target.selected.clone(),
            })
            .collect(),
        events_path: events_path.to_string_lossy().into_owned(),
    };
    let job_path = dir.join("job.json");
    let job_json = serde_json::to_vec(&job).map_err(|error| error.to_string())?;
    std::fs::write(&job_path, job_json)
        .map_err(|error| format!("cannot write helper job: {error}"))?;
    let exe =
        std::env::current_exe().map_err(|error| format!("cannot locate executable: {error}"))?;
    let args = vec![
        "--elevated-uninstall".to_owned(),
        job_path.to_string_lossy().into_owned(),
    ];
    let waiter = std::thread::spawn(move || {
        chipacabra_core::elevate::run_program_elevated(&exe, &args, HELPER_TIMEOUT)
    });
    let mut tail = UninstallEventTail::new(events_path);
    let mut recorder = BatchRecorder::new(app, log, journal);
    while !waiter.is_finished() {
        for event in tail.read() {
            recorder.handle(event);
        }
        std::thread::sleep(TAIL_INTERVAL);
    }
    let launch = waiter.join();
    for event in tail.read() {
        recorder.handle(event);
    }
    match launch {
        Err(_) => return recorder.abort("elevated helper panicked"),
        Ok(Err(chipacabra_core::elevate::ElevateError::Cancelled)) => {
            return recorder.abort(&format!(
                "{ELEVATION_CANCELLED}: administrator authorisation was cancelled"
            ));
        }
        Ok(Err(chipacabra_core::elevate::ElevateError::Timeout)) => {
            return recorder.abort("elevated helper timed out");
        }
        Ok(Err(chipacabra_core::elevate::ElevateError::Failed(message))) => {
            return recorder.abort(&message);
        }
        Ok(Ok(output)) if !output.status.success() => {
            let message = format!("elevated helper exited with {}", output.status);
            return recorder.abort(&message);
        }
        Ok(Ok(_)) => {}
    }
    if recorder.succeeded + recorder.failed != targets.len() {
        return recorder.abort("elevated helper did not report every application");
    }
    Ok(recorder.finish())
}

/// Per-run state that logs, records history and emits events.
struct BatchRecorder<'a> {
    app: &'a AppHandle,
    log: Option<OperationLog>,
    journal: ActiveBatch,
    succeeded: usize,
    failed: usize,
    removed_keys: Vec<String>,
}
impl<'a> BatchRecorder<'a> {
    /// Creates a recorder for a batch journal.
    fn new(app: &'a AppHandle, log: Option<OperationLog>, journal: ActiveBatch) -> Self {
        Self {
            app,
            log,
            journal,
            succeeded: 0,
            failed: 0,
            removed_keys: Vec::new(),
        }
    }

    /// Applies one helper-style event.
    fn handle(&mut self, event: UninstallHelperEvent) {
        match event {
            UninstallHelperEvent::Progress {
                done,
                total,
                key,
                name,
                package,
            } => self.handle_progress(done, total, key, name, package),
            UninstallHelperEvent::Result {
                key,
                name,
                ok,
                error,
                summary,
                elapsed_ms,
            } => {
                self.journal.current = None;
                self.journal.completed = self.journal.completed.saturating_add(1);
                let _ = self.journal.save();
                let seconds = elapsed_ms / 1000;
                let label = format!("{name} ({key})");
                let result = if ok {
                    let mut summary = summary.map_or_else(
                        || UninstallSummary {
                            key: key.clone(),
                            name: name.clone(),
                            ..UninstallSummary::default()
                        },
                        |boxed| *boxed,
                    );
                    summary.log_path = self
                        .log
                        .as_ref()
                        .map(|log| log.path().display().to_string());
                    self.log_success(&summary, &label, seconds);
                    let detail = format!(
                        "removed {} path(s), {} registry key(s)",
                        summary.removed_paths.len(),
                        summary.removed_registry_keys.len()
                    );
                    let entry = chipacabra_core::state::HistoryEntry::new(
                        "uninstall",
                        &summary.name,
                        None,
                        true,
                        detail.clone(),
                    )
                    .with_detail_message(
                        TextMessage::new("history.detail.removedPaths", detail)
                            .with_param("paths", summary.removed_paths.len().to_string())
                            .with_param("keys", summary.removed_registry_keys.len().to_string()),
                    );
                    let _ = chipacabra_core::state::append_history(&entry);
                    self.succeeded += 1;
                    self.removed_keys.push(key.clone());
                    UninstallResultEvent {
                        key,
                        name,
                        ok: true,
                        error: None,
                        summary: Some(summary),
                    }
                } else {
                    let message = error.unwrap_or_else(|| "uninstall failed".to_owned());
                    if let Some(log) = self.log.as_mut() {
                        log.record(&format!("failed {label}: {message} ({seconds}s)"));
                    }
                    let entry = chipacabra_core::state::HistoryEntry::new(
                        "uninstall",
                        &name,
                        None,
                        false,
                        message.clone(),
                    )
                    .with_detail_message(TextMessage::new("", message.clone()));
                    let _ = chipacabra_core::state::append_history(&entry);
                    self.failed += 1;
                    UninstallResultEvent {
                        key,
                        name,
                        ok: false,
                        error: Some(message),
                        summary: None,
                    }
                };
                let _ = self.app.emit("uninstall-result", result);
            }
        }
    }
    /// Applies item boundary progress and emits the matching UI event.
    fn handle_progress(
        &mut self,
        done: usize,
        total: usize,
        key: String,
        name: String,
        package: String,
    ) {
        self.journal.current = Some(format!("{name} ({package})"));
        let _ = self.journal.save();
        if let Some(log) = self.log.as_mut() {
            log.record(&format!(
                "{}/{total} uninstalling {name} ({package})",
                done + 1
            ));
        }
        let _ = self.app.emit(
            "uninstall-progress",
            UninstallProgress {
                done,
                total,
                key,
                name,
                package,
            },
        );
    }

    /// Writes the detailed success log lines.
    fn log_success(&mut self, summary: &UninstallSummary, label: &str, seconds: u64) {
        let Some(log) = self.log.as_mut() else {
            return;
        };
        if let Some(command) = &summary.command {
            log.record(&format!("command: {command}"));
        }
        for path in &summary.removed_paths {
            log.record(&format!("removed: {path}"));
        }
        for key in &summary.removed_registry_keys {
            log.record(&format!("removed registry: {key}"));
        }
        for warning in &summary.warnings {
            log.record(&format!("warning: {warning}"));
        }
        log.record(&format!("ok {label} ({seconds}s)"));
    }
    /// Finishes successfully and clears the journal.
    fn finish(mut self) -> (UninstallBatchSummary, Vec<String>) {
        if let Some(log) = self.log.as_mut() {
            log.record(&format!(
                "finished: {} succeeded, {} failed",
                self.succeeded, self.failed
            ));
        }
        let log_path = self
            .log
            .as_ref()
            .map(|log| log.path().display().to_string());
        self.journal.remove_file();
        (
            UninstallBatchSummary {
                succeeded: self.succeeded,
                failed: self.failed,
                log_path,
            },
            self.removed_keys,
        )
    }

    /// Records a terminal failure and clears the journal.
    fn abort<T>(&mut self, message: &str) -> Result<T, String> {
        if let Some(log) = self.log.as_mut() {
            log.record(&format!("failed: {message}"));
            log.record(&format!(
                "finished: {} succeeded, {} failed",
                self.succeeded, self.failed
            ));
        }
        self.journal.remove_file();
        Err(message.to_owned())
    }
}
