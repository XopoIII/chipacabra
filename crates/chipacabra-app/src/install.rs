//! Batched update installation shared by CLI, TUI and GUI.

use std::time::Instant;

use chipacabra_core::blockers::Blocker;
use chipacabra_core::config::Profile;
use chipacabra_core::i18n::TextMessage;
use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::ops;
use chipacabra_core::progress::{ProgressEvent, ProgressSink};
use chipacabra_core::providers::ProviderError;
use chipacabra_core::state::HistoryEntry;

use crate::context::{EventSink, OperationContext};
use crate::events::AppEvent;
use crate::keys::update_key;
use crate::types::{InstallProgress, InstallResult, InstallStageEvent, InstallSummary};

/// Installs selected updates sequentially with progress, cancellation, logging
/// and history recording.
pub fn install_batch(
    profile: &Profile,
    updates: &[AppUpdate],
    context: &OperationContext,
    events: EventSink<'_>,
) -> InstallSummary {
    install_batch_with_blockers(profile, updates, context, events, |_| false)
}

/// Installs updates and consults `confirm_blockers` when a command fails with
/// blocking processes; returning `true` closes them and retries once.
pub fn install_batch_with_blockers<F>(
    profile: &Profile,
    updates: &[AppUpdate],
    context: &OperationContext,
    events: EventSink<'_>,
    mut confirm_blockers: F,
) -> InstallSummary
where
    F: FnMut(&[Blocker]) -> bool,
{
    context.scope(|| install_batch_scoped(profile, updates, context, events, &mut confirm_blockers))
}

/// Writes one line when an operation log is available.
fn log_line(log: &mut Option<OperationLog>, line: &str) {
    if let Some(log) = log.as_mut() {
        log.record(line);
    }
}

/// Tracks stage transitions so only changes and retry details hit the log.
struct StageLog<'a> {
    log: &'a mut Option<OperationLog>,
    label: &'a str,
    last_stage: Option<&'static str>,
    last_detail: Option<String>,
}

impl StageLog<'_> {
    /// Records a progress event and logs stage/detail changes.
    fn record(&mut self, event: &ProgressEvent) {
        let stage_name = event.stage.as_str();
        if self.last_stage != Some(stage_name) {
            self.last_stage = Some(stage_name);
            log_line(self.log, &format!("{}: {stage_name}", self.label));
        }
        let detail_changed = event
            .detail
            .as_deref()
            .is_some_and(|detail| self.last_detail.as_deref() != Some(detail));
        if detail_changed {
            self.last_detail.clone_from(&event.detail);
            if let Some(detail) = event.detail.as_deref() {
                log_line(self.log, &format!("{}: {detail}", self.label));
            }
        }
    }
}

/// Immutable description of one update inside a batch.
struct ItemSpec<'a> {
    profile: &'a Profile,
    update: &'a AppUpdate,
    index: usize,
    total: usize,
    key: &'a str,
    label: &'a str,
}

/// Runs one installation attempt with progress events and logging.
fn run_attempt(
    spec: &ItemSpec<'_>,
    log: &mut Option<OperationLog>,
    events: &mut dyn FnMut(AppEvent),
) -> Result<(), ProviderError> {
    let mut stage_log = StageLog {
        log,
        label: spec.label,
        last_stage: None,
        last_detail: None,
    };
    let mut progress = |event: ProgressEvent| {
        stage_log.record(&event);
        events(AppEvent::InstallStage(InstallStageEvent {
            done: spec.index,
            total: spec.total,
            key: spec.key.to_owned(),
            name: spec.update.app.name.clone(),
            package: spec.update.package.clone(),
            stage: event.stage.as_str().to_owned(),
            downloaded: event.downloaded,
            total_bytes: event.total,
            bytes_per_second: event.bytes_per_second,
            detail: event.detail.clone(),
        }));
    };
    ops::install_with_progress(spec.profile, spec.update, &mut progress)
}

/// Decides whether a failed command should be retried after closing blockers.
fn retry_after_blockers<F>(
    update: &AppUpdate,
    attempt: usize,
    outcome: &Result<(), ProviderError>,
    log: &mut Option<OperationLog>,
    confirm_blockers: &mut F,
) -> bool
where
    F: FnMut(&[Blocker]) -> bool,
{
    let blocked = matches!(outcome, Err(error) if error_allows_blockers(error));
    if attempt != 1 || !blocked {
        return false;
    }
    let blockers = chipacabra_core::blockers::detect(update);
    if blockers.is_empty() {
        return false;
    }
    log_line(
        log,
        &format!(
            "blocked by: {}",
            chipacabra_core::blockers::describe(&blockers)
        ),
    );
    if !confirm_blockers(&blockers) {
        return false;
    }
    match chipacabra_core::blockers::close(&blockers) {
        Ok(()) => {
            log_line(log, "closed blocking processes; retrying");
            true
        }
        Err(error) => {
            log_line(log, &format!("cannot close blockers: {error}"));
            false
        }
    }
}

/// Runs one item, retrying once when blockers can be closed.
fn install_item<F>(
    spec: &ItemSpec<'_>,
    log: &mut Option<OperationLog>,
    events: &mut dyn FnMut(AppEvent),
    confirm_blockers: &mut F,
) -> Result<(), ProviderError>
where
    F: FnMut(&[Blocker]) -> bool,
{
    let mut attempt = 0usize;
    loop {
        attempt += 1;
        let outcome = run_attempt(spec, log, events);
        if !retry_after_blockers(spec.update, attempt, &outcome, log, confirm_blockers) {
            return outcome;
        }
    }
}

/// Runs an install batch inside an active cancellation scope.
fn install_batch_scoped<F>(
    profile: &Profile,
    updates: &[AppUpdate],
    context: &OperationContext,
    events: EventSink<'_>,
    confirm_blockers: &mut F,
) -> InstallSummary
where
    F: FnMut(&[Blocker]) -> bool,
{
    let total = updates.len();
    let mut log = OperationLog::create().ok();
    let mut journal = ActiveBatch::new(
        "install",
        log.as_ref().map(|log| log.path().display().to_string()),
        total,
    );
    let _ = journal.save();
    log_line(&mut log, &format!("start installing {total} update(s)"));
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    for (index, update) in updates.iter().enumerate() {
        if context.is_cancelled() {
            cancelled = true;
            break;
        }
        let key = update_key(update);
        let label = format!("{} ({})", update.app.name, update.package);
        events(AppEvent::InstallProgress(InstallProgress {
            done: index,
            total,
            key: key.clone(),
            name: update.app.name.clone(),
            package: update.package.clone(),
        }));
        journal.current = Some(label.clone());
        let _ = journal.save();
        log_line(
            &mut log,
            &format!("{}/{total} installing {label}", index + 1),
        );
        let started = Instant::now();
        let spec = ItemSpec {
            profile,
            update,
            index,
            total,
            key: &key,
            label: &label,
        };
        let outcome = install_item(&spec, &mut log, events, confirm_blockers);
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        journal.current = None;
        journal.completed = journal.completed.saturating_add(1);
        let _ = journal.save();
        if matches!(outcome, Err(ProviderError::Cancelled)) || context.is_cancelled() {
            cancelled = true;
            log_line(
                &mut log,
                &format!("cancelled {label} ({}s)", elapsed_ms / 1000),
            );
            break;
        }
        match outcome {
            Ok(()) => {
                succeeded += 1;
                log_line(&mut log, &format!("ok {label} ({}s)", elapsed_ms / 1000));
                let result = result_for(update, Ok(()), false, elapsed_ms);
                append_install_history(update, &result);
                events(AppEvent::InstallResult(result));
            }
            Err(error) => {
                failed += 1;
                let detect_blockers = error_allows_blockers(&error);
                let message = error.to_string();
                log_line(
                    &mut log,
                    &format!("failed {label}: {message} ({}s)", elapsed_ms / 1000),
                );
                let result = result_for(update, Err(message), detect_blockers, elapsed_ms);
                append_install_history(update, &result);
                events(AppEvent::InstallResult(result));
            }
        }
    }
    finish_batch_log(&mut log, cancelled, succeeded, failed, total);
    ActiveBatch::clear();
    InstallSummary {
        succeeded,
        failed,
        log_path: log.as_ref().map(|log| log.path().display().to_string()),
        cancelled,
    }
}

/// Writes the closing log line for a batch.
fn finish_batch_log(
    log: &mut Option<OperationLog>,
    cancelled: bool,
    succeeded: usize,
    failed: usize,
    total: usize,
) {
    if cancelled {
        log_line(
            log,
            &format!(
                "cancelled after {} of {total} update(s)",
                succeeded + failed
            ),
        );
    } else {
        log_line(
            log,
            &format!("finished: {succeeded} succeeded, {failed} failed"),
        );
    }
}

/// Whether a failed update can plausibly be fixed by closing processes.
pub fn error_allows_blockers(error: &ProviderError) -> bool {
    matches!(error, ProviderError::CommandFailed { .. })
}

/// Builds the result payload for one update.
fn result_for(
    update: &AppUpdate,
    result: Result<(), String>,
    detect_blockers: bool,
    elapsed_ms: u64,
) -> InstallResult {
    let (ok, error, blockers) = match result {
        Ok(()) => (true, None, Vec::new()),
        Err(message) => (
            false,
            Some(message),
            if detect_blockers {
                chipacabra_core::blockers::detect(update)
            } else {
                Vec::new()
            },
        ),
    };
    InstallResult {
        key: update_key(update),
        name: update.app.name.clone(),
        package: update.package.clone(),
        ok,
        error,
        blockers,
        elapsed_ms,
    }
}

/// Appends one install result to `history.json`.
fn append_install_history(update: &AppUpdate, result: &InstallResult) {
    let seconds = result.elapsed_ms / 1000;
    let from = update
        .app
        .version
        .as_ref()
        .map_or_else(|| "unknown".to_owned(), ToString::to_string);
    let to = update.available.clone();
    let (detail, message) = if result.ok {
        let detail = format!("updated {from} -> {to} in {seconds}s");
        let message = TextMessage::new("history.detail.updatedVersion", detail.clone())
            .with_param("from", from)
            .with_param("to", to)
            .with_param("seconds", seconds.to_string());
        (detail, message)
    } else {
        let error = result
            .error
            .clone()
            .unwrap_or_else(|| "update failed".to_owned());
        (error.clone(), TextMessage::new("", error))
    };
    let entry = HistoryEntry::new(
        "install",
        &result.name,
        Some(&result.package),
        result.ok,
        detail,
    )
    .with_detail_message(message);
    let _ = chipacabra_core::state::append_history(&entry);
}

/// Installs one update with a no-op event sink; useful in automation paths.
pub fn install_one(
    profile: &Profile,
    update: &AppUpdate,
    context: &OperationContext,
) -> InstallSummary {
    install_batch(
        profile,
        std::slice::from_ref(update),
        context,
        &mut crate::ignore_event,
    )
}

/// Runs a custom installation closure; exposed for install-resume adapters.
pub fn install_with_progress(
    profile: &Profile,
    update: &AppUpdate,
    progress: ProgressSink<'_>,
) -> Result<(), ProviderError> {
    ops::install_with_progress(profile, update, progress)
}
