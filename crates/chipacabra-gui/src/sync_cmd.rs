//! Tauri commands for profile sync through a private GitHub Gist.

use chipacabra_core::gist_sync::{self, GistSummary, GistSyncReport};
use chipacabra_core::gui_settings;
use serde::Serialize;

use crate::resolve_profile;

/// Local sync configuration exposed to the settings dialog.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncInfo {
    /// Linked Gist id, when sync is enabled.
    gist_id: Option<String>,
    /// Summary of the last successful sync, when one ran.
    last_sync: Option<gui_settings::LastSync>,
}

/// Reads the local sync configuration.
fn info() -> SyncInfo {
    let settings = gui_settings::load();
    SyncInfo {
        gist_id: settings.gist_id,
        last_sync: settings.last_sync,
    }
}

/// Runs one Gist sync on a blocking thread.
async fn run_sync(
    profile_path: Option<String>,
    gist_id: Option<String>,
) -> Result<GistSyncReport, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        gist_sync::sync_with_gist(&path, gist_id.as_deref()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("sync task failed: {error}"))?
}

/// Returns the configured Gist id.
#[tauri::command]
pub(crate) fn github_sync_info() -> SyncInfo {
    info()
}

/// Lists private profile Gists available to the signed-in account.
#[tauri::command]
pub(crate) async fn github_sync_list_gists() -> Result<Vec<GistSummary>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        gist_sync::list_gists().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("gist list task failed: {error}"))?
}

/// Enables sync by finding an existing private profile Gist or creating one.
#[tauri::command]
pub(crate) async fn github_sync_enable(
    profile_path: Option<String>,
) -> Result<GistSyncReport, String> {
    let report = run_sync(profile_path, None).await?;
    gist_sync::set_gist_id(Some(report.gist_id.clone()))?;
    Ok(report)
}

/// Links an existing Gist id or URL and syncs it immediately.
#[tauri::command]
pub(crate) async fn github_sync_link(
    profile_path: Option<String>,
    gist_id: String,
) -> Result<GistSyncReport, String> {
    let normalized = gist_sync::normalize_gist_id(&gist_id);
    if normalized.is_empty() {
        return Err("Gist id or URL is empty".to_owned());
    }
    let report = run_sync(profile_path, Some(normalized)).await?;
    gist_sync::set_gist_id(Some(report.gist_id.clone()))?;
    Ok(report)
}

/// Syncs the profile with the currently linked Gist.
#[tauri::command]
pub(crate) async fn github_sync_now(
    profile_path: Option<String>,
) -> Result<GistSyncReport, String> {
    let gist_id = gui_settings::load()
        .gist_id
        .ok_or_else(|| "GitHub sync is not enabled".to_owned())?;
    run_sync(profile_path, Some(gist_id)).await
}

/// Forgets the linked Gist locally without deleting it on GitHub.
#[tauri::command]
pub(crate) fn github_sync_disconnect() -> Result<SyncInfo, String> {
    gist_sync::set_gist_id(None)?;
    Ok(info())
}

/// Deletes the linked Gist on GitHub and forgets it locally.
#[tauri::command]
pub(crate) async fn github_sync_delete() -> Result<SyncInfo, String> {
    tauri::async_runtime::spawn_blocking(|| {
        gist_sync::delete_configured_gist().map_err(|error| error.to_string())?;
        Ok::<_, String>(info())
    })
    .await
    .map_err(|error| format!("sync delete task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::SyncInfo;

    #[test]
    fn serializes_sync_info_in_camel_case() {
        let json = serde_json::to_value(SyncInfo {
            gist_id: Some("abc".to_owned()),
            last_sync: None,
        })
        .expect("sync info serializes");
        assert_eq!(
            json,
            serde_json::json!({ "gistId": "abc", "lastSync": null })
        );
    }
}
