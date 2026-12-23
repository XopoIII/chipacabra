//! Tauri commands for profile sync through a private GitHub Gist.

use chipacabra_app::settings::{self, SyncInfo, SyncOutcome};
use chipacabra_core::gist_sync::GistSummary;
use chipacabra_core::sync::ConflictResolution;

use crate::resolve_profile;

/// Returns the configured Gist id and last sync summary.
#[tauri::command]
pub(crate) fn github_sync_info() -> SyncInfo {
    settings::sync_info()
}

/// Lists private profile Gists available to the signed-in account.
#[tauri::command]
pub(crate) async fn github_sync_list_gists() -> Result<Vec<GistSummary>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        settings::sync_list_gists().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("gist list task failed: {error}"))?
}

/// Enables sync by finding an existing private profile Gist or creating one.
#[tauri::command]
pub(crate) async fn github_sync_enable(
    profile_path: Option<String>,
) -> Result<SyncOutcome, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        settings::sync_enable_outcome(&path).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("sync task failed: {error}"))?
}

/// Links an existing Gist id or URL and syncs it immediately.
#[tauri::command]
pub(crate) async fn github_sync_link(
    profile_path: Option<String>,
    gist_id: String,
) -> Result<SyncOutcome, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        settings::sync_link_outcome(&path, &gist_id).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("sync task failed: {error}"))?
}

/// Syncs the profile with the currently linked Gist.
#[tauri::command]
pub(crate) async fn github_sync_now(profile_path: Option<String>) -> Result<SyncOutcome, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        settings::sync_now_outcome(&path).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("sync task failed: {error}"))?
}

/// Syncs the linked Gist applying per-rule conflict resolutions.
#[tauri::command]
pub(crate) async fn github_sync_resolve(
    profile_path: Option<String>,
    resolutions: Vec<ConflictResolution>,
) -> Result<SyncOutcome, String> {
    let path = resolve_profile(profile_path);
    tauri::async_runtime::spawn_blocking(move || {
        settings::sync_resolve(&path, &resolutions).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("sync task failed: {error}"))?
}

/// Forgets the linked Gist locally without deleting it on GitHub.
#[tauri::command]
pub(crate) fn github_sync_disconnect() -> Result<SyncInfo, String> {
    settings::sync_disconnect().map_err(|error| error.to_string())
}

/// Deletes the linked Gist on GitHub and forgets it locally.
#[tauri::command]
pub(crate) async fn github_sync_delete() -> Result<SyncInfo, String> {
    tauri::async_runtime::spawn_blocking(|| {
        settings::sync_delete().map_err(|error| error.to_string())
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
