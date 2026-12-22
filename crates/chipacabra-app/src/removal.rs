//! Uninstall planning and execution shared by CLI, TUI and GUI.

mod plan;

pub use plan::{find_uninstall_target, plan_uninstall, plan_uninstall_batch};

use std::time::Instant;

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::journal::ActiveBatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::state::HistoryEntry;

use crate::context::{EventSink, OperationContext};
use crate::error::{AppError, AppResult};
use crate::events::AppEvent;
use crate::keys::update_key;
use crate::types::{UninstallBatchSummary, UninstallProgress, UninstallResult, UninstallSummary};

/// One application and its selected cleanup items in a batch uninstall.
#[derive(Debug, Clone, Default)]
pub struct UninstallSelection {
    /// Stable update key.
    pub key: String,
    /// Selected item ids; `None` uses the plan defaults.
    pub selected: Option<Vec<String>>,
}

/// Converts a non-macOS uninstall outcome into the shared summary.
#[cfg(not(target_os = "macos"))]
fn summary_from_outcome(
    key: String,
    name: &str,
    outcome: chipacabra_core::uninstall::UninstallOutcome,
) -> UninstallSummary {
    let list = |paths: Vec<std::path::PathBuf>| {
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect()
    };
    UninstallSummary {
        key,
        name: name.to_owned(),
        command: outcome.command,
        removed_paths: list(outcome.removed_paths),
        removed_registry_keys: outcome.removed_registry_keys,
        forgotten_receipts: Vec::new(),
        stopped_services: Vec::new(),
        reset_permissions: false,
        kept_paths: list(outcome.kept_paths),
        warnings: outcome.warnings,
        log_path: None,
    }
}

/// Converts a macOS cleanup outcome into the shared summary.
#[cfg(target_os = "macos")]
fn summary_from_cleanup(
    key: String,
    name: &str,
    outcome: chipacabra_core::uninstall::macos::CleanupOutcome,
) -> UninstallSummary {
    let list = |paths: Vec<std::path::PathBuf>| {
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect()
    };
    UninstallSummary {
        key,
        name: name.to_owned(),
        command: outcome.command,
        removed_paths: list(outcome.removed_paths),
        removed_registry_keys: Vec::new(),
        forgotten_receipts: outcome.forgotten_receipts,
        stopped_services: outcome.stopped_services,
        reset_permissions: outcome.reset_permissions,
        kept_paths: list(outcome.kept_paths),
        warnings: outcome.warnings,
        log_path: None,
    }
}

/// Runs the platform-specific uninstall without logging or history recording.
///
/// Used by batch adapters (for example the elevated GUI helper) that record
/// their own batch log and history entries.
pub fn execute_platform_uninstall(
    update: &AppUpdate,
    selected: Option<Vec<String>>,
) -> AppResult<UninstallSummary> {
    run_platform_uninstall(update, selected)
}

/// Runs the platform-specific uninstall for one application.
fn run_platform_uninstall(
    update: &AppUpdate,
    selected: Option<Vec<String>>,
) -> AppResult<UninstallSummary> {
    let key = update_key(update);
    let name = update.app.name.clone();
    #[cfg(windows)]
    if update.provider == "drivers" {
        let outcome = chipacabra_core::providers::drivers::remove(update)
            .map_err(|error| AppError::message("uninstall.failed", error))?;
        return Ok(UninstallSummary {
            key,
            name,
            command: Some(outcome.command),
            warnings: outcome.warnings,
            ..UninstallSummary::default()
        });
    }
    if let Some((_, command, _)) = plan::provider_command(update) {
        chipacabra_core::ops::uninstall_update(update)?;
        return Ok(UninstallSummary {
            key,
            name,
            command: Some(command),
            ..UninstallSummary::default()
        });
    }
    if let Some(distro) = update.scope.wsl_distro() {
        #[cfg(windows)]
        {
            let command = chipacabra_core::wsl::uninstall_plan_for(distro, update)
                .map_err(|error| AppError::message("uninstall.wsl", error))?;
            chipacabra_core::wsl::uninstall_update_for(distro, update)
                .map_err(|error| AppError::message("uninstall.wsl", error))?;
            return Ok(UninstallSummary {
                key,
                name,
                command: Some(command),
                ..UninstallSummary::default()
            });
        }
        #[cfg(not(windows))]
        {
            let _ = distro;
            return Err(AppError::message(
                "uninstall.wsl",
                "WSL is only available on Windows",
            ));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = selected;
        let plan = chipacabra_core::uninstall::macos::plan(&update.app);
        let allowed: std::collections::BTreeSet<String> =
            plan.items.iter().map(|item| item.id.clone()).collect();
        let ids: Vec<String> = selected.map_or_else(
            || {
                plan.items
                    .iter()
                    .filter(|item| item.enabled)
                    .map(|item| item.id.clone())
                    .collect()
            },
            |list| list.into_iter().filter(|id| allowed.contains(id)).collect(),
        );
        let outcome = chipacabra_core::uninstall::macos::execute(&update.app, &ids)
            .map_err(|error| AppError::message("uninstall.failed", error.to_string()))?;
        Ok(summary_from_cleanup(key, &name, outcome))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = selected;
        let outcome = chipacabra_core::uninstall::uninstall(&update.app)
            .map_err(|error| AppError::message("uninstall.failed", error.to_string()))?;
        Ok(summary_from_outcome(key, &name, outcome))
    }
}

/// Uninstalls one application, writing an operation log and history entry.
pub fn uninstall_one(
    update: &AppUpdate,
    selected: Option<Vec<String>>,
    context: &OperationContext,
) -> AppResult<UninstallSummary> {
    context.scope(|| {
        let name = update.app.name.clone();
        let key = update_key(update);
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("uninstalling {name} ({key})"));
        }
        match run_platform_uninstall(update, selected) {
            Ok(mut summary) => {
                record_success_log(log.as_mut(), &summary, &name);
                append_history(true, &summary.name, summary_detail(&summary));
                summary.log_path = log.as_ref().map(|log| log.path().display().to_string());
                Ok(summary)
            }
            Err(error) => {
                let message = error.to_string();
                record_failure_log(log.as_mut(), &name, &message);
                append_history(false, &name, message.clone());
                Err(error)
            }
        }
    })
}

/// Uninstalls several applications sequentially, continuing after failures.
pub fn uninstall_batch(
    updates: &[AppUpdate],
    selections: &[UninstallSelection],
    context: &OperationContext,
    events: EventSink<'_>,
) -> AppResult<UninstallBatchSummary> {
    context.scope(|| uninstall_batch_scoped(updates, selections, context, events))
}

/// Executes an uninstall batch inside an active cancellation scope.
fn uninstall_batch_scoped(
    updates: &[AppUpdate],
    selections: &[UninstallSelection],
    context: &OperationContext,
    events: EventSink<'_>,
) -> AppResult<UninstallBatchSummary> {
    let total = updates.len();
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!("start uninstalling {total} application(s)"));
    }
    let log_path = log.as_ref().map(|log| log.path().display().to_string());
    let mut journal = ActiveBatch::new("uninstall", log_path.clone(), total);
    let _ = journal.save();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    for (index, update) in updates.iter().enumerate() {
        if context.is_cancelled() {
            cancelled = true;
            break;
        }
        let key = update_key(update);
        let name = update.app.name.clone();
        let package = update.package.clone();
        journal.current = Some(format!("{name} ({package})"));
        let _ = journal.save();
        if let Some(log) = log.as_mut() {
            log.record(&format!(
                "{}/{total} uninstalling {name} ({package})",
                index + 1
            ));
        }
        events(AppEvent::UninstallProgress(UninstallProgress {
            done: index,
            total,
            key: key.clone(),
            name: name.clone(),
            package,
        }));
        let started = Instant::now();
        let selected = selections
            .iter()
            .find(|selection| selection.key == key)
            .and_then(|selection| selection.selected.clone());
        let outcome = run_platform_uninstall(update, selected);
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        journal.current = None;
        journal.completed = journal.completed.saturating_add(1);
        let _ = journal.save();
        let result = match outcome {
            Ok(mut summary) => {
                succeeded += 1;
                record_success_log(log.as_mut(), &summary, &name);
                append_history(true, &summary.name, summary_detail(&summary));
                summary.log_path = log.as_ref().map(|log| log.path().display().to_string());
                UninstallResult {
                    key,
                    name,
                    ok: true,
                    error: None,
                    summary: Some(summary),
                    elapsed_ms,
                }
            }
            Err(error) => {
                failed += 1;
                let message = error.to_string();
                record_failure_log(log.as_mut(), &name, &message);
                append_history(false, &name, message.clone());
                UninstallResult {
                    key,
                    name,
                    ok: false,
                    error: Some(message),
                    summary: None,
                    elapsed_ms,
                }
            }
        };
        events(AppEvent::UninstallResult(result));
    }
    if let Some(log) = log.as_mut() {
        log.record(&format!("finished: {succeeded} succeeded, {failed} failed"));
    }
    ActiveBatch::clear();
    Ok(UninstallBatchSummary {
        succeeded,
        failed,
        log_path,
        cancelled,
    })
}

/// Builds a short history detail for a successful uninstall.
fn summary_detail(summary: &UninstallSummary) -> String {
    format!(
        "removed {} path(s), {} registry key(s)",
        summary.removed_paths.len(),
        summary.removed_registry_keys.len()
    )
}

/// Appends an uninstall history entry.
fn append_history(ok: bool, name: &str, detail: String) {
    let message = if ok {
        let paths = detail
            .split("removed ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap_or("0");
        TextMessage::new("history.detail.removedPaths", detail.clone())
            .with_param("paths", paths.to_owned())
            .with_param("keys", "0")
    } else {
        TextMessage::new("", detail.clone())
    };
    let entry = HistoryEntry::new("uninstall", name, None, ok, detail).with_detail_message(message);
    let _ = chipacabra_core::state::append_history(&entry);
}

/// Writes detailed success lines to the operation log.
fn record_success_log(log: Option<&mut OperationLog>, summary: &UninstallSummary, label: &str) {
    let Some(log) = log else {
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
    log.record(&format!("ok {label}"));
}

/// Writes a failure line to the operation log.
fn record_failure_log(log: Option<&mut OperationLog>, label: &str, message: &str) {
    if let Some(log) = log {
        log.record(&format!("failed {label}: {message}"));
    }
}
