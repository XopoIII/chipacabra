//! Explicit profile loading, saving and Gist auto-sync helpers.

use std::path::Path;

use chipacabra_core::config::Profile;

use crate::error::{AppError, AppResult};

/// Loads a profile, treating a missing file as an empty profile.
pub fn load(profile_path: &Path) -> AppResult<Profile> {
    Profile::load_or_default(profile_path).map_err(AppError::from)
}

/// Loads a profile and refuses to continue if it does not exist.
pub fn load_existing(profile_path: &Path) -> AppResult<Profile> {
    Profile::load(profile_path).map_err(AppError::from)
}

/// Saves a profile to disk.
pub fn save(profile: &Profile, profile_path: &Path) -> AppResult<()> {
    profile.save(profile_path).map_err(AppError::from)
}

/// Runs Gist auto-sync, returning a non-fatal error message when it fails.
pub fn auto_sync(profile_path: &Path) -> Option<String> {
    chipacabra_core::gist_sync::auto_sync(profile_path)
        .err()
        .map(|error| error.to_string())
}

/// Loads a profile and performs Gist auto-sync first.
///
/// The profile still loads from local storage when sync fails; the returned
/// pair carries the sync failure so the frontend can display it.
pub fn load_with_sync(profile_path: &Path) -> AppResult<(Profile, Option<String>)> {
    let sync_error = auto_sync(profile_path);
    let profile = load(profile_path)?;
    Ok((profile, sync_error))
}

/// Re-exported profile type for callers using the service module.
pub use chipacabra_core::config::Profile as SharedProfile;

/// Saves a profile and triggers Gist auto-sync.
pub fn save_and_sync(profile: &Profile, profile_path: &Path) -> AppResult<()> {
    save(profile, profile_path)?;
    let _ = chipacabra_core::gist_sync::auto_sync(profile_path);
    Ok(())
}
