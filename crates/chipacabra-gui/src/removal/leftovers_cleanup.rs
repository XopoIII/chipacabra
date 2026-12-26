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
    use tauri::Manager as _;
    let claims = crate::operations::leftover_claims(std::slice::from_ref(&id));
    let handle = app.state::<crate::AppState>().operations.begin(
        "leftover",
        &format!("cleaning {id}"),
        claims,
        Some(&app),
    )?;
    let token = handle.token();
    let result = tauri::async_runtime::spawn_blocking(move || {
        emit_cleanup_progress(&app, leftover_progress(&id, 0, 1));
        let context = OperationContext::with_token(token);
        let result = chipacabra_app::cleanup::clean_leftover(&id, &context)
            .map_err(|error| error.to_string());
        emit_cleanup_progress(&app, leftover_progress(&id, 1, 1));
        let _ = app.emit("cleanup-finished", ());
        result
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?;
    drop(handle);
    result
}

/// Cleans several leftovers sequentially with progress and cancellation.
pub(super) async fn clean_leftovers(
    items: Vec<LeftoverChoice>,
    app: AppHandle,
) -> Result<chipacabra_app::LeftoverBatchSummary, String> {
    use tauri::Manager as _;
    let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
    let claims = crate::operations::leftover_claims(&ids);
    let label = format!("cleaning {} leftover(s)", items.len());
    let handle =
        app.state::<crate::AppState>()
            .operations
            .begin("leftover", &label, claims, Some(&app))?;
    let token = handle.token();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let context = OperationContext::with_token(token);
        let mut sink = |event: AppEvent| {
            if let AppEvent::CleanupProgress(progress) = event {
                emit_cleanup_progress(&app, progress);
            }
        };
        let summary = chipacabra_app::cleanup::clean_leftovers(&items, &context, &mut sink);
        let _ = app.emit("cleanup-finished", ());
        Ok(summary)
    })
    .await
    .map_err(|error| format!("cleanup task failed: {error}"))?;
    drop(handle);
    result
}
