//! Synchronising the personal profile between machines.
//!
//! The shared profile is an ordinary `apps.toml` stored in a folder synced by
//! the user (a cloud drive, Syncthing or a git checkout). Each machine
//! remembers the last merged snapshot locally and performs a three-way
//! merge, so rules added on either side are combined and conflicting edits are
//! reported instead of being silently overwritten.

use std::collections::BTreeMap;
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
fn report_for(local: &Profile, merged: &Profile, remote_created: bool) -> SyncReport {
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
    let mut keys: Vec<(String, String)> = base_map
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
fn merge_rule(
    base: Option<&AppRule>,
    local: Option<&AppRule>,
    remote: Option<&AppRule>,
    key: &(String, String),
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
    let (Some(local_rule), Some(remote_rule)) = (local, remote) else {
        conflicts.push(format!(
            "{} ({}): removed on one side and edited on the other",
            key.0, key.1
        ));
        return None;
    };
    let base_rule = base;
    let label = format!("{} ({})", key.0, key.1);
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
    })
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

/// Indexes rules by their `(name, provider)` identity.
fn index(profile: &Profile) -> BTreeMap<(String, String), AppRule> {
    let mut map = BTreeMap::new();
    for rule in &profile.apps {
        map.insert((rule.name.clone(), rule.provider.clone()), rule.clone());
    }
    map
}

/// Writes a profile through a temporary file to avoid partial writes.
fn write_profile(path: &Path, profile: &Profile) -> Result<(), SyncError> {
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
mod tests {
    use super::{merge_profiles, sync_profiles_in};
    use crate::config::{AppRule, Profile};

    fn rule(name: &str, provider: &str, id: &str) -> AppRule {
        AppRule {
            name: name.to_owned(),
            provider: provider.to_owned(),
            id: id.to_owned(),
            pin: None,
            asset: None,
            silent_args: None,
            sha256: None,
            skip: Vec::new(),
            auto: false,
        }
    }

    fn profile(rules: Vec<AppRule>) -> Profile {
        Profile { apps: rules }
    }

    #[test]
    fn merges_additions_and_non_overlapping_fields() {
        let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
        let mut local_rule = rule("Krita", "github", "KDE/krita");
        local_rule.pin = Some("1.0".to_owned());
        let mut remote_rule = rule("Krita", "github", "KDE/krita");
        remote_rule.asset = Some("-setup.exe".to_owned());
        let local = profile(vec![local_rule, rule("App", "winget", "Vendor.App")]);
        let remote = profile(vec![remote_rule, rule("Other", "winget", "Vendor.Other")]);

        let merged = merge_profiles(&base, &local, &remote).expect("no conflicts");
        assert_eq!(merged.apps.len(), 3);
        let krita = merged
            .apps
            .iter()
            .find(|rule| rule.name == "Krita")
            .expect("krita merged");
        assert_eq!(krita.pin.as_deref(), Some("1.0"));
        assert_eq!(krita.asset.as_deref(), Some("-setup.exe"));
        assert!(merged.apps.iter().any(|rule| rule.name == "App"));
        assert!(merged.apps.iter().any(|rule| rule.name == "Other"));
    }

    #[test]
    fn applies_deletions_when_the_other_side_is_unchanged() {
        let base = profile(vec![
            rule("Keep", "github", "Owner/keep"),
            rule("Drop", "github", "Owner/drop"),
        ]);
        let local = profile(vec![rule("Keep", "github", "Owner/keep")]);
        let remote = base.clone();
        let merged = merge_profiles(&base, &local, &remote).expect("merge succeeds");
        assert_eq!(merged.apps.len(), 1);
        assert_eq!(merged.apps[0].name, "Keep");
    }

    #[test]
    fn reports_conflicting_edits_and_delete_edit_conflicts() {
        let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
        let mut local_rule = rule("Krita", "github", "KDE/krita");
        local_rule.pin = Some("1.0".to_owned());
        let mut remote_rule = rule("Krita", "github", "KDE/krita");
        remote_rule.pin = Some("2.0".to_owned());
        let conflicts = merge_profiles(
            &base,
            &profile(vec![local_rule]),
            &profile(vec![remote_rule]),
        )
        .expect_err("pin conflict");
        assert!(conflicts.iter().any(|line| line.contains("pin differs")));

        let mut changed = rule("Krita", "github", "KDE/krita");
        changed.asset = Some("-setup.exe".to_owned());
        let conflicts = merge_profiles(&base, &profile(vec![]), &profile(vec![changed]))
            .expect_err("delete/edit conflict");
        assert!(
            conflicts
                .iter()
                .any(|line| line.contains("edited on the other"))
        );
    }

    #[test]
    fn unions_skipped_versions_without_duplicates() {
        let base = profile(vec![]);
        let mut local = rule("Krita", "github", "KDE/krita");
        local.skip = vec!["1.0".to_owned()];
        let mut remote = rule("Krita", "github", "KDE/krita");
        remote.skip = vec!["v1.0".to_owned(), "2.0".to_owned()];
        let merged = merge_profiles(
            &profile(vec![]),
            &profile(vec![local]),
            &profile(vec![remote]),
        )
        .expect("no conflicts");
        assert_eq!(merged.apps[0].skip, vec!["1.0".to_owned(), "2.0".to_owned()]);
    }

    #[test]
    fn merges_auto_flag() {
        let base = profile(vec![rule("Krita", "github", "KDE/krita")]);
        let mut local = rule("Krita", "github", "KDE/krita");
        local.auto = true;
        let remote = rule("Krita", "github", "KDE/krita");
        let merged = merge_profiles(&base, &profile(vec![local.clone()]), &profile(vec![remote]))
            .expect("one-sided change wins");
        assert!(merged.apps[0].auto);

        let remote_also = local.clone();
        let merged = merge_profiles(
            &base,
            &profile(vec![local]),
            &profile(vec![remote_also]),
        )
        .expect("same change on both sides agrees");
        assert!(merged.apps[0].auto);
    }

    #[test]
    fn syncs_files_and_remembers_the_merged_base() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root =
            std::env::temp_dir().join(format!("chipacabra-sync-{}-{stamp}", std::process::id()));
        let cache = root.join("cache");
        let local_path = root.join("local/apps.toml");
        let remote_path = root.join("shared/apps.toml");
        std::fs::create_dir_all(local_path.parent().expect("parent")).expect("dirs create");
        let mut local = Profile::default();
        local.upsert(rule("Local App", "winget", "Vendor.Local"));
        local.save(&local_path).expect("local saves");

        assert!(!remote_path.exists(), "remote path must start missing");
        let report = sync_profiles_in(&local_path, &remote_path, &cache).expect("first sync");
        assert!(report.remote_created);
        assert_eq!(report.rules, 1);
        assert_eq!(report.added, 0);
        assert!(remote_path.exists());
        let remote = Profile::load(&remote_path).expect("remote loads");
        assert_eq!(remote.apps.len(), 1);

        let mut remote_edit = remote.clone();
        remote_edit.upsert(rule("Remote App", "github", "Owner/Remote"));
        remote_edit.save(&remote_path).expect("remote saves");
        let report = sync_profiles_in(&local_path, &remote_path, &cache).expect("second sync");
        assert!(!report.remote_created);
        assert_eq!(report.added, 1);
        let merged = Profile::load(&local_path).expect("local loads");
        assert_eq!(merged.apps.len(), 2);
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }
}
