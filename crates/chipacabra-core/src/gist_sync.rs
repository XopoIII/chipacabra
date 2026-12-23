//! Synchronising the profile through a private GitHub Gist.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use crate::cache;
use crate::config::{Profile, ProfileError};
use crate::github_auth;
use crate::gui_settings::{self, LastSync};
use crate::providers::ProviderError;
use crate::providers::github::gist::GistClient;
pub use crate::providers::github::gist::GistSummary;
use crate::state::now_unix;
use crate::sync::{
    ConflictResolution, ConflictSide, RuleKey, SyncConflict, format_conflicts, merge_profiles_with,
    report_for, resolution_map, write_profile,
};

/// How many times a concurrent remote change is retried.
const MAX_SYNC_ATTEMPTS: usize = 3;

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
    /// No Gist id is configured on this machine.
    #[error("no Gist is linked; enable sync first")]
    NotConfigured,
    /// The GitHub Gist API failed.
    #[error("GitHub Gist: {0}")]
    Provider(String),
    /// The local or remote profile is invalid.
    #[error(transparent)]
    Profile(#[from] ProfileError),
    /// Both sides changed the same rule field differently.
    #[error("profile sync conflicts:\n{}", format_conflicts(conflicts))]
    Conflicts {
        /// Gist id that was compared.
        gist_id: String,
        /// Rule-level conflicts that stopped the merge.
        conflicts: Vec<SyncConflict>,
    },
    /// Writing the local profile or base snapshot failed.
    #[error(transparent)]
    Io(#[from] crate::sync::SyncError),
}

/// Operations needed from the GitHub Gist API.
///
/// The trait lets tests exercise merging, retries and conflicts without
/// talking to the network.
pub trait GistBackend {
    /// Finds an existing private profile Gist.
    fn find_gist(&self) -> Result<Option<String>, ProviderError>;
    /// Reads the profile file from a Gist.
    fn get_file(&self, id: &str) -> Result<String, ProviderError>;
    /// Creates a private Gist with the profile file.
    fn create_gist(&self, content: &str) -> Result<String, ProviderError>;
    /// Replaces the profile file in an existing Gist.
    fn update_file(&self, id: &str, content: &str) -> Result<(), ProviderError>;
    /// Deletes an existing Gist.
    fn delete_gist(&self, id: &str) -> Result<(), ProviderError>;
}

impl GistBackend for GistClient {
    fn find_gist(&self) -> Result<Option<String>, ProviderError> {
        GistClient::find_gist(self)
    }

    fn get_file(&self, id: &str) -> Result<String, ProviderError> {
        GistClient::get_file(self, id)
    }

    fn create_gist(&self, content: &str) -> Result<String, ProviderError> {
        GistClient::create_gist(self, content)
    }

    fn update_file(&self, id: &str, content: &str) -> Result<(), ProviderError> {
        GistClient::update_file(self, id, content)
    }

    fn delete_gist(&self, id: &str) -> Result<(), ProviderError> {
        GistClient::delete_gist(self, id)
    }
}

/// Default directory for per-Gist base snapshots.
fn default_base_root() -> PathBuf {
    cache::cache_dir().join("profile-sync-gist")
}

/// Builds the local base snapshot path for a Gist id.
fn base_path_in(root: &Path, gist_id: &str) -> PathBuf {
    let safe: String = gist_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
        .take(80)
        .collect();
    root.join(format!("{safe}.toml"))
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
    sync_with_gist_resolutions(local_path, gist_id, &[])
}

/// Synchronises `local_path` with the given Gist using explicit conflict
/// resolutions for individual rules.
///
/// # Errors
/// Returns [`GistSyncError`] when authentication fails, the API fails,
/// unresolved conflicts remain or local files cannot be written.
pub fn sync_with_gist_resolutions(
    local_path: &Path,
    gist_id: Option<&str>,
    resolutions: &[ConflictResolution],
) -> Result<GistSyncReport, GistSyncError> {
    let (token, _source) = github_auth::resolve_token().ok_or(GistSyncError::NotAuthenticated)?;
    let client = GistClient::new(token);
    let report = sync_with_backend_resolutions(
        local_path,
        gist_id,
        &client,
        &default_base_root(),
        resolutions,
    )?;
    record_sync(&report);
    Ok(report)
}

/// Runs the synchronisation against any backend and base-snapshot directory.
///
/// # Errors
/// Returns [`GistSyncError`] when the API fails, profiles conflict or files
/// cannot be written.
pub fn sync_with_backend<B: GistBackend>(
    local_path: &Path,
    gist_id: Option<&str>,
    client: &B,
    base_root: &Path,
) -> Result<GistSyncReport, GistSyncError> {
    sync_with_backend_resolutions(local_path, gist_id, client, base_root, &[])
}

/// Runs the synchronisation applying per-rule conflict resolutions.
///
/// # Errors
/// Returns [`GistSyncError`] when the API fails, unresolved conflicts remain or
/// files cannot be written.
pub fn sync_with_backend_resolutions<B: GistBackend>(
    local_path: &Path,
    gist_id: Option<&str>,
    client: &B,
    base_root: &Path,
    resolutions: &[ConflictResolution],
) -> Result<GistSyncReport, GistSyncError> {
    let choices = resolution_map(resolutions);
    let local = Profile::load_or_default(local_path)?;
    if let Some(id) = gist_id {
        return sync_existing(local_path, base_root, client, id, local, &choices);
    }
    if let Some(id) = client
        .find_gist()
        .map_err(|error| GistSyncError::Provider(error.to_string()))?
    {
        return sync_existing(local_path, base_root, client, &id, local, &choices);
    }
    let text = toml::to_string_pretty(&local).map_err(ProfileError::Serialize)?;
    let id = client
        .create_gist(&text)
        .map_err(|error| GistSyncError::Provider(error.to_string()))?;
    write_profile(&base_path_in(base_root, &id), &local)?;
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
///
/// The remote file is read again before writing; a concurrent change triggers
/// another fetch and merge, up to [`MAX_SYNC_ATTEMPTS`] attempts. Semantic
/// conflicts are returned immediately and never overwrite either side.
fn sync_existing<B: GistBackend>(
    local_path: &Path,
    base_root: &Path,
    client: &B,
    id: &str,
    local: Profile,
    choices: &BTreeMap<RuleKey, ConflictSide>,
) -> Result<GistSyncReport, GistSyncError> {
    let mut last_error = String::from("remote changed concurrently");
    for _ in 0..MAX_SYNC_ATTEMPTS {
        let remote_text = match client.get_file(id) {
            Ok(text) => text,
            Err(error) => {
                last_error = error.to_string();
                continue;
            }
        };
        let remote: Profile = if remote_text.trim().is_empty() {
            Profile::default()
        } else {
            toml::from_str::<Profile>(&remote_text).map_err(ProfileError::from)?
        };
        let base = Profile::load_or_default(&base_path_in(base_root, id))?;
        let merged = merge_profiles_with(&base, &local, &remote, choices).map_err(|conflicts| {
            GistSyncError::Conflicts {
                gist_id: id.to_owned(),
                conflicts,
            }
        })?;
        let report = report_for(&local, &merged, false);
        if remote != merged {
            match client.get_file(id) {
                Ok(current) if current != remote_text => {
                    "remote Gist changed during merge".clone_into(&mut last_error);
                    continue;
                }
                Ok(_) => {}
                Err(error) => {
                    last_error = error.to_string();
                    continue;
                }
            }
            let text = toml::to_string_pretty(&merged).map_err(ProfileError::Serialize)?;
            if let Err(error) = client.update_file(id, &text) {
                last_error = error.to_string();
                continue;
            }
        }
        write_profile(local_path, &merged)?;
        write_profile(&base_path_in(base_root, id), &merged)?;
        return Ok(GistSyncReport {
            gist_id: id.to_owned(),
            created: false,
            added: report.added,
            updated: report.updated,
            removed: report.removed,
            rules: report.rules,
        });
    }
    Err(GistSyncError::Provider(format!(
        "concurrent update retry limit reached: {last_error}"
    )))
}

/// Lists private Gists on GitHub that contain a chipacabra profile.
///
/// # Errors
/// Returns [`GistSyncError`] when sign-in is missing or the API fails.
pub fn list_gists() -> Result<Vec<GistSummary>, GistSyncError> {
    let (token, _source) = github_auth::resolve_token().ok_or(GistSyncError::NotAuthenticated)?;
    GistClient::new(token)
        .list_profile_gists()
        .map_err(|error| GistSyncError::Provider(error.to_string()))
}

/// Stores the last successful sync summary in local GUI settings.
fn record_sync(report: &GistSyncReport) {
    let mut settings = gui_settings::load();
    settings.last_sync = Some(LastSync {
        at: now_unix(),
        added: report.added,
        updated: report.updated,
        removed: report.removed,
        rules: report.rules,
    });
    let _ = gui_settings::save(&settings);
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

/// Deletes the linked Gist on GitHub and forgets it locally.
///
/// # Errors
/// Returns [`GistSyncError`] when no Gist is linked, authentication fails or
/// the delete request fails.
pub fn delete_configured_gist() -> Result<(), GistSyncError> {
    let id = gui_settings::load()
        .gist_id
        .ok_or(GistSyncError::NotConfigured)?;
    let (token, _source) = github_auth::resolve_token().ok_or(GistSyncError::NotAuthenticated)?;
    GistClient::new(token)
        .delete_gist(&id)
        .map_err(|error| GistSyncError::Provider(error.to_string()))?;
    set_gist_id(None).map_err(GistSyncError::Provider)?;
    let _ = std::fs::remove_file(base_path_in(&default_base_root(), &id));
    Ok(())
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
mod tests;
