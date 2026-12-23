//! Synchronising the personal profile between machines.
//!
//! The shared profile is an ordinary `apps.toml` stored in a folder synced by
//! the user (a cloud drive, Syncthing or a git checkout). Each machine
//! remembers the last merged snapshot locally and performs a three-way
//! merge, so rules added on either side are combined and conflicting edits are
//! reported instead of being silently overwritten.

mod merge;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::cache;
use crate::config::{AppRule, Profile, ProfileError};

pub use merge::{
    ConflictResolution, ConflictSide, RuleKey, SyncConflict, format_conflicts, merge_profiles,
    merge_profiles_with, resolution_map,
};

/// Summary of one successful profile synchronisation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Rules added compared with the previous local profile.
    pub added: usize,
    /// Rules changed compared with the previous local profile.
    pub updated: usize,
    /// Rules removed compared with the previous local profile.
    pub removed: usize,
    /// Total rules in the merged profile.
    pub rules: usize,
    /// Whether the shared profile did not exist and was created.
    pub remote_created: bool,
}

/// Error while synchronising profiles.
#[derive(Debug, Error)]
pub enum SyncError {
    /// The profile could not be read or written.
    #[error(transparent)]
    Profile(#[from] ProfileError),
    /// Two machines changed the same rule fields differently.
    #[error("profile sync has conflicts:\n{0}")]
    Conflicts(String),
    /// A file operation failed.
    #[error("cannot access {path}: {source}")]
    Io {
        /// Path that failed.
        path: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
}

/// Synchronises `local_path` with the shared profile `remote_path`.
///
/// # Errors
/// Returns [`SyncError`] when a profile is invalid, files cannot be written or
/// local and remote edits conflict.
pub fn sync_profiles(local_path: &Path, remote_path: &Path) -> Result<SyncReport, SyncError> {
    sync_profiles_in(local_path, remote_path, &cache::cache_dir())
}

/// Synchronises profiles using an explicit cache directory for base snapshots.
fn sync_profiles_in(
    local_path: &Path,
    remote_path: &Path,
    cache_root: &Path,
) -> Result<SyncReport, SyncError> {
    let local = Profile::load_or_default(local_path)?;
    let remote_created = !remote_path.exists();
    let remote = Profile::load_or_default(remote_path)?;
    let base_path = base_path(cache_root, remote_path);
    let base = Profile::load_or_default(&base_path)?;
    let merged = merge_profiles(&base, &local, &remote)
        .map_err(|conflicts| SyncError::Conflicts(conflicts.join("\n")))?;
    let report = report_for(&local, &merged, remote_created);
    write_profile(local_path, &merged)?;
    write_profile(remote_path, &merged)?;
    write_profile(&base_path, &merged)?;
    Ok(report)
}

/// Builds the local base snapshot path for a shared profile.
fn base_path(cache_root: &Path, remote_path: &Path) -> PathBuf {
    let normalized = remote_path
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    let digest = Sha256::digest(normalized.as_bytes());
    let mut name = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(name, "{byte:02x}");
    }
    cache_root.join("profile-sync").join(format!("{name}.toml"))
}

/// Counts changes between the previous local profile and the merged one.
pub(crate) fn report_for(local: &Profile, merged: &Profile, remote_created: bool) -> SyncReport {
    let local_map = index(local);
    let merged_map = index(merged);
    let mut report = SyncReport {
        rules: merged_map.len(),
        remote_created,
        ..SyncReport::default()
    };
    for (key, rule) in &merged_map {
        match local_map.get(key) {
            None => report.added += 1,
            Some(old) if old != rule => report.updated += 1,
            Some(_) => {}
        }
    }
    report.removed = local_map
        .keys()
        .filter(|key| !merged_map.contains_key(*key))
        .count();
    report
}

/// Indexes rules by their `(name, provider, distro)` identity.
fn index(profile: &Profile) -> BTreeMap<RuleKey, AppRule> {
    let mut map = BTreeMap::new();
    for rule in &profile.apps {
        map.insert(
            RuleKey {
                name: rule.name.clone(),
                provider: rule.provider.clone(),
                distro: rule.distro.clone(),
            },
            rule.clone(),
        );
    }
    map
}

/// Writes a profile through a temporary file to avoid partial writes.
pub(crate) fn write_profile(path: &Path, profile: &Profile) -> Result<(), SyncError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| SyncError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    let text = toml::to_string_pretty(profile).map_err(ProfileError::Serialize)?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(|source| SyncError::Io {
        path: tmp.display().to_string(),
        source,
    })?;
    if cfg!(windows) && path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|source| SyncError::Io {
        path: path.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests;
