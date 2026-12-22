//! Leftover cleanup commands and batch progress reporting.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::leftovers;
use chipacabra_core::oplog::OperationLog;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter as _};

use super::LeftoverSummary;

/// One leftover passed to the batch cleanup command.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverItem {
    /// Leftover identifier.
    id: String,
    /// Display name.
    name: String,
}

/// Result of cleaning one leftover inside a batch.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverBatchResult {
    /// Leftover identifier.
    id: String,
    /// Display name.
    name: String,
    /// Whether cleaning succeeded.
    ok: bool,
    /// Cleanup summary on success.
    summary: Option<LeftoverSummary>,
    /// Failure message on error.
    error: Option<String>,
}

/// Result of one leftover batch cleanup run.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverBatchSummary {
    /// Per-leftover outcomes in execution order.
    results: Vec<LeftoverBatchResult>,
    /// Whether the user stopped the batch early.
    cancelled: bool,
}

/// Cleans one leftover synchronously and records it in the log/history.
fn clean_one_leftover(id: &str) -> Result<LeftoverSummary, String> {
    let mut log = OperationLog::create().ok();
    if let Some(log) = log.as_mut() {
        log.record(&format!("cleaning leftover {id}"));
    }
    let result = leftovers::clean(id);
    match result {
        Ok(outcome) => {
            let mut removed: Vec<String> = outcome
                .removed_paths
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            removed.extend(
                outcome
                    .removed_registry_keys
                    .into_iter()
                    .map(|key| format!("registry: {key}")),
            );
            removed.extend(
                outcome
                    .removed_packages
                    .into_iter()
                    .map(|package| format!("package: {package}")),
            );
            let count = removed.len();
            if let Some(log) = log.as_mut() {
                log.record(&format!(
                    "ok {}: removed {} item(s), {} warning(s)",
                    outcome.name,
                    removed.len(),
                    outcome.warnings.len()
                ));
                for warning in &outcome.warnings {
                    log.record(&format!("warning: {warning}"));
                }
            }
            let detail = format!("removed {count} item(s)");
            let entry = chipacabra_core::state::HistoryEntry::new(
                "cleanup",
                &outcome.name,
                None,
                true,
                detail.clone(),
            )
            .with_detail_message(
                TextMessage::new("history.detail.cleanupRemoved", detail)
                    .with_param("count", count.to_string()),
            );
            let _ = chipacabra_core::state::append_history(&entry);
            Ok(LeftoverSummary {
                name: outcome.name,
                removed,
                notes: outcome.notes,
                warnings: outcome.warnings,
                log_path: log.as_ref().map(|log| log.path().display().to_string()),
            })
        }
        Err(error) => {
            if let Some(log) = log.as_mut() {
                log.record(&format!("failed leftover {id}: {error}"));
            }
            let entry = chipacabra_core::state::HistoryEntry::new(
                "cleanup",
                id,
                None,
                false,
                error.clone(),
            )
            .with_detail_message(TextMessage::new("", error.clone()));
            let _ = chipacabra_core::state::append_history(&entry);
            Err(error)
        }
    }
}

/// Builds a leftover cleanup progress event.
fn leftover_progress(
    label: &str,
    current: &str,
    done: u64,
    total: u64,
) -> crate::maintenance_cmd::CleanupProgressEvent {
    crate::maintenance_cmd::CleanupProgressEvent {
        kind: "leftovers".to_owned(),
        label: label.to_owned(),
        provider: None,
        action_id: None,
        current: Some(current.to_owned()),
        done,
        total: Some(total),
        bytes: None,
        cancellable: true,
    }
}

/// Cleans one orphaned uninstall entry, broken shortcut or WSL leftover.
pub(super) async fn clean_leftover(id: String, app: AppHandle) -> Result<LeftoverSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        crate::maintenance_cmd::emit_cleanup_progress(&app, leftover_progress(&id, &id, 0, 1));
        let result = clean_one_leftover(&id);
        chipacabra_core::cancel::clear();
        crate::maintenance_cmd::emit_cleanup_progress(&app, leftover_progress(&id, &id, 1, 1));
        let _ = app.emit("cleanup-finished", ());
        result
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
}

/// Cleans several leftovers sequentially with progress and cancellation.
pub(super) async fn clean_leftovers(
    items: Vec<LeftoverItem>,
    app: AppHandle,
) -> Result<LeftoverBatchSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        let total = u64::try_from(items.len()).unwrap_or(u64::MAX);
        let mut results = Vec::new();
        let mut cancelled = false;
        for (index, item) in items.iter().enumerate() {
            if chipacabra_core::cancel::is_requested() {
                cancelled = true;
                break;
            }
            let done = u64::try_from(index).unwrap_or(u64::MAX);
            crate::maintenance_cmd::emit_cleanup_progress(
                &app,
                leftover_progress(&item.name, &item.name, done, total),
            );
            match clean_one_leftover(&item.id) {
                Ok(summary) => results.push(LeftoverBatchResult {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    ok: true,
                    summary: Some(summary),
                    error: None,
                }),
                Err(error) => results.push(LeftoverBatchResult {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    ok: false,
                    summary: None,
                    error: Some(error),
                }),
            }
            let done = u64::try_from(index + 1).unwrap_or(u64::MAX);
            crate::maintenance_cmd::emit_cleanup_progress(
                &app,
                leftover_progress(&item.name, &item.name, done, total),
            );
        }
        chipacabra_core::cancel::clear();
        let _ = app.emit("cleanup-finished", ());
        Ok(LeftoverBatchSummary { results, cancelled })
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
}
