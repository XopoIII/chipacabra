//! Leftover cleanup commands, backed by `chipacabra-app`.

use chipacabra_app::cleanup::LeftoverChoice;
use chipacabra_app::{AppEvent, CleanupProgress, OperationContext};
use tauri::{AppHandle, Emitter as _};

use crate::maintenance_cmd::emit_cleanup_progress;

/// Builds a leftover cleanup progress event.
fn leftover_progress(label: &str, done: u64, total: u64) -> CleanupProgress {
    CleanupProgress {
        kind: "leftovers".to_owned(),
        label: label.to_owned(),
        provider: None,
        action_id: None,
        current: Some(label.to_owned()),
        done,
        total: Some(total),
        bytes: None,
        cancellable: true,
    }
}

/// Cleans one orphaned uninstall entry, broken shortcut or WSL leftover.
pub(super) async fn clean_leftover(
    id: String,
    app: AppHandle,
) -> Result<chipacabra_app::LeftoverSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        emit_cleanup_progress(&app, leftover_progress(&id, 0, 1));
        let context = OperationContext::with_global_cancel();
        let result = chipacabra_app::cleanup::clean_leftover(&id, &context)
            .map_err(|error| error.to_string());
        chipacabra_core::cancel::clear();
        emit_cleanup_progress(&app, leftover_progress(&id, 1, 1));
        let _ = app.emit("cleanup-finished", ());
        result
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
}

/// Cleans several leftovers sequentially with progress and cancellation.
pub(super) async fn clean_leftovers(
    items: Vec<LeftoverChoice>,
    app: AppHandle,
) -> Result<chipacabra_app::LeftoverBatchSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        chipacabra_core::cancel::clear();
        let context = OperationContext::with_global_cancel();
        let mut sink = |event: AppEvent| {
            if let AppEvent::CleanupProgress(progress) = event {
                emit_cleanup_progress(&app, progress);
            }
        };
        let summary = chipacabra_app::cleanup::clean_leftovers(&items, &context, &mut sink);
        chipacabra_core::cancel::clear();
        let _ = app.emit("cleanup-finished", ());
        Ok(summary)
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?
}
