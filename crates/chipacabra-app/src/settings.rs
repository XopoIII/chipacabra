//! GitHub authentication, profile sync and scheduler settings.

use std::path::Path;
use std::time::Duration;

use chipacabra_core::automation::{self, ScheduleMode, ScheduleStatus};
use chipacabra_core::gist_sync::{self, GistSummary, GistSyncReport};
use chipacabra_core::github_auth;
use chipacabra_core::github_device::{self, DeviceLogin, GithubStatus};
use chipacabra_core::gui_settings::{self, LastSync};
use chipacabra_core::sync::{ConflictResolution, SyncConflict};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Timeout for GitHub status requests.
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);

/// Local Gist sync configuration exposed to settings screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInfo {
    /// Linked Gist id, when sync is enabled.
    pub gist_id: Option<String>,
    /// Summary of the last successful sync, when one ran.
    pub last_sync: Option<LastSync>,
}

/// Reads the local sync configuration.
pub fn sync_info() -> SyncInfo {
    let settings = gui_settings::load();
    SyncInfo {
        gist_id: settings.gist_id,
        last_sync: settings.last_sync,
    }
}

/// Lists private profile Gists visible to the signed-in account.
pub fn sync_list_gists() -> AppResult<Vec<GistSummary>> {
    gist_sync::list_gists().map_err(|error| AppError::other(error.to_string()))
}

/// Enables sync by finding or creating a Gist and linking it locally.
pub fn sync_enable(profile_path: &Path) -> AppResult<GistSyncReport> {
    let report = gist_sync::sync_with_gist(profile_path, None)
        .map_err(|error| AppError::other(error.to_string()))?;
    gist_sync::set_gist_id(Some(report.gist_id.clone())).map_err(AppError::other)?;
    Ok(report)
}

/// Links an existing Gist id or URL and syncs immediately.
pub fn sync_link(profile_path: &Path, gist_id: &str) -> AppResult<GistSyncReport> {
    let normalized = gist_sync::normalize_gist_id(gist_id);
    if normalized.is_empty() {
        return Err(AppError::message(
            "sync.emptyGist",
            "Gist id or URL is empty",
        ));
    }
    let report = gist_sync::sync_with_gist(profile_path, Some(&normalized))
        .map_err(|error| AppError::other(error.to_string()))?;
    gist_sync::set_gist_id(Some(report.gist_id.clone())).map_err(AppError::other)?;
    Ok(report)
}

/// Syncs the profile with the currently linked Gist.
pub fn sync_now(profile_path: &Path) -> AppResult<GistSyncReport> {
    let gist_id = gui_settings::load()
        .gist_id
        .ok_or_else(|| AppError::message("sync.notEnabled", "GitHub sync is not enabled"))?;
    gist_sync::sync_with_gist(profile_path, Some(&gist_id))
        .map_err(|error| AppError::other(error.to_string()))
}

/// Syncs the profile with a shared folder.
pub fn sync_folder(
    profile_path: &Path,
    remote_path: &Path,
) -> AppResult<chipacabra_core::sync::SyncReport> {
    chipacabra_core::sync::sync_profiles(profile_path, remote_path)
        .map_err(|error| AppError::other(error.to_string()))
}

/// Syncs a profile with an explicit or configured Gist.
pub fn sync_gist(profile_path: &Path, gist_id: Option<&str>) -> AppResult<GistSyncReport> {
    let configured = gui_settings::load().gist_id;
    let normalized = gist_id.map(gist_sync::normalize_gist_id);
    let target = normalized.as_deref().or(configured.as_deref());
    let report = gist_sync::sync_with_gist(profile_path, target)
        .map_err(|error| AppError::other(error.to_string()))?;
    gist_sync::set_gist_id(Some(report.gist_id.clone())).map_err(AppError::other)?;
    Ok(report)
}

/// Result of a sync attempt returned to the desktop UI: either a report or
/// rule conflicts that need an explicit choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutcome {
    /// Linked Gist id when known.
    pub gist_id: Option<String>,
    /// Completed sync report when the sync succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<GistSyncReport>,
    /// Rule conflicts that stopped the merge.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<SyncConflict>,
}

/// Converts a core sync result into a GUI outcome, linking the Gist and
/// keeping conflicts as structured data.
fn outcome_from(
    result: Result<GistSyncReport, gist_sync::GistSyncError>,
) -> AppResult<SyncOutcome> {
    match result {
        Ok(report) => {
            gist_sync::set_gist_id(Some(report.gist_id.clone())).map_err(AppError::other)?;
            Ok(SyncOutcome {
                gist_id: Some(report.gist_id.clone()),
                report: Some(report),
                conflicts: Vec::new(),
            })
        }
        Err(gist_sync::GistSyncError::Conflicts { gist_id, conflicts }) => {
            gist_sync::set_gist_id(Some(gist_id.clone())).map_err(AppError::other)?;
            Ok(SyncOutcome {
                gist_id: Some(gist_id),
                report: None,
                conflicts,
            })
        }
        Err(error) => Err(AppError::other(error.to_string())),
    }
}

/// Enables Gist sync for the GUI, returning conflicts as data.
pub fn sync_enable_outcome(profile_path: &Path) -> AppResult<SyncOutcome> {
    outcome_from(gist_sync::sync_with_gist(profile_path, None))
}

/// Links an existing Gist for the GUI, returning conflicts as data.
pub fn sync_link_outcome(profile_path: &Path, gist_id: &str) -> AppResult<SyncOutcome> {
    let normalized = gist_sync::normalize_gist_id(gist_id);
    if normalized.is_empty() {
        return Err(AppError::message(
            "sync.emptyGist",
            "Gist id or URL is empty",
        ));
    }
    outcome_from(gist_sync::sync_with_gist(profile_path, Some(&normalized)))
}

/// Syncs with the linked Gist for the GUI, returning conflicts as data.
pub fn sync_now_outcome(profile_path: &Path) -> AppResult<SyncOutcome> {
    let gist_id = gui_settings::load()
        .gist_id
        .ok_or_else(|| AppError::message("sync.notEnabled", "GitHub sync is not enabled"))?;
    outcome_from(gist_sync::sync_with_gist(profile_path, Some(&gist_id)))
}

/// Applies explicit conflict resolutions while syncing with the linked Gist.
pub fn sync_resolve(
    profile_path: &Path,
    resolutions: &[ConflictResolution],
) -> AppResult<SyncOutcome> {
    let gist_id = gui_settings::load()
        .gist_id
        .ok_or_else(|| AppError::message("sync.notEnabled", "GitHub sync is not enabled"))?;
    outcome_from(gist_sync::sync_with_gist_resolutions(
        profile_path,
        Some(&gist_id),
        resolutions,
    ))
}

/// Forgets the linked Gist locally without deleting it on GitHub.
pub fn sync_disconnect() -> AppResult<SyncInfo> {
    gist_sync::set_gist_id(None).map_err(AppError::other)?;
    Ok(sync_info())
}

/// Deletes the linked Gist on GitHub and forgets it locally.
pub fn sync_delete() -> AppResult<SyncInfo> {
    gist_sync::delete_configured_gist().map_err(|error| AppError::other(error.to_string()))?;
    Ok(sync_info())
}

/// Returns the current GitHub login, token source and API quota.
pub fn auth_status() -> GithubStatus {
    github_device::status_with_timeout(STATUS_TIMEOUT)
}

/// Validates and stores a personal access token.
pub fn auth_store_token(token: &str) -> AppResult<GithubStatus> {
    github_device::validate_and_store(token).map_err(AppError::other)
}

/// Removes the stored GitHub token and returns the resulting status.
pub fn auth_logout() -> AppResult<GithubStatus> {
    github_auth::clear_token().map_err(AppError::other)?;
    Ok(auth_status())
}

/// Requests a Device Flow code from GitHub.
pub fn auth_start_device() -> AppResult<DeviceLogin> {
    let client_id = github_auth::client_id().ok_or_else(|| {
        AppError::message(
            "auth.deviceNotConfigured",
            "GitHub Device Flow is not configured: set CHIPACABRA_GITHUB_CLIENT_ID or use a personal access token",
        )
    })?;
    github_device::request_device_code(&client_id).map_err(AppError::other)
}

/// Waits for a pending Device Flow login and stores the resulting token.
pub fn auth_complete_device(
    client_id: &str,
    device_code: &str,
    interval: u64,
    expires_in: u64,
    cancelled: &dyn Fn() -> bool,
) -> AppResult<GithubStatus> {
    let token =
        github_device::wait_for_login(client_id, device_code, interval, expires_in, cancelled)
            .map_err(AppError::other)?;
    github_device::validate_and_store(&token).map_err(AppError::other)
}

/// Opens a URL in the default browser.
pub fn open_browser(url: &str) -> AppResult<()> {
    github_device::open_browser(url).map_err(AppError::other)
}

/// Returns the configured GitHub OAuth client id.
pub fn github_client_id() -> Option<String> {
    github_auth::client_id()
}

/// Enables the daily scheduled run.
pub fn schedule_enable(
    exe: &Path,
    profile: &Path,
    at: &str,
    mode: ScheduleMode,
) -> AppResult<String> {
    automation::validate_time(at).map_err(|error| AppError::message("schedule.time", error))?;
    automation::enable_schedule(exe, profile, at, mode)
        .map_err(|error| AppError::message("schedule.enable", error))
}

/// Disables the daily scheduled run.
pub fn schedule_disable() -> AppResult<()> {
    automation::disable_schedule().map_err(|error| AppError::message("schedule.disable", error))
}

/// Returns the scheduler status.
pub fn schedule_status() -> ScheduleStatus {
    automation::schedule_status()
}
