//! Single-application uninstall command.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::oplog::OperationLog;
use tauri::{AppHandle, State};

use crate::AppState;

use super::{UninstallSummary, cached_update, run_uninstall};

/// Uninstalls one offered application and cleans up the selected leftovers.
#[tauri::command]
pub(crate) async fn uninstall_app(
    key: String,
    selected: Option<Vec<String>>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UninstallSummary, String> {
    let update = cached_update(&state, &key)?;
    let name = update.app.name.clone();
    let summary_key = key.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let mut log = OperationLog::create().ok();
        if let Some(log) = log.as_mut() {
            log.record(&format!("uninstalling {name} ({summary_key})"));
        }
        let result = run_uninstall(&update, selected);
        match result {
            Ok(mut summary) => {
                if let Some(log) = log.as_mut() {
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
                    log.record(&format!("ok {name}"));
                    summary.log_path = Some(log.path().display().to_string());
                }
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
                Ok(summary)
            }
            Err(error) => {
                if let Some(log) = log.as_mut() {
                    log.record(&format!("failed {name}: {error}"));
                }
                let entry = chipacabra_core::state::HistoryEntry::new(
                    "uninstall",
                    &name,
                    None,
                    false,
                    error.clone(),
                )
                .with_detail_message(TextMessage::new("", error.clone()));
                let _ = chipacabra_core::state::append_history(&entry);
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    let remaining = state.remove_uninstalled(&key)?;
    crate::tray::set_count(&app, remaining);
    Ok(summary)
}
