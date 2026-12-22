//! Quarantine for removed files and registry exports, with undo support.
//!
//! Every cleanup operation writes a small manifest under
//! `<cache>/chipacabra/quarantine/<op-id>/` and moves deleted files there
//! instead of unlinking them immediately. `cpc undo` restores the latest (or a
//! named) operation.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::cache;
use crate::state::now_unix;

/// Default retention for quarantined items.
const MAX_AGE: Duration = Duration::from_hours(7 * 24);

/// Default total size cap for the quarantine directory.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

/// One quarantined item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Item {
    /// A file or directory moved into the operation folder.
    File {
        /// Where the item was before removal.
        original: PathBuf,
        /// File name inside the operation folder.
        stored: String,
    },
    /// An exported registry key (`.reg` file) for a deleted registry entry.
    Registry {
        /// Registry key path.
        key: String,
        /// Exported file name inside the operation folder.
        stored: String,
    },
}

/// Manifest of one cleanup operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Operation identifier (also its folder name).
    pub id: String,
    /// Unix timestamp when the operation started.
    pub created_at: u64,
    /// What the operation removed (application or item name).
    pub label: String,
    /// Quarantined items.
    pub items: Vec<Item>,
}

/// Result of restoring one quarantined operation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    /// Identifier of the restored operation.
    pub id: String,
    /// Files and directories put back.
    pub restored_paths: Vec<PathBuf>,
    /// Registry keys imported back.
    pub restored_registry_keys: Vec<String>,
    /// Items that could not be restored.
    pub warnings: Vec<String>,
}

/// Root directory of the quarantine store.
pub fn root() -> PathBuf {
    cache::cache_dir().join("quarantine")
}

/// A single cleanup operation writing into the quarantine store.
#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    manifest: Manifest,
    counter: usize,
}

impl Session {
    /// Starts a quarantine operation under the default root.
    ///
    /// # Errors
    /// Returns the I/O error when the operation directory cannot be created.
    pub fn new(label: &str) -> std::io::Result<Self> {
        Self::new_in(&root(), label)
    }

    /// Starts a quarantine operation under an explicit root.
    ///
    /// # Errors
    /// Returns the I/O error when the operation directory cannot be created.
    pub fn new_in(root: &Path, label: &str) -> std::io::Result<Self> {
        prune_in(root, MAX_AGE, MAX_BYTES);
        let id = format!(
            "{}-{}",
            now_unix(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.subsec_nanos())
        );
        let root = root.to_path_buf();
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            root,
            manifest: Manifest {
                id,
                created_at: now_unix(),
                label: label.to_owned(),
                items: Vec::new(),
            },
            counter: 0,
        })
    }

    /// Moves a file or directory into quarantine.
    ///
    /// # Errors
    /// Returns an I/O error when neither rename nor copy-and-remove works.
    /// The original remains in place on error.
    pub fn quarantine_path(&mut self, path: &Path) -> std::io::Result<()> {
        let stored = format!("file-{}", self.counter);
        self.counter += 1;
        let destination = self.root.join(&self.manifest.id).join(&stored);
        move_path(path, &destination)?;
        self.manifest.items.push(Item::File {
            original: path.to_path_buf(),
            stored,
        });
        Ok(())
    }

    /// Path where a registry key should be exported before deletion, and the
    /// stored name to pass to [`Session::record_registry`].
    pub fn registry_export_path(&mut self) -> (PathBuf, String) {
        let stored = format!("registry-{}.reg", self.counter);
        self.counter += 1;
        let path = self.root.join(&self.manifest.id).join(&stored);
        (path, stored)
    }

    /// Records a successful registry export after it was written to disk.
    pub fn record_registry(&mut self, key: &str, stored: String) {
        self.manifest.items.push(Item::Registry {
            key: key.to_owned(),
            stored,
        });
    }

    /// Finishes the operation and returns its id, or `None` when nothing was
    /// quarantined (the empty directory is removed).
    ///
    /// # Errors
    /// Returns the I/O error when the manifest cannot be written.
    pub fn finish(self) -> std::io::Result<Option<String>> {
        let dir = self.root.join(&self.manifest.id);
        if self.manifest.items.is_empty() {
            let _ = std::fs::remove_dir_all(&dir);
            return Ok(None);
        }
        let bytes = serde_json::to_vec_pretty(&self.manifest).map_err(std::io::Error::other)?;
        std::fs::write(dir.join("manifest.json"), bytes)?;
        Ok(Some(self.manifest.id))
    }
}

/// Lists all valid manifests, oldest first.
pub fn list() -> Vec<Manifest> {
    list_in(&root())
}

/// Lists manifests under an explicit root.
pub fn list_in(root: &Path) -> Vec<Manifest> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut manifests: Vec<Manifest> = entries
        .flatten()
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path().join("manifest.json")).ok()?;
            serde_json::from_str(&text).ok()
        })
        .collect();
    manifests.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.id.cmp(&right.id))
    });
    manifests
}

/// Restores the newest operation, or the one with `id`.
///
/// # Errors
/// Returns a message when there is nothing to undo or the manifest is invalid.
pub fn undo(id: Option<&str>) -> Result<UndoReport, String> {
    undo_in(&root(), id)
}

/// Restores a quarantined operation under an explicit root.
pub fn undo_in(root: &Path, id: Option<&str>) -> Result<UndoReport, String> {
    let manifests = list_in(root);
    let manifest = match id {
        Some(id) => manifests
            .into_iter()
            .find(|manifest| manifest.id == id)
            .ok_or_else(|| format!("quarantine operation {id} was not found"))?,
        None => manifests
            .into_iter()
            .last()
            .ok_or_else(|| "nothing to undo".to_owned())?,
    };
    let dir = root.join(&manifest.id);
    let mut report = UndoReport {
        id: manifest.id.clone(),
        ..UndoReport::default()
    };
    for item in &manifest.items {
        match item {
            Item::File { original, stored } => {
                let stored_path = dir.join(stored);
                if !stored_path.exists() {
                    report.warnings.push(format!(
                        "quarantined file for {} is missing",
                        original.display()
                    ));
                    continue;
                }
                if let Some(parent) = original.parent()
                    && let Err(error) = std::fs::create_dir_all(parent)
                {
                    report
                        .warnings
                        .push(format!("cannot create {}: {error}", parent.display()));
                    continue;
                }
                match move_path(&stored_path, original) {
                    Ok(()) => report.restored_paths.push(original.clone()),
                    Err(error) => report
                        .warnings
                        .push(format!("cannot restore {}: {error}", original.display())),
                }
            }
            Item::Registry { key, stored } => {
                let stored_path = dir.join(stored);
                restore_registry(key, &stored_path, &mut report);
            }
        }
    }
    if report.warnings.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    Ok(report)
}

/// Imports one exported registry key back on Windows.
#[cfg(windows)]
fn restore_registry(key: &str, export: &Path, report: &mut UndoReport) {
    if !export.exists() {
        report
            .warnings
            .push(format!("registry export for {key} is missing"));
        return;
    }
    match crate::providers::process::run_command(
        "reg",
        &["import", &export.to_string_lossy()],
        Duration::from_secs(30),
    ) {
        Ok(output) if output.status.success() => report.restored_registry_keys.push(key.to_owned()),
        Ok(output) => report.warnings.push(format!(
            "cannot import registry key {key}: {}",
            crate::text::decode_console(&output.stderr).trim()
        )),
        Err(error) => report
            .warnings
            .push(format!("cannot import registry key {key}: {error}")),
    }
}

/// Registry restore is a no-op outside Windows.
#[cfg(not(windows))]
fn restore_registry(key: &str, _export: &Path, report: &mut UndoReport) {
    report.warnings.push(format!(
        "cannot restore registry key {key} on this platform"
    ));
}

/// Removes quarantined operations older than `max_age` or beyond `max_bytes`,
/// deleting the oldest first.
pub fn prune(max_age: Duration, max_bytes: u64) {
    prune_in(&root(), max_age, max_bytes);
}

/// Prunes the default quarantine store using the built-in age and size limits.
pub fn prune_defaults() {
    prune_in(&root(), MAX_AGE, MAX_BYTES);
}

/// Prunes an explicit quarantine root.
fn prune_in(root: &Path, max_age: Duration, max_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let now = now_unix();
    let age_secs = max_age.as_secs();
    let mut dirs: Vec<(u64, u64, PathBuf)> = entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let created = entry
                .metadata()
                .ok()
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_secs());
            let size = dir_size(&path);
            (created, size, path)
        })
        .collect();
    dirs.sort_by_key(|(created, _, _)| *created);
    let mut total: u64 = dirs.iter().map(|(_, size, _)| *size).sum();
    for (created, size, path) in dirs {
        let expired = now.saturating_sub(created) > age_secs;
        if (expired || total > max_bytes) && std::fs::remove_dir_all(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// Sum of file sizes under a directory.
fn dir_size(path: &Path) -> u64 {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|entry| dir_size(&entry.path())).sum()
}

/// Moves a file or directory, falling back to copy-and-remove across volumes.
fn move_path(source: &Path, destination: &Path) -> std::io::Result<()> {
    match std::fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            if let Err(copy_error) = copy_recursive(source, destination) {
                let _ = remove_partial(destination);
                return Err(std::io::Error::new(
                    copy_error.kind(),
                    format!("rename failed ({rename_error}); copy failed ({copy_error})"),
                ));
            }
            if let Err(remove_error) = remove_recursive(source) {
                let _ = remove_partial(destination);
                return Err(remove_error);
            }
            Ok(())
        }
    }
}

/// Copies a file or directory tree. Symlinks are skipped.
fn copy_recursive(source: &Path, destination: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "symlinks cannot be copied to quarantine",
        ));
    }
    if metadata.is_dir() {
        std::fs::create_dir_all(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            let name: OsString = entry.file_name();
            copy_recursive(&entry.path(), &destination.join(name))?;
        }
        Ok(())
    } else {
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(source, destination)?;
        Ok(())
    }
}

/// Removes a partially copied destination.
fn remove_partial(path: &Path) -> std::io::Result<()> {
    if path.symlink_metadata().is_err() {
        return Ok(());
    }
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Removes the original after a successful copy.
fn remove_recursive(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Session, list_in, undo_in};

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chipacabra-quarantine-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp root creates");
        dir
    }

    #[test]
    fn quarantines_and_restores_files_and_directories() {
        let root = temp_root("roundtrip");
        let work = temp_root("work");
        let file = work.join("notes.txt");
        let folder = work.join("cache");
        std::fs::write(&file, b"hello").expect("file writes");
        std::fs::create_dir_all(folder.join("nested")).expect("dir creates");
        std::fs::write(folder.join("nested/data.bin"), b"123").expect("nested writes");

        let mut session = Session::new_in(&root, "Test App").expect("session creates");
        session.quarantine_path(&file).expect("file quarantines");
        session
            .quarantine_path(&folder)
            .expect("folder quarantines");
        let id = session
            .finish()
            .expect("session finishes")
            .expect("has items");
        assert!(!file.exists());
        assert!(!folder.exists());
        let manifests = list_in(&root);
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].items.len(), 2);
        assert!(matches!(manifests[0].items[0], Item::File { .. }));

        let report = undo_in(&root, None).expect("undo works");
        assert_eq!(report.id, id);
        assert_eq!(report.restored_paths.len(), 2);
        assert_eq!(report.warnings, Vec::<String>::new());
        assert_eq!(std::fs::read(&file).expect("file reads"), b"hello");
        assert_eq!(
            std::fs::read(folder.join("nested/data.bin")).expect("nested reads"),
            b"123"
        );
        assert_eq!(list_in(&root).len(), 0);

        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(work);
    }

    #[test]
    fn undo_without_operations_reports_nothing_to_do() {
        let root = temp_root("empty");
        let error = undo_in(&root, Some("missing")).expect_err("nothing to undo");
        assert!(error.contains("not found"));
        let error = undo_in(&root, None).expect_err("nothing to undo");
        assert!(error.contains("nothing to undo"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn empty_session_leaves_no_manifest() {
        let root = temp_root("empty-session");
        let session = Session::new_in(&root, "Nothing").expect("session creates");
        assert_eq!(session.finish().expect("finish"), None);
        assert_eq!(list_in(&root).len(), 0);
        let _ = std::fs::remove_dir_all(root);
    }
}
