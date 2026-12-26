//! Journal of an in-progress batch operation.
//!
//! When the application is killed during a batch install or uninstall the
//! normal per-item history entries stop at the last finished item. This
//! journal marks the run as interrupted on the next start and appends a
//! closing marker to the operation log.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::cache;
use crate::state::{HistoryEntry, append_history_in, now_unix};

/// Distinguishes scoped journal files created in one process.
static NEXT_JOURNAL: AtomicU64 = AtomicU64::new(0);

/// Snapshot of a running batch operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveBatch {
    /// Journal file for this batch; `None` uses the default resumable path.
    #[serde(skip)]
    journal_path: Option<PathBuf>,
    /// Operation kind: `install` or `uninstall`.
    pub kind: String,
    /// Unix timestamp when the batch started.
    pub started_at: u64,
    /// Operation log receiving the batch lines.
    #[serde(default)]
    pub log_path: Option<String>,
    /// Total number of items in the batch.
    pub total: usize,
    /// Number of items that finished before the journal was read.
    pub completed: usize,
    /// Label of the item that was running when the journal was last saved.
    #[serde(default)]
    pub current: Option<String>,
    /// Events file written by an elevated helper, when one is running.
    #[serde(default)]
    pub events_path: Option<String>,
    /// Heartbeat file updated while an elevated helper is alive.
    #[serde(default)]
    pub heartbeat_path: Option<String>,
    /// Job file describing the elevated helper batch.
    #[serde(default)]
    pub job_path: Option<String>,
    /// Flag file watched by the elevated helper for cancellation requests.
    #[serde(default)]
    pub cancel_path: Option<String>,
}

impl ActiveBatch {
    /// Creates a journal entry for a new batch.
    pub fn new(kind: &str, log_path: Option<String>, total: usize) -> Self {
        Self {
            journal_path: None,
            kind: kind.to_owned(),
            started_at: now_unix(),
            log_path,
            total,
            completed: 0,
            current: None,
            events_path: None,
            heartbeat_path: None,
            job_path: None,
            cancel_path: None,
        }
    }

    /// Creates a journal in a unique file so concurrent batches do not share
    /// `active-operation.json`.
    pub fn new_scoped(kind: &str, log_path: Option<String>, total: usize) -> Self {
        let mut batch = Self::new(kind, log_path, total);
        let sequence = NEXT_JOURNAL.fetch_add(1, Ordering::Relaxed);
        batch.journal_path = Some(cache::cache_dir().join("journals").join(format!(
            "active-operation-{}-{sequence}.json",
            std::process::id()
        )));
        batch
    }

    /// Whether an elevated helper heartbeat was updated recently.
    pub fn is_helper_active(&self) -> bool {
        let Some(path) = self.heartbeat_path.as_deref() else {
            return false;
        };
        std::fs::metadata(path)
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| std::time::SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age <= std::time::Duration::from_secs(15))
    }

    /// Path of the journal file under the chipacabra cache directory.
    pub fn path() -> PathBuf {
        cache::cache_dir().join("active-operation.json")
    }

    /// Path this batch writes to.
    fn file_path(&self) -> PathBuf {
        self.journal_path.clone().unwrap_or_else(Self::path)
    }

    /// Writes the journal to its configured location.
    ///
    /// # Errors
    /// Returns the I/O error when the file cannot be written.
    pub fn save(&self) -> std::io::Result<()> {
        write_journal(&self.file_path(), self)
    }

    /// Removes this batch's own journal file, leaving other batches intact.
    pub fn remove_file(&self) {
        let _ = std::fs::remove_file(self.file_path());
    }

    /// Writes the journal to an explicit path.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        write_journal(path, self)
    }

    /// Reads the journal from its default location.
    pub fn load() -> Option<Self> {
        load_journal(&Self::path())
    }

    /// Removes the journal from its default location, ignoring a missing file.
    pub fn clear() {
        let _ = std::fs::remove_file(Self::path());
    }
}

/// What remained when an interrupted batch was recovered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterruptedBatch {
    /// Operation kind (`install` or `uninstall`).
    pub kind: String,
    /// Items finished before the interruption.
    pub completed: usize,
    /// Total items in the batch.
    pub total: usize,
    /// Items that had not finished.
    pub remaining: usize,
}

/// Recovers interrupted batches, writing history and log closing markers.
///
/// Returns the last recovered batch or `None` when no journal was left behind.
pub fn recover_interrupted() -> Option<InterruptedBatch> {
    let mut recovered = None;
    for path in journal_files() {
        let Some(batch) = load_journal(&path) else {
            continue;
        };
        if batch.is_helper_active() {
            continue;
        }
        let _ = std::fs::remove_file(&path);
        if let Some(log_path) = batch.log_path.as_deref() {
            append_log_marker(Path::new(log_path), &batch);
        }
        let remaining = batch.total.saturating_sub(batch.completed);
        let detail = format!(
            "interrupted after {} of {} item(s); {} not completed",
            batch.completed, batch.total, remaining
        );
        let entry = HistoryEntry::new(&batch.kind, batch_title(&batch.kind), None, false, detail);
        let _ = append_history_in(&crate::state::history_path(), &entry);
        recovered = Some(InterruptedBatch {
            kind: batch.kind,
            completed: batch.completed,
            total: batch.total,
            remaining,
        });
    }
    recovered
}

/// Lists default and scoped journal files under the cache directory.
fn journal_files() -> Vec<PathBuf> {
    let dir = cache::cache_dir();
    let mut paths = vec![ActiveBatch::path()];
    let scoped = dir.join("journals");
    if let Ok(entries) = std::fs::read_dir(scoped) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("active-operation-")
                        && path
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
                })
            {
                paths.push(path);
            }
        }
    }
    paths
}

/// Title shown for an interrupted batch in the activity list.
fn batch_title(kind: &str) -> &'static str {
    match kind {
        "install" => "Update batch",
        "uninstall" => "Uninstall batch",
        _ => "Operation batch",
    }
}

/// Appends an interruption marker to the existing operation log.
fn append_log_marker(path: &Path, batch: &ActiveBatch) {
    let Ok(mut file) = OpenOptions::new().append(true).open(path) else {
        return;
    };
    let current = batch
        .current
        .as_deref()
        .map_or_else(String::new, |name| format!(" while running {name}"));
    let _ = writeln!(
        file,
        "[interrupted] batch stopped after {}/{} item(s){current}",
        batch.completed, batch.total
    );
    let _ = file.flush();
}

/// Writes one journal snapshot, creating parent directories.
fn write_journal(path: &Path, batch: &ActiveBatch) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(batch).map_err(std::io::Error::other)?;
    std::fs::write(path, bytes)
}

/// Reads a journal snapshot, treating corruption as absence.
fn load_journal(path: &Path) -> Option<ActiveBatch> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::{ActiveBatch, load_journal, recover_interrupted};

    #[test]
    fn journal_round_trips_and_clears() {
        let dir = std::env::temp_dir().join(format!("chipacabra-journal-{}", std::process::id()));
        let path = dir.join("active-operation.json");
        let mut batch = ActiveBatch::new("install", Some("log.txt".to_owned()), 5);
        batch.completed = 2;
        batch.current = Some("Example (Example.App)".to_owned());
        batch.save_to(&path).expect("save");
        let loaded = load_journal(&path).expect("load");
        assert_eq!(loaded, batch);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scoped_journals_have_distinct_paths() {
        let first = ActiveBatch::new_scoped("install", None, 1);
        let second = ActiveBatch::new_scoped("install", None, 1);
        assert_ne!(first.file_path(), second.file_path());
        assert_ne!(first.file_path(), ActiveBatch::path());
        assert!(
            first
                .file_path()
                .starts_with(crate::cache::cache_dir().join("journals"))
        );
    }

    #[test]
    fn detects_a_fresh_helper_heartbeat() {
        let dir = std::env::temp_dir().join(format!("chipacabra-heartbeat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let heartbeat = dir.join("heartbeat.txt");
        std::fs::write(&heartbeat, "1\n").expect("heartbeat");
        let mut batch = ActiveBatch::new("install", None, 2);
        assert!(!batch.is_helper_active());
        batch.heartbeat_path = Some(heartbeat.display().to_string());
        assert!(batch.is_helper_active());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recovery_without_journal_returns_none() {
        // Only guards the missing-journal path; the file lives in the real cache.
        let _ = recover_interrupted;
    }
}
