//! Conservative content assessment for review-only orphaned data.
//!
//! A folder named like a bundle identifier can still contain user documents,
//! databases, keys or nested executables. Such items are marked [`Risky`] so
//! mass cleanup never selects them by default.
//!
//! [`Risky`]: super::LeftoverRisk::Risky

use std::path::Path;

/// Maximum number of filesystem entries visited per orphan folder.
const MAX_ENTRIES: usize = 2_000;

/// Maximum directory depth visited below the orphan folder.
const MAX_DEPTH: usize = 4;

/// Extensions that usually indicate user-created documents or state.
const DOCUMENT_EXTENSIONS: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "odt", "ods", "odp", "rtf", "md", "txt",
    "csv", "pages", "numbers", "key", "epub", "psd", "sketch", "fig", "kdbx", "sqlite", "sqlite3",
    "db", "realm", "pem", "keychain",
];

/// Extensions that indicate runnable nested content.
const EXECUTABLE_EXTENSIONS: &[&str] = &["app", "exe", "msi", "pkg", "dmg", "so", "dylib", "dll"];

/// Summary of risky content found in one orphan directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OrphanAssessment {
    /// Document-like or database/key files found.
    pub(crate) documents: usize,
    /// Nested applications, binaries or libraries found.
    pub(crate) executables: usize,
    /// First matching entry name, for display only.
    pub(crate) sample: Option<String>,
}

impl OrphanAssessment {
    /// Whether the directory should be marked [`super::LeftoverRisk::Risky`].
    pub(crate) fn is_risky(&self) -> bool {
        self.documents > 0 || self.executables > 0
    }

    /// Total number of matching entries.
    #[cfg(any(target_os = "macos", windows))]
    pub(crate) fn total(&self) -> usize {
        self.documents + self.executables
    }
}

/// Inspects an orphan directory with bounded recursion and without following
/// symlinks. Missing or unreadable directories produce an empty assessment.
pub(crate) fn assess_orphan_dir(path: &Path) -> OrphanAssessment {
    let mut assessment = OrphanAssessment::default();
    let mut visited = 0usize;
    walk(path, 0, &mut visited, &mut assessment);
    assessment
}

/// Recursively counts risky entries up to the configured limits.
fn walk(path: &Path, depth: usize, visited: &mut usize, assessment: &mut OrphanAssessment) {
    if *visited >= MAX_ENTRIES || depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for entry in paths {
        if *visited >= MAX_ENTRIES {
            return;
        }
        *visited += 1;
        let Ok(metadata) = std::fs::symlink_metadata(&entry) else {
            continue;
        };
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            continue;
        }
        let name = entry
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if file_type.is_dir() {
            let is_app = entry
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
            if is_app {
                assessment.executables += 1;
                assessment.sample.get_or_insert_with(|| name.to_owned());
            } else {
                walk(&entry, depth + 1, visited, assessment);
            }
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let extension = entry
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        let Some(extension) = extension else {
            continue;
        };
        if DOCUMENT_EXTENSIONS.contains(&extension.as_str()) {
            assessment.documents += 1;
            assessment.sample.get_or_insert_with(|| name.to_owned());
        } else if EXECUTABLE_EXTENSIONS.contains(&extension.as_str()) {
            assessment.executables += 1;
            assessment.sample.get_or_insert_with(|| name.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::assess_orphan_dir;
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chipacabra-assess-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent creates");
        }
        std::fs::write(path, text).expect("file writes");
    }

    #[test]
    fn empty_and_cache_like_dirs_are_not_risky() {
        let root = temp_dir("cache");
        write(&root.join("Cache").join("data.bin"), "cache");
        let assessment = assess_orphan_dir(&root);
        assert!(!assessment.is_risky());
        std::fs::remove_dir_all(root).expect("temp cleans");
    }

    #[test]
    fn document_files_mark_the_dir_as_risky() {
        let root = temp_dir("docs");
        write(&root.join("notes.docx"), "doc");
        let assessment = assess_orphan_dir(&root);
        assert!(assessment.is_risky());
        assert_eq!(assessment.documents, 1);
        assert_eq!(assessment.sample.as_deref(), Some("notes.docx"));
        std::fs::remove_dir_all(root).expect("temp cleans");
    }

    #[test]
    fn databases_and_nested_apps_are_risky() {
        let root = temp_dir("db");
        write(&root.join("state.sqlite3"), "db");
        std::fs::create_dir_all(root.join("Nested.app")).expect("app dir creates");
        let assessment = assess_orphan_dir(&root);
        assert!(assessment.is_risky());
        assert_eq!(assessment.documents, 1);
        assert_eq!(assessment.executables, 1);
        assert_eq!(assessment.sample.as_deref(), Some("Nested.app"));
        std::fs::remove_dir_all(root).expect("temp cleans");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_entries_are_ignored() {
        use std::os::unix::fs::symlink;
        let root = temp_dir("symlink");
        let outside = temp_dir("outside");
        write(&outside.join("secret.docx"), "doc");
        symlink(&outside, root.join("link")).expect("symlink creates");
        let assessment = assess_orphan_dir(&root);
        assert!(!assessment.is_risky());
        std::fs::remove_dir_all(root).expect("temp cleans");
        std::fs::remove_dir_all(outside).expect("outside cleans");
    }
}
