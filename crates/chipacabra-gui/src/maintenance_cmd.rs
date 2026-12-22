//! Tauri commands for source cache cleanup and cleanup progress events.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::maintenance::{self, MaintenanceAction, MaintenanceOutcome};
use chipacabra_core::oplog::OperationLog;
use chipacabra_core::state::HistoryEntry;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Progress event emitted while a cleanup action or leftover batch runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupProgressEvent {
    /// `maintenance` or `leftovers`.
    pub kind: String,
    /// Display label or action id used by the webview for translation.
    pub label: String,
    /// Source/provider, when applicable.
    pub provider: Option<String>,
    /// Maintenance action id, when applicable.
    pub action_id: Option<String>,
    /// Current item or output line.
    pub current: Option<String>,
    /// Items processed so far.
    pub done: u64,
    /// Total items, when known.
    pub total: Option<u64>,
    /// Bytes freed so far.
    pub bytes: Option<u64>,
    /// Whether the operation responds to cancellation.
    pub cancellable: bool,
}

/// Emits one cleanup progress event to the webview.
pub(crate) fn emit_cleanup_progress(app: &AppHandle, event: CleanupProgressEvent) {
    let _ = app.emit("cleanup-progress", event);
}

/// Requests cancellation of the active cleanup operation.
#[tauri::command]
pub(crate) fn cancel_cleanup() -> Result<(), String> {
    chipacabra_core::cancel::request();
    Ok(())
}

/// Returns cleanup actions and previews for the requested sources.
#[tauri::command]
pub(crate) async fn maintenance_plan(
    providers: Vec<String>,
) -> Result<Vec<MaintenanceAction>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(maintenance::plan(&providers)))
        .await
        .map_err(|error| format!("maintenance plan task failed: {error}"))?
}

/// Runs one cleanup action, emitting progress and recording history.
#[tauri::command]
pub(crate) async fn run_maintenance(
    provider: String,
    action_id: String,
    app: AppHandle,
) -> Result<MaintenanceOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("cleaning {provider}/{action_id}"));
        }
        let progress_app = app.clone();
        let result = maintenance::run_with_progress(&provider, &action_id, |progress| {
            emit_cleanup_progress(
                &progress_app,
                CleanupProgressEvent {
                    kind: "maintenance".to_owned(),
                    label: progress.action_id.clone(),
                    provider: Some(progress.provider),
                    action_id: Some(progress.action_id),
                    current: progress.current,
                    done: progress.done,
                    total: progress.total,
                    bytes: Some(progress.bytes),
                    cancellable: true,
                },
            );
        });
        chipacabra_core::cancel::clear();
        match result {
            Ok(outcome) => {
                let detail = if outcome.cancelled {
                    format!(
                        "stopped after {} item(s), freed {} bytes",
                        outcome.removed_items,
                        outcome.freed_bytes.unwrap_or(0)
                    )
                } else {
                    outcome.freed_bytes.map_or_else(
                        || format!("removed {} item(s)", outcome.removed_items),
                        |bytes| {
                            format!(
                                "removed {} item(s), freed {} bytes",
                                outcome.removed_items, bytes
                            )
                        },
                    )
                };
                if let Some(log) = log.as_mut() {
                    if outcome.cancelled {
                        log.record(&format!("cancelled {provider}/{action_id}: {detail}"));
                    } else {
                        log.record(&format!("ok {provider}/{action_id}: {detail}"));
                    }
                    for warning in &outcome.warnings {
                        log.record(&format!("warning: {warning}"));
                    }
                }
                let entry = HistoryEntry::new(
                    "cleanup",
                    &format!("{provider}: {action_id}"),
                    None,
                    !outcome.cancelled,
                    detail.clone(),
                )
                .with_detail_message(TextMessage::new("", detail));
                let _ = chipacabra_core::state::append_history(&entry);
                let _ = app.emit("cleanup-finished", ());
                Ok(outcome)
            }
            Err(error) => {
                let message = error.to_string();
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed {provider}/{action_id}: {message}"));
                }
                let entry = HistoryEntry::new(
                    "cleanup",
                    &format!("{provider}: {action_id}"),
                    None,
                    false,
                    message.clone(),
                )
                .with_detail_message(TextMessage::new("", message.clone()));
                let _ = chipacabra_core::state::append_history(&entry);
                let _ = app.emit("cleanup-finished", ());
                Err(message)
            }
        }
    })
    .await
    .map_err(|error| format!("maintenance task failed: {error}"))?
}
