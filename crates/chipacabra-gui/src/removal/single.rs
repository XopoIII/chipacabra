//! Single-application uninstall command.

use tauri::{AppHandle, State};

use crate::AppState;

use super::{UninstallSummary, cached_update};

/// Uninstalls one offered application and cleans up the selected leftovers.
#[tauri::command]
pub(crate) async fn uninstall_app(
    key: String,
    selected: Option<Vec<String>>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UninstallSummary, String> {
    let update = cached_update(&state, &key)?;
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let context = chipacabra_app::OperationContext::with_global_cancel();
        chipacabra_app::removal::uninstall_one(&update, selected, &context)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("uninstall task failed: {error}"))??;
    let remaining = state.remove_uninstalled(&key)?;
    crate::tray::set_count(&app, remaining);
    Ok(summary)
}
