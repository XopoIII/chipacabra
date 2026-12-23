//! Tauri commands for source cache cleanup, backed by `chipacabra-app`.

use chipacabra_app::{AppEvent, CleanupProgress, MaintenanceSummary, OperationContext};
use chipacabra_core::maintenance::{self, MaintenanceAction};
use tauri::{AppHandle, Emitter};

/// Emits one cleanup progress event to the webview.
pub(crate) fn emit_cleanup_progress(app: &AppHandle, event: CleanupProgress) {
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
    path: Option<String>,
    app: AppHandle,
) -> Result<MaintenanceSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        let context = OperationContext::with_global_cancel();
        let mut sink = |event: AppEvent| {
            if let AppEvent::CleanupProgress(progress) = event {
                emit_cleanup_progress(&app, progress);
            }
        };
        let result = chipacabra_app::cleanup::run_maintenance(
            &provider,
            &action_id,
            path.as_deref(),
            &context,
            &mut sink,
        );
        chipacabra_core::cancel::clear();
        let _ = app.emit("cleanup-finished", ());
        result.map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("maintenance task failed: {error}"))?
}
