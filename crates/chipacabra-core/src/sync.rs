//! Synchronising the personal profile between machines.
//!
//! The shared profile is an ordinary `apps.toml` stored in a folder synced by
//! the user (a cloud drive, Syncthing or a git checkout). Each machine
//! remembers the last merged snapshot locally and performs a three-way
//! merge, so rules added on either side are combined and conflicting edits are
//! reported instead of being silently overwritten.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::cache;
use crate::config::{AppRule, Profile, ProfileError};
use crate::version::AppVersion;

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

/// Merges three profiles field by field.
///
/// # Errors
/// Returns a list of human-readable conflicts when both sides changed the same
/// rule field differently.
pub fn merge_profiles(
    base: &Profile,
    local: &Profile,
    remote: &Profile,
) -> Result<Profile, Vec<String>> {
    let base_map = index(base);
    let local_map = index(local);
    let remote_map = index(remote);
    let mut keys: Vec<RuleKey> = base_map
        .keys()
        .chain(local_map.keys())
        .chain(remote_map.keys())
        .cloned()
        .collect();
    keys.sort();
    keys.dedup();
    let mut conflicts = Vec::new();
    let mut rules = Vec::new();
    for key in keys {
        let base_rule = base_map.get(&key);
        let local_rule = local_map.get(&key);
        let remote_rule = remote_map.get(&key);
        if let Some(rule) = merge_rule(base_rule, local_rule, remote_rule, &key, &mut conflicts) {
            rules.push(rule);
        }
    }
    if conflicts.is_empty() {
        Ok(Profile { apps: rules })
    } else {
        Err(conflicts)
    }
}

/// Merges one rule, recording conflicts with `key` context.
/// Identity of one profile rule: name, provider and optional WSL distribution.
type RuleKey = (String, String, Option<String>);

/// Merges one rule, recording conflicts with `key` context.
fn merge_rule(
    base: Option<&AppRule>,
    local: Option<&AppRule>,
    remote: Option<&AppRule>,
    key: &RuleKey,
    conflicts: &mut Vec<String>,
) -> Option<AppRule> {
    if local == remote {
        return local.cloned();
    }
    if local == base {
        return remote.cloned();
    }
    if remote == base {
        return local.cloned();
    }
    let label = match &key.2 {
        Some(distro) => format!("{} ({}, {distro})", key.0, key.1),
        None => format!("{} ({})", key.0, key.1),
    };
    let (Some(local_rule), Some(remote_rule)) = (local, remote) else {
        conflicts.push(format!(
            "{label}: removed on one side and edited on the other"
        ));
        return None;
    };
    let base_rule = base;
    let field = |name: &str,
                 base: Option<&str>,
                 local: Option<&str>,
                 remote: Option<&str>,
                 conflicts: &mut Vec<String>|
     -> Option<String> {
        if local == remote {
            return local.map(str::to_owned);
        }
        if local == base {
            return remote.map(str::to_owned);
        }
        if remote == base {
            return local.map(str::to_owned);
        }
        conflicts.push(format!(
            "{label}: {name} differs (local {:?}, remote {:?})",
            local.unwrap_or_default(),
            remote.unwrap_or_default()
        ));
        local.map(str::to_owned)
    };
    let id = field(
        "id",
        base_rule.map(|rule| rule.id.as_str()),
        Some(local_rule.id.as_str()),
        Some(remote_rule.id.as_str()),
        conflicts,
    )
    .unwrap_or_default();
    let pin = field(
        "pin",
        base_rule.and_then(|rule| rule.pin.as_deref()),
        local_rule.pin.as_deref(),
        remote_rule.pin.as_deref(),
        conflicts,
    );
    let asset = field(
        "asset",
        base_rule.and_then(|rule| rule.asset.as_deref()),
        local_rule.asset.as_deref(),
        remote_rule.asset.as_deref(),
        conflicts,
    );
    let silent_args = field(
        "silent_args",
        base_rule.and_then(|rule| rule.silent_args.as_deref()),
        local_rule.silent_args.as_deref(),
        remote_rule.silent_args.as_deref(),
        conflicts,
    );
    let sha256 = field(
        "sha256",
        base_rule.and_then(|rule| rule.sha256.as_deref()),
        local_rule.sha256.as_deref(),
        remote_rule.sha256.as_deref(),
        conflicts,
    );
    let skip = union_skip(base_rule, Some(local_rule), Some(remote_rule));
    let auto = merge_auto(base_rule, local_rule, remote_rule, &label, conflicts);
    let assets = merge_assets(base_rule, local_rule, remote_rule, &label, conflicts);
    Some(AppRule {
        name: key.0.clone(),
        provider: key.1.clone(),
        id,
        pin,
        asset,
        silent_args,
        sha256,
        skip,
        auto,
        assets,
        distro: key.2.clone(),
    })
}

/// Three-way merge of per-platform asset overrides, key by key.
fn merge_assets(
    base: Option<&AppRule>,
    local: &AppRule,
    remote: &AppRule,
    label: &str,
    conflicts: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut keys = BTreeSet::new();
    for rule in [base, Some(local), Some(remote)].into_iter().flatten() {
        keys.extend(rule.assets.keys().cloned());
    }
    let mut merged = BTreeMap::new();
    for key in keys {
        let base_value = base
            .and_then(|rule| rule.assets.get(&key))
            .map(String::as_str);
        let local_value = local.assets.get(&key).map(String::as_str);
        let remote_value = remote.assets.get(&key).map(String::as_str);
        let value = if local_value == remote_value {
            local_value
        } else if local_value == base_value {
            remote_value
        } else if remote_value == base_value {
            local_value
        } else {
            conflicts.push(format!(
                "{label}: assets.{key} differs (local {local_value:?}, remote {remote_value:?})"
            ));
            local_value
        };
        if let Some(value) = value {
            merged.insert(key, value.to_owned());
        }
    }
    merged
}

/// Three-way merge of the `auto` flag; a real conflict is reported.
fn merge_auto(
    base: Option<&AppRule>,
    local: &AppRule,
    remote: &AppRule,
    label: &str,
    conflicts: &mut Vec<String>,
) -> bool {
    let base = base.is_some_and(|rule| rule.auto);
    if local.auto == remote.auto {
        local.auto
    } else if local.auto == base {
        remote.auto
    } else if remote.auto == base {
        local.auto
    } else {
        conflicts.push(format!("{label}: auto differs"));
        local.auto
    }
}

/// Unions skipped versions from all three sides without duplicates.
fn union_skip(
    base: Option<&AppRule>,
    local: Option<&AppRule>,
    remote: Option<&AppRule>,
) -> Vec<String> {
    let mut skip: Vec<String> = Vec::new();
    for version in [base, local, remote]
        .into_iter()
        .flatten()
        .flat_map(|rule| rule.skip.iter())
    {
        let parsed = AppVersion::parse(version);
        if !skip
            .iter()
            .any(|existing| AppVersion::parse(existing) == parsed)
        {
            skip.push(version.clone());
        }
    }
    skip
}

/// Indexes rules by their `(name, provider, distro)` identity.
fn index(profile: &Profile) -> BTreeMap<RuleKey, AppRule> {
    let mut map = BTreeMap::new();
    for rule in &profile.apps {
        map.insert(
            (
                rule.name.clone(),
                rule.provider.clone(),
                rule.distro.clone(),
            ),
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
