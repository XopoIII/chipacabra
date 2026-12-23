//! Tauri commands for updating the desktop app through the signed updater.

use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

/// Update information shown in the Settings dialog.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelfUpdateView {
    /// Version currently running.
    current_version: String,
    /// Version available from the signed release manifest.
    version: String,
    /// Release notes, when the manifest includes them.
    notes: Option<String>,
    /// Publication date string, when present.
    date: Option<String>,
}

/// Download progress emitted while installing a desktop update.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SelfUpdateProgress {
    downloaded: usize,
    total: Option<u64>,
}

/// Checks the signed updater endpoint for a newer desktop release.
#[tauri::command]
pub(crate) async fn self_update_check(app: AppHandle) -> Result<Option<SelfUpdateView>, String> {
    let updater = app
        .updater_builder()
        .build()
        .map_err(|error| error.to_string())?;
    let update = updater.check().await.map_err(|error| error.to_string())?;
    Ok(update.map(|update| SelfUpdateView {
        current_version: update.current_version,
        version: update.version,
        notes: update.body,
        date: update.date.map(|date| date.to_string()),
    }))
}

/// Downloads, verifies and installs the available desktop update, then restarts.
#[tauri::command]
pub(crate) async fn self_update_install(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater_builder()
        .build()
        .map_err(|error| error.to_string())?;
    let Some(update) = updater.check().await.map_err(|error| error.to_string())? else {
        return Err("no update available".to_owned());
    };
    let events_app = app.clone();
    let mut downloaded = 0usize;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk;
                let _ = events_app.emit(
                    "self-update-progress",
                    SelfUpdateProgress {
                        downloaded,
                        total,
                    },
                );
            },
            || {},
        )
        .await
        .map_err(|error| error.to_string())?;
    app.restart();
}
