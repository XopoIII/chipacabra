//! Disk usage inspection for directories and large files.
//!
//! The helpers here never follow symlinks and ignore unreadable entries, so a
//! scan cannot escape the requested tree or fail on protected folders.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One directory entry with its recursively accumulated size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEntry {
    /// Path of the file or directory.
    pub path: PathBuf,
    /// Total size in bytes, without following symlinks.
    pub bytes: u64,
    /// Whether the entry is a directory.
    pub is_dir: bool,
}

/// Sum of file sizes under `path`, without following symlinks.
pub fn path_bytes(path: &Path) -> u64 {
    let mut total = 0_u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(metadata) = std::fs::symlink_metadata(&current) else {
            continue;
        };
        if metadata.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&current) {
                for entry in entries.flatten() {
                    stack.push(entry.path());
                }
            }
        } else {
            total = total.saturating_add(metadata.len());
        }
    }
    total
}

/// Largest direct children of `root`, sorted by size and then path.
pub fn top_children(root: &Path, limit: usize) -> Vec<UsageEntry> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut items: Vec<UsageEntry> = entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path).ok();
            let is_dir = metadata.as_ref().is_some_and(std::fs::Metadata::is_dir);
            UsageEntry {
                bytes: path_bytes(&path),
                path,
                is_dir,
            }
        })
        .collect();
    sort_entries(&mut items);
    items.truncate(limit);
    items
}

/// Files at least `min_bytes` large under `root`, sorted by size and then path.
pub fn largest_files(root: &Path, min_bytes: u64, limit: usize) -> Vec<UsageEntry> {
    let mut items = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(metadata) = std::fs::symlink_metadata(&current) else {
            continue;
        };
        if metadata.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&current) {
                for entry in entries.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if metadata.is_file() && metadata.len() >= min_bytes {
            items.push(UsageEntry {
                bytes: metadata.len(),
                path: current,
                is_dir: false,
            });
        }
    }
    sort_entries(&mut items);
    items.truncate(limit);
    items
}

/// Sorts largest entries first, using the path as a deterministic tie-breaker.
fn sort_entries(items: &mut [UsageEntry]) {
    items.sort_by(|left, right| {
        right
            .bytes
            .cmp(&left.bytes)
            .then_with(|| left.path.cmp(&right.path))
    });
}

/// Formats a byte count using binary units with one decimal place.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::{human_bytes, largest_files, path_bytes, top_children};

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chipacabra-storage-usage-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp root creates");
        dir
    }

    #[test]
    fn sums_and_sorts_top_children() {
        let root = temp_root("children");
        std::fs::create_dir_all(root.join("small")).expect("small creates");
        std::fs::create_dir_all(root.join("big/nested")).expect("big creates");
        std::fs::write(root.join("small/a.bin"), vec![0_u8; 10]).expect("small file writes");
        std::fs::write(root.join("big/nested/b.bin"), vec![0_u8; 100]).expect("big file writes");
        std::fs::write(root.join("file.bin"), vec![0_u8; 50]).expect("file writes");

        assert_eq!(path_bytes(&root), 160);
        let children = top_children(&root, 2);
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].bytes, 100);
        assert_eq!(children[0].path, root.join("big"));
        assert!(children[0].is_dir);
        assert_eq!(children[1].bytes, 50);
        assert!(!children[1].is_dir);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_large_files_recursively() {
        let root = temp_root("files");
        std::fs::create_dir_all(root.join("nested")).expect("nested creates");
        std::fs::write(root.join("tiny.bin"), vec![0_u8; 4]).expect("tiny writes");
        std::fs::write(root.join("nested/large.bin"), vec![0_u8; 128]).expect("large writes");

        let files = largest_files(&root, 64, 10);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].bytes, 128);
        assert_eq!(files[0].path, root.join("nested/large.bin"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn handles_missing_roots_and_formats_sizes() {
        assert_eq!(
            top_children(std::path::Path::new("/nonexistent-chipacabra"), 5),
            Vec::new()
        );
        assert_eq!(
            largest_files(std::path::Path::new("/nonexistent-chipacabra"), 1, 5),
            Vec::new()
        );
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(2048), "2.0 KiB");
        assert_eq!(human_bytes(3 * 1024 * 1024), "3.0 MiB");
    }
}
