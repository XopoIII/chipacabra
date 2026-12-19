//! Synchronising the profile through a private GitHub Gist.

use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use crate::cache;
use crate::config::{Profile, ProfileError};
use crate::github_auth;
use crate::gui_settings;
use crate::providers::github::gist::GistClient;
use crate::sync::{merge_profiles, report_for, write_profile};

/// Result of one Gist synchronisation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GistSyncReport {
    /// GitHub Gist id.
    pub gist_id: String,
    /// Whether the Gist was created by this run.
    pub created: bool,
    /// Rules added to the local profile.
    pub added: usize,
    /// Rules changed in the local profile.
    pub updated: usize,
    /// Rules removed from the local profile.
    pub removed: usize,
    /// Total rules after merging.
    pub rules: usize,
}

/// Error while synchronising through a Gist.
#[derive(Debug, Error)]
pub enum GistSyncError {
    /// No GitHub token is available for the Gist API.
    #[error("GitHub sign-in is required for Gist sync")]
    NotAuthenticated,
    /// The GitHub Gist API failed.
    #[error("GitHub Gist: {0}")]
    Provider(String),
    /// The local or remote profile is invalid.
    #[error(transparent)]
    Profile(#[from] ProfileError),
    /// Both sides changed the same rule field differently.
    #[error("profile sync conflicts:\n{0}")]
    Conflicts(String),
    /// Writing the local profile or base snapshot failed.
    #[error(transparent)]
    Io(#[from] crate::sync::SyncError),
}

/// Builds the local base snapshot path for a Gist id.
fn base_path(gist_id: &str) -> PathBuf {
    let safe: String = gist_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
        .take(80)
        .collect();
    cache::cache_dir()
        .join("profile-sync-gist")
        .join(format!("{safe}.toml"))
}

/// Synchronises `local_path` with the given Gist, or finds/creates one.
///
/// # Errors
/// Returns [`GistSyncError`] when authentication fails, the API fails,
/// profiles conflict or local files cannot be written.
pub fn sync_with_gist(
    local_path: &Path,
    gist_id: Option<&str>,
) -> Result<GistSyncReport, GistSyncError> {
    let (token, _source) = github_auth::resolve_token().ok_or(GistSyncError::NotAuthenticated)?;
    let client = GistClient::new(token);
    let local = Profile::load_or_default(local_path)?;
    if let Some(id) = gist_id {
        return sync_existing(local_path, &client, id, local);
    }
    if let Some(id) = client
        .find_gist()
        .map_err(|error| GistSyncError::Provider(error.to_string()))?
    {
        return sync_existing(local_path, &client, &id, local);
    }
    let text = toml::to_string_pretty(&local).map_err(ProfileError::Serialize)?;
    let id = client
        .create_gist(&text)
        .map_err(|error| GistSyncError::Provider(error.to_string()))?;
    write_profile(&base_path(&id), &local)?;
    Ok(GistSyncReport {
        gist_id: id,
        created: true,
        added: 0,
        updated: 0,
        removed: 0,
        rules: local.apps.len(),
    })
}

/// Merges with an existing Gist and writes both sides on success.
fn sync_existing(
    local_path: &Path,
    client: &GistClient,
    id: &str,
    local: Profile,
) -> Result<GistSyncReport, GistSyncError> {
    let remote_text = client
        .get_file(id)
        .map_err(|error| GistSyncError::Provider(error.to_string()))?;
    let remote: Profile = if remote_text.trim().is_empty() {
        Profile::default()
    } else {
        toml::from_str::<Profile>(&remote_text).map_err(ProfileError::from)?
    };
    let base = Profile::load_or_default(&base_path(id))?;
    let merged = merge_profiles(&base, &local, &remote)
        .map_err(|conflicts| GistSyncError::Conflicts(conflicts.join("\n")))?;
    let report = report_for(&local, &merged, false);
    if remote != merged {
        let text = toml::to_string_pretty(&merged).map_err(ProfileError::Serialize)?;
        client
            .update_file(id, &text)
            .map_err(|error| GistSyncError::Provider(error.to_string()))?;
    }
    write_profile(local_path, &merged)?;
    write_profile(&base_path(id), &merged)?;
    Ok(GistSyncReport {
        gist_id: id.to_owned(),
        created: false,
        added: report.added,
        updated: report.updated,
        removed: report.removed,
        rules: report.rules,
    })
}

/// Synchronises when a Gist is configured in local GUI settings.
///
/// Returns `Ok(None)` when sync is not enabled.
///
/// # Errors
/// Returns [`GistSyncError`] when the configured Gist sync fails.
pub fn auto_sync(local_path: &Path) -> Result<Option<GistSyncReport>, GistSyncError> {
    let Some(gist_id) = gui_settings::load().gist_id else {
        return Ok(None);
    };
    sync_with_gist(local_path, Some(&gist_id)).map(Some)
}

/// Saves or clears the configured Gist id in local settings.
///
/// # Errors
/// Returns a message when the settings file cannot be written.
pub fn set_gist_id(gist_id: Option<String>) -> Result<(), String> {
    let mut settings = gui_settings::load();
    settings.gist_id = gist_id.filter(|id| !id.trim().is_empty());
    gui_settings::save(&settings)
}

/// Normalises Gist ids and Gist URLs to the id path segment.
pub fn normalize_gist_id(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    without_query
        .rsplit('/')
        .next()
        .unwrap_or(without_query)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::normalize_gist_id;

    #[test]
    fn normalizes_gist_ids_and_urls() {
        assert_eq!(normalize_gist_id("abc123"), "abc123");
        assert_eq!(
            normalize_gist_id("https://gist.github.com/user/abc123/"),
            "abc123"
        );
        assert_eq!(normalize_gist_id("abc123?plain=1"), "abc123");
    }
}
