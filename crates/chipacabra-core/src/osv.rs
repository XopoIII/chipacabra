//! Opt-in OSV.dev advisory lookup for outdated ecosystem packages.
//!
//! Only packages whose provider exposes a clear OSV ecosystem mapping are
//! queried (`npm`, `cargo`, `pip`/`pipx`, `gem`, `go`, including the same
//! ecosystems inside WSL). The installed and offered versions are queried as
//! exact versions; chipacabra does not implement its own version-range parser.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cache;
use crate::model::{AppUpdate, update_key};
use crate::policy::UpdateHints;

/// OSV query batch endpoint.
const ENDPOINT: &str = "https://api.osv.dev/v1/querybatch";

/// Maximum queries per HTTP request accepted by the batch endpoint.
const BATCH_LIMIT: usize = 500;

/// Cached advisory results are revalidated after this many seconds.
const CACHE_TTL_SECS: u64 = 24 * 60 * 60;

/// Maximum number of cached package/version entries.
const CACHE_LIMIT: usize = 5_000;

/// Request timeout for one OSV batch.
const TIMEOUT: Duration = Duration::from_secs(20);

/// One advisory reference returned by OSV.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvisoryRef {
    /// Advisory identifier (`GHSA-...`, `PYSEC-...`, `GO-...`).
    pub id: String,
    /// Last modification timestamp reported by OSV, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<String>,
}

impl AdvisoryRef {
    /// Public OSV advisory URL.
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://osv.dev/vulnerability/{}", self.id)
    }
}

/// Advisories affecting the installed and/or offered version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityInfo {
    /// Advisories fixed by the offered version.
    #[serde(default)]
    pub fixes: Vec<AdvisoryRef>,
    /// Advisories affecting both versions.
    #[serde(default)]
    pub remaining: Vec<AdvisoryRef>,
    /// Advisories newly introduced by the offered version.
    #[serde(default)]
    pub introduced: Vec<AdvisoryRef>,
    /// Unix timestamp when the lookup was performed.
    #[serde(default)]
    pub checked_at: u64,
}

impl SecurityInfo {
    /// Whether no advisory affects either version.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fixes.is_empty() && self.remaining.is_empty() && self.introduced.is_empty()
    }

    /// Whether the offered version is a security fix without a new advisory.
    #[must_use]
    pub fn is_security_fix(&self) -> bool {
        !self.fixes.is_empty() && self.introduced.is_empty()
    }
}

/// One exact-version query sent to OSV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct OsvQuery {
    package: OsvPackage,
    version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct OsvPackage {
    ecosystem: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct BatchResponse {
    #[serde(default)]
    results: Vec<BatchResult>,
}

#[derive(Debug, Default, Deserialize)]
struct BatchResult {
    #[serde(default)]
    vulns: Vec<OsvVulnerability>,
}

#[derive(Debug, Deserialize)]
struct OsvVulnerability {
    id: String,
    #[serde(default)]
    modified: Option<String>,
}

/// Cached advisory list for one exact package version.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    ids: Vec<AdvisoryRef>,
    checked_at: u64,
}

/// Ecosystem/name mapping for one update.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PackageTarget {
    ecosystem: &'static str,
    name: String,
}

/// Maps a provider/app ecosystem name to an OSV ecosystem identifier.
fn osv_ecosystem(ecosystem: &str) -> Option<&'static str> {
    match ecosystem {
        "npm" => Some("npm"),
        "cargo" => Some("crates.io"),
        "pip" | "pipx" => Some("PyPI"),
        "gem" => Some("RubyGems"),
        "go" => Some("Go"),
        _ => None,
    }
}

/// Normalizes a `PyPI` project name according to PEP 503.
fn normalize_pypi(name: &str) -> String {
    let mut output = String::with_capacity(name.len());
    let mut separator = false;
    for character in name.trim().chars() {
        if matches!(character, '-' | '_' | '.') {
            if !separator && !output.is_empty() {
                output.push('-');
            }
            separator = true;
        } else {
            output.push(character.to_ascii_lowercase());
            separator = false;
        }
    }
    if output.ends_with('-') {
        output.pop();
    }
    output
}

/// Computes the OSV package identity for an update, when supported.
fn package_target(update: &AppUpdate) -> Option<PackageTarget> {
    let ecosystem = match update.provider.as_str() {
        "wsl" => update.app.meta.ecosystem.as_deref()?,
        provider => provider,
    };
    let ecosystem = osv_ecosystem(ecosystem)?;
    if update.available.trim().is_empty() {
        return None;
    }
    update.app.version.as_ref()?;
    let raw_name = if update.provider == "wsl" || update.provider == "pipx" {
        update
            .app
            .meta
            .ecosystem_package
            .clone()
            .unwrap_or_else(|| update.package.clone())
    } else {
        update.package.clone()
    };
    let name = if ecosystem == "PyPI" {
        normalize_pypi(&raw_name)
    } else {
        raw_name.trim().to_owned()
    };
    (!name.is_empty()).then_some(PackageTarget { ecosystem, name })
}

/// Cache key for one exact package version.
fn cache_key(target: &PackageTarget, version: &str) -> String {
    format!("{}\n{}\n{}", target.ecosystem, target.name, version)
}

/// Queries OSV (using the local cache) and enriches `security` and `hints`.
///
/// Returns non-fatal warnings; network or response errors do not panic and do
/// not invalidate provider checks. `cache_path` defaults to the chipacabra
/// cache directory when `None`.
///
/// # Errors
/// This function returns warnings as `Err(Vec<String>)` only for internal
/// callers that prefer a flat result; callers should treat them as non-fatal.
pub fn enrich(
    updates: &[AppUpdate],
    hints: &mut BTreeMap<String, UpdateHints>,
    cache_path: Option<&Path>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut work = Vec::new();
    for update in updates {
        let Some(target) = package_target(update) else {
            continue;
        };
        let Some(installed) = update.app.version.as_ref() else {
            continue;
        };
        work.push((
            update_key(update),
            target,
            installed.as_str().to_owned(),
            update.available.clone(),
        ));
    }
    if work.is_empty() {
        return warnings;
    }
    let path = cache_path.map_or_else(|| cache::cache_dir().join("osv.json"), Path::to_path_buf);
    let mut cache = load_cache(&path);
    let now = crate::state::now_unix();
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build(),
    );
    let mut keys_to_fetch: Vec<(String, PackageTarget, String)> = Vec::new();
    for (_, target, installed, available) in &work {
        for version in [installed, available] {
            let key = cache_key(target, version);
            if cache
                .get(&key)
                .is_none_or(|entry| now.saturating_sub(entry.checked_at) >= CACHE_TTL_SECS)
            {
                keys_to_fetch.push((key, target.clone(), version.clone()));
            }
        }
    }
    let mut fetched = BTreeMap::new();
    if !keys_to_fetch.is_empty() {
        match fetch_missing(&agent, &keys_to_fetch, now) {
            Ok(results) => {
                for (key, ids) in results {
                    cache.insert(
                        key.clone(),
                        CacheEntry {
                            ids: ids.clone(),
                            checked_at: now,
                        },
                    );
                    fetched.insert(key, ids);
                }
                trim_cache(&mut cache);
                if let Err(error) = save_cache(&path, &cache) {
                    warnings.push(format!("cannot write OSV cache: {error}"));
                }
            }
            Err(error) => warnings.push(format!("OSV advisory lookup failed: {error}")),
        }
    }
    for (key, target, installed, available) in work {
        let installed_ids = lookup_ids(&cache, &fetched, &target, &installed);
        let available_ids = lookup_ids(&cache, &fetched, &target, &available);
        let info = compare_advisories(&installed_ids, &available_ids, now);
        if info.is_empty() {
            continue;
        }
        let hints_entry = hints.entry(key).or_default();
        hints_entry.security_fix = info.is_security_fix();
        hints_entry.security_introduced = !info.introduced.is_empty();
    }
    warnings
}

/// Reads advisory IDs for one exact version from fresh results or cache.
fn lookup_ids(
    cache: &BTreeMap<String, CacheEntry>,
    fetched: &BTreeMap<String, Vec<AdvisoryRef>>,
    target: &PackageTarget,
    version: &str,
) -> Vec<AdvisoryRef> {
    let key = cache_key(target, version);
    fetched
        .get(&key)
        .cloned()
        .or_else(|| cache.get(&key).map(|entry| entry.ids.clone()))
        .unwrap_or_default()
}

/// Compares installed and offered advisory sets.
fn compare_advisories(
    installed: &[AdvisoryRef],
    available: &[AdvisoryRef],
    checked_at: u64,
) -> SecurityInfo {
    let installed_map: BTreeMap<&str, &AdvisoryRef> = installed
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let available_map: BTreeMap<&str, &AdvisoryRef> = available
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let fixes = installed_map
        .iter()
        .filter(|(id, _)| !available_map.contains_key(*id))
        .map(|(_, item)| (*item).clone())
        .collect();
    let remaining = installed_map
        .iter()
        .filter(|(id, _)| available_map.contains_key(*id))
        .map(|(_, item)| (*item).clone())
        .collect();
    let introduced = available_map
        .iter()
        .filter(|(id, _)| !installed_map.contains_key(*id))
        .map(|(_, item)| (*item).clone())
        .collect();
    SecurityInfo {
        fixes,
        remaining,
        introduced,
        checked_at,
    }
}

/// Queries missing versions in batches and returns their advisory lists.
fn fetch_missing(
    agent: &ureq::Agent,
    items: &[(String, PackageTarget, String)],
    _now: u64,
) -> Result<BTreeMap<String, Vec<AdvisoryRef>>, String> {
    let mut output = BTreeMap::new();
    for chunk in items.chunks(BATCH_LIMIT) {
        let queries: Vec<OsvQuery> = chunk
            .iter()
            .map(|(_, target, version)| OsvQuery {
                package: OsvPackage {
                    ecosystem: target.ecosystem.to_owned(),
                    name: target.name.clone(),
                },
                version: version.clone(),
            })
            .collect();
        let body = serde_json::to_vec(&serde_json::json!({ "queries": queries }))
            .map_err(|error| error.to_string())?;
        let response = agent
            .post(ENDPOINT)
            .header("Content-Type", "application/json")
            .header("User-Agent", "chipacabra")
            .send(body)
            .map_err(|error| error.to_string())?;
        let text = response
            .into_body()
            .read_to_string()
            .map_err(|error| error.to_string())?;
        let parsed: BatchResponse =
            serde_json::from_str(&text).map_err(|error| error.to_string())?;
        if parsed.results.len() != chunk.len() {
            return Err(format!(
                "unexpected OSV response batch size: expected {}, got {}",
                chunk.len(),
                parsed.results.len()
            ));
        }
        for ((key, _, _), result) in chunk.iter().zip(parsed.results) {
            let ids: Vec<AdvisoryRef> = result
                .vulns
                .into_iter()
                .map(|vuln| AdvisoryRef {
                    id: vuln.id,
                    modified: vuln.modified,
                })
                .collect();
            output.insert(key.clone(), ids);
        }
    }
    Ok(output)
}

/// Loads the OSV cache, treating a missing or corrupt file as empty.
fn load_cache(path: &Path) -> BTreeMap<String, CacheEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes the cache atomically.
fn save_cache(path: &Path, cache: &BTreeMap<String, CacheEntry>) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::other("OSV cache has no parent directory"));
    };
    std::fs::create_dir_all(parent)?;
    let tmp: PathBuf = path.with_extension(format!("tmp-{}", std::process::id()));
    let bytes = serde_json::to_vec(cache).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, bytes)?;
    if cfg!(windows) && path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)
}

/// Drops the oldest cache entries above [`CACHE_LIMIT`].
fn trim_cache(cache: &mut BTreeMap<String, CacheEntry>) {
    while cache.len() > CACHE_LIMIT {
        let oldest = cache
            .iter()
            .min_by_key(|(key, entry)| (entry.checked_at, *key))
            .map(|(key, _)| key.clone());
        let Some(oldest) = oldest else {
            break;
        };
        cache.remove(&oldest);
    }
}

#[cfg(test)]
mod tests;
