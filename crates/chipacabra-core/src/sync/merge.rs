//! Three-way profile merge and rule-level conflict reporting.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config::{AppRule, Profile};
use crate::version::AppVersion;

/// Identity of one profile rule: name, provider and optional WSL distribution.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleKey {
    /// Rule name.
    pub name: String,
    /// Rule provider.
    pub provider: String,
    /// WSL distribution, when the rule targets one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distro: Option<String>,
}

impl RuleKey {
    /// Human-readable label used in conflict messages.
    fn label(&self) -> String {
        match &self.distro {
            Some(distro) => format!("{} ({}, {distro})", self.name, self.provider),
            None => format!("{} ({})", self.name, self.provider),
        }
    }
}

/// One rule that could not be merged automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflict {
    /// Rule identity shared by both machines.
    #[serde(flatten)]
    pub key: RuleKey,
    /// Human-readable description of the conflicting fields.
    pub detail: String,
}

/// Chosen side for a conflicting profile rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictSide {
    /// Keep the local rule.
    Local,
    /// Take the rule from the shared Gist.
    Remote,
}

/// Explicit resolution for one conflicting rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictResolution {
    /// Rule name.
    pub name: String,
    /// Rule provider.
    pub provider: String,
    /// WSL distribution, when the rule targets one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distro: Option<String>,
    /// Winning side.
    pub side: ConflictSide,
}

impl ConflictResolution {
    /// Rule key matching the conflict identity.
    fn key(&self) -> RuleKey {
        RuleKey {
            name: self.name.clone(),
            provider: self.provider.clone(),
            distro: self.distro.clone(),
        }
    }
}

/// Builds a lookup of chosen sides for conflicting rules.
pub fn resolution_map(resolutions: &[ConflictResolution]) -> BTreeMap<RuleKey, ConflictSide> {
    resolutions
        .iter()
        .map(|resolution| (resolution.key(), resolution.side))
        .collect()
}

/// Formats conflict details one per line for plain-text callers.
pub fn format_conflicts(conflicts: &[SyncConflict]) -> String {
    conflicts
        .iter()
        .map(|conflict| conflict.detail.as_str())
        .collect::<Vec<_>>()
        .join("\n")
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
    merge_profiles_with(base, local, remote, &BTreeMap::new()).map_err(|conflicts| {
        conflicts
            .into_iter()
            .map(|conflict| conflict.detail)
            .collect()
    })
}

/// Merges three profiles, resolving chosen rules from one side as a whole.
///
/// # Errors
/// Returns the remaining rule conflicts when a conflicting rule has no chosen
/// side.
pub fn merge_profiles_with(
    base: &Profile,
    local: &Profile,
    remote: &Profile,
    choices: &BTreeMap<RuleKey, ConflictSide>,
) -> Result<Profile, Vec<SyncConflict>> {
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
        let mut details = Vec::new();
        let merged = merge_rule(base_rule, local_rule, remote_rule, &key, &mut details);
        if details.is_empty() {
            if let Some(rule) = merged {
                rules.push(rule);
            }
            continue;
        }
        if let Some(side) = choices.get(&key) {
            let chosen = match side {
                ConflictSide::Local => local_rule,
                ConflictSide::Remote => remote_rule,
            };
            if let Some(rule) = chosen {
                rules.push(rule.clone());
            }
            continue;
        }
        conflicts.push(SyncConflict {
            key,
            detail: details.join("; "),
        });
    }
    if conflicts.is_empty() {
        let policy = merge_policy(base.policy, local.policy, remote.policy, &mut conflicts)?;
        Ok(Profile {
            apps: rules,
            policy,
        })
    } else {
        Err(conflicts)
    }
}

/// Three-way merge of the `[policy]` table, field by field.
fn merge_policy(
    base: crate::policy::Policy,
    local: crate::policy::Policy,
    remote: crate::policy::Policy,
    conflicts: &mut Vec<SyncConflict>,
) -> Result<crate::policy::Policy, Vec<SyncConflict>> {
    fn pick<T: PartialEq + Copy>(
        name: &str,
        base: T,
        local: T,
        remote: T,
        conflicts: &mut Vec<SyncConflict>,
    ) -> T {
        if local == remote {
            local
        } else if local == base {
            remote
        } else if remote == base {
            local
        } else {
            conflicts.push(SyncConflict {
                key: RuleKey {
                    name: format!("policy.{name}"),
                    provider: "policy".to_owned(),
                    distro: None,
                },
                detail: format!("policy.{name} differs between local and remote"),
            });
            local
        }
    }
    // `merge_policy` is only called when no rule conflicts were found; a
    // policy conflict needs to surface through the same error type.
    let mut policy_conflicts = Vec::new();
    let merged = crate::policy::Policy {
        auto_cooldown_days: pick(
            "auto_cooldown_days",
            base.auto_cooldown_days,
            local.auto_cooldown_days,
            remote.auto_cooldown_days,
            &mut policy_conflicts,
        ),
        auto_major_upgrades: pick(
            "auto_major_upgrades",
            base.auto_major_upgrades,
            local.auto_major_upgrades,
            remote.auto_major_upgrades,
            &mut policy_conflicts,
        ),
        security_advisories: pick(
            "security_advisories",
            base.security_advisories,
            local.security_advisories,
            remote.security_advisories,
            &mut policy_conflicts,
        ),
    };
    if policy_conflicts.is_empty() {
        let _ = conflicts;
        Ok(merged)
    } else {
        Err(policy_conflicts)
    }
}

/// Merges one rule, recording conflict details with `key` context.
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
    let label = key.label();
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
        name: key.name.clone(),
        provider: key.provider.clone(),
        id,
        pin,
        asset,
        silent_args,
        sha256,
        skip,
        auto,
        assets,
        distro: key.distro.clone(),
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
