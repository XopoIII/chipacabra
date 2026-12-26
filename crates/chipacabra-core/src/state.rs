//! Persisted check snapshots and operation history.
//!
//! `last-check.json` holds the latest check result so scheduled runs, the GUI
//! and `cpc doctor` can show something without re-running every provider.
//! `history.json` is a bounded list of recent install, uninstall and cleanup
//! operations.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::cache;
use crate::leftovers::Leftover;
use crate::model::{AppUpdate, InstalledApp};
use crate::ops::CheckReport;

/// Serializes read-modify-write updates of `history.json` within one process.
static HISTORY_LOCK: Mutex<()> = Mutex::new(());

/// Maximum number of entries kept in `history.json`.
pub const HISTORY_LIMIT: usize = 200;

/// Current Unix time in seconds, or zero if the clock is before the epoch.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Serializable snapshot of one provider check.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckSnapshot {
    /// Unix timestamp when the check finished.
    pub checked_at: u64,
    /// Updates offered by providers.
    pub updates: Vec<AppUpdate>,
    /// Cleanup leftovers found during the scan.
    #[serde(default)]
    pub leftovers: Vec<Leftover>,
    /// Provider errors as display strings.
    #[serde(default)]
    pub errors: Vec<String>,
    /// Installed apps no provider or rule can update.
    #[serde(default)]
    pub unmanaged: Vec<InstalledApp>,
    /// Advisory comparison keyed by update key.
    #[serde(default)]
    pub security: std::collections::BTreeMap<String, crate::osv::SecurityInfo>,
    /// Non-fatal lookup warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl CheckSnapshot {
    /// Builds a snapshot from a live check report.
    pub fn from_report(report: &CheckReport) -> Self {
        Self {
            checked_at: now_unix(),
            updates: report.updates.clone(),
            leftovers: report.leftovers.clone(),
            errors: report.errors.iter().map(ToString::to_string).collect(),
            unmanaged: report.unmanaged.clone(),
            security: report.security.clone(),
            warnings: report.warnings.clone(),
        }
    }

    /// Path of `last-check.json` under the chipacabra cache directory.
    pub fn path() -> PathBuf {
        cache::cache_dir().join("last-check.json")
    }

    /// Writes the snapshot to the cache directory.
    ///
    /// # Errors
    /// Returns the I/O error when the file cannot be written.
    pub fn save(&self) -> std::io::Result<()> {
        write_json(&Self::path(), self)
    }

    /// Reads the last snapshot; a missing or malformed file is `None`.
    pub fn load() -> Option<Self> {
        read_json(&Self::path())
    }
}

/// One recorded operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// Unix timestamp of the operation.
    pub timestamp: u64,
    /// Operation kind: `install`, `uninstall` or `cleanup`.
    pub action: String,
    /// Display name of the application or item.
    pub name: String,
    /// Provider package id, when relevant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// Whether the operation succeeded.
    pub ok: bool,
    /// Short result or error description.
    #[serde(default)]
    pub detail: String,
    /// Keyed translation of authored details, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_message: Option<crate::i18n::TextMessage>,
}

impl HistoryEntry {
    /// Creates a history entry stamped with the current time.
    pub fn new(
        action: &str,
        name: &str,
        package: Option<&str>,
        ok: bool,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            timestamp: now_unix(),
            action: action.to_owned(),
            name: name.to_owned(),
            package: package.map(str::to_owned),
            ok,
            detail: detail.into(),
            detail_message: None,
        }
    }

    /// Attaches a translatable GUI message for the detail text.
    #[must_use]
    pub fn with_detail_message(mut self, message: crate::i18n::TextMessage) -> Self {
        self.detail_message = Some(message);
        self
    }
}

/// Path of `history.json` under the chipacabra cache directory.
pub fn history_path() -> PathBuf {
    cache::cache_dir().join("history.json")
}

/// Reads recorded history; a missing or malformed file is empty.
pub fn load_history() -> Vec<HistoryEntry> {
    load_history_in(&history_path())
}

/// Appends one entry to the history file, trimming the oldest entries.
///
/// # Errors
/// Returns the I/O error when the file cannot be read or written.
pub fn append_history(entry: &HistoryEntry) -> std::io::Result<()> {
    append_history_in(&history_path(), entry)
}

/// Reads history from an explicit path.
pub fn load_history_in(path: &Path) -> Vec<HistoryEntry> {
    read_json(path).unwrap_or_default()
}

/// Appends one entry to an explicit history path.
pub fn append_history_in(path: &Path, entry: &HistoryEntry) -> std::io::Result<()> {
    let _guard = HISTORY_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut entries = load_history_in(path);
    entries.push(entry.clone());
    let overflow = entries.len().saturating_sub(HISTORY_LIMIT);
    if overflow > 0 {
        entries.drain(..overflow);
    }
    write_json(path, &entries)
}

/// Writes a value as pretty JSON, creating parent directories.
fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    std::fs::write(path, bytes)
}

/// Reads a JSON value, treating missing or malformed files as absent.
fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::{CheckSnapshot, HISTORY_LIMIT, HistoryEntry, append_history_in, load_history_in};
    use crate::ops::CheckReport;

    #[test]
    fn snapshot_round_trips_through_json() {
        let dir = std::env::temp_dir().join(format!("chipacabra-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let path = dir.join("last-check.json");
        let snapshot = CheckSnapshot::from_report(&CheckReport::default());
        super::write_json(&path, &snapshot).expect("snapshot writes");
        let loaded: CheckSnapshot = super::read_json(&path).expect("snapshot reads");
        assert_eq!(loaded.checked_at, snapshot.checked_at);
        assert!(loaded.updates.is_empty());
        std::fs::remove_dir_all(dir).expect("temp dir cleans up");
    }

    #[test]
    fn history_trims_oldest_entries() {
        let dir = std::env::temp_dir().join(format!("chipacabra-history-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let path = dir.join("history.json");
        for index in 0..(HISTORY_LIMIT + 3) {
            append_history_in(
                &path,
                &HistoryEntry::new("install", &format!("App {index}"), None, true, "ok"),
            )
            .expect("history writes");
        }
        let entries = load_history_in(&path);
        assert_eq!(entries.len(), HISTORY_LIMIT);
        assert_eq!(entries[0].name, "App 3");
        std::fs::remove_dir_all(dir).expect("temp dir cleans up");
    }
}
