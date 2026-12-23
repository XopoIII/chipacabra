//! Executing cleanup actions with progress and cancellation.

use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::providers::ProviderError;

use super::actions::path_size;
use super::{
    MAX_WARNINGS, MaintenanceAction, MaintenanceOutcome, MaintenanceProgress, find_action,
};

/// Running totals for a path action.
#[derive(Debug, Default)]
pub(super) struct RemovalStats {
    /// Removed files and directories.
    pub(super) removed: usize,
    /// Removed bytes.
    pub(super) freed: u64,
}

/// State shared while clearing paths with progress and cancellation.
pub(super) struct RemovalJob<'a> {
    pub(super) older_than: Option<Duration>,
    pub(super) stats: RemovalStats,
    pub(super) warnings: Vec<String>,
    pub(super) total: u64,
    pub(super) cancelled: bool,
    pub(super) provider: &'a str,
    pub(super) action_id: &'a str,
    pub(super) progress: &'a mut dyn FnMut(MaintenanceProgress),
}

impl RemovalJob<'_> {
    /// Emits one progress update.
    fn emit(&mut self, current: Option<String>) {
        (self.progress)(MaintenanceProgress {
            provider: self.provider.to_owned(),
            action_id: self.action_id.to_owned(),
            current,
            done: self.stats.removed as u64,
            total: Some(self.total),
            bytes: self.stats.freed,
        });
    }

    /// Adds a bounded warning message.
    fn warn(&mut self, message: String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(message);
        }
    }

    /// Deletes the contents of `path` (or the file itself).
    pub(super) fn clear(&mut self, path: &Path) {
        if self.cancelled || crate::cancel::is_requested() {
            self.cancelled = true;
            return;
        }
        let Ok(metadata) = std::fs::symlink_metadata(path) else {
            return;
        };
        if metadata.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else {
                self.warn(format!("cannot read {}", path.display()));
                return;
            };
            for entry in entries.flatten() {
                if self.cancelled {
                    return;
                }
                self.clear(&entry.path());
            }
            if self.older_than.is_none()
                && !self.cancelled
                && let Err(error) = std::fs::remove_dir(path)
            {
                self.warn(format!("cannot remove {}: {error}", path.display()));
            }
            return;
        }
        if let Some(threshold) = self.older_than {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| SystemTime::now().duration_since(time).ok());
            if modified.is_none_or(|age| age < threshold) {
                return;
            }
        }
        if let Err(error) = std::fs::remove_file(path) {
            self.warn(format!("cannot remove {}: {error}", path.display()));
            return;
        }
        self.stats.removed = self.stats.removed.saturating_add(1);
        self.stats.freed = self.stats.freed.saturating_add(metadata.len());
        self.emit(Some(path.display().to_string()));
    }
}

/// Counts removable files without deleting anything.
fn count_removable(path: &Path, older_than: Option<Duration>) -> Result<u64, ProviderError> {
    if crate::cancel::is_requested() {
        return Err(ProviderError::Cancelled);
    }
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return Ok(0);
    };
    if metadata.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            return Ok(0);
        };
        let mut total = 0_u64;
        for entry in entries.flatten() {
            total = total.saturating_add(count_removable(&entry.path(), older_than)?);
        }
        return Ok(total);
    }
    if let Some(threshold) = older_than {
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| SystemTime::now().duration_since(time).ok());
        if modified.is_none_or(|age| age < threshold) {
            return Ok(0);
        }
    }
    Ok(1)
}

/// Runs one maintenance action without progress reporting.
///
/// # Errors
/// Returns [`ProviderError`] when the action is unknown, unavailable or its
/// cleanup command fails.
pub fn run(provider: &str, action_id: &str) -> Result<MaintenanceOutcome, ProviderError> {
    run_with_progress(provider, action_id, |_| {})
}

/// Runs one maintenance action, reporting progress and honoring cancellation.
///
/// # Errors
/// Returns [`ProviderError`] when the action is unknown, unavailable or its
/// cleanup command fails.
pub fn run_with_progress<F>(
    provider: &str,
    action_id: &str,
    progress: F,
) -> Result<MaintenanceOutcome, ProviderError>
where
    F: FnMut(MaintenanceProgress),
{
    run_selected_with_progress(provider, action_id, None, progress)
}

/// Runs one maintenance action or only one of its paths.
///
/// When `selected_path` is set, the path must belong to the action's current
/// path list and command-based actions cannot be narrowed to one path.
///
/// # Errors
/// Returns [`ProviderError`] when the action or path is unknown, unavailable
/// or its cleanup command fails.
pub fn run_selected_with_progress<F>(
    provider: &str,
    action_id: &str,
    selected_path: Option<&str>,
    mut progress: F,
) -> Result<MaintenanceOutcome, ProviderError>
where
    F: FnMut(MaintenanceProgress),
{
    let provider = provider.trim().to_ascii_lowercase();
    let action = find_action(&provider, action_id).ok_or_else(|| {
        ProviderError::Unavailable(format!("unknown maintenance action {provider}/{action_id}"))
    })?;
    let action = select_path(action, selected_path)?;
    if let Some(command) = action.command.clone() {
        super::commands::run_command_action(&action, &command, &mut progress)
    } else {
        run_path_action(&action, &mut progress)
    }
}

/// Narrows a path action to one of its listed paths.
pub(super) fn select_path(
    action: MaintenanceAction,
    selected_path: Option<&str>,
) -> Result<MaintenanceAction, ProviderError> {
    let Some(selected_path) = selected_path else {
        return Ok(action);
    };
    if action.command.is_some() {
        return Err(ProviderError::Unavailable(format!(
            "{} is a command action and cannot clean a single path",
            action.id
        )));
    }
    if !action.paths.iter().any(|path| path == selected_path) {
        return Err(ProviderError::Unavailable(format!(
            "path is not part of maintenance action {}",
            action.id
        )));
    }
    let mut narrowed = action;
    narrowed.paths = vec![selected_path.to_owned()];
    narrowed
        .path_details
        .retain(|detail| detail.path == selected_path);
    narrowed.size_bytes = narrowed
        .path_details
        .first()
        .map(|detail| detail.size_bytes);
    Ok(narrowed)
}

/// Executes a path-clearing action.
fn run_path_action(
    action: &MaintenanceAction,
    progress: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, ProviderError> {
    let older_than = older_than_for(&action.id);
    if action.requires_admin {
        return run_admin_path_action(action, older_than, progress);
    }
    let mut total = 0_u64;
    for path in &action.paths {
        match count_removable(Path::new(path), older_than) {
            Ok(count) => total = total.saturating_add(count),
            Err(ProviderError::Cancelled) => {
                return Ok(MaintenanceOutcome {
                    provider: action.provider.clone(),
                    action_id: action.id.clone(),
                    removed_items: 0,
                    freed_bytes: Some(0),
                    output: None,
                    warnings: vec!["cleanup stopped by user".to_owned()],
                    cancelled: true,
                });
            }
            Err(error) => return Err(error),
        }
    }
    let mut job = RemovalJob {
        older_than,
        stats: RemovalStats::default(),
        warnings: Vec::new(),
        total,
        cancelled: false,
        provider: &action.provider,
        action_id: &action.id,
        progress,
    };
    job.emit(None);
    for path in &action.paths {
        if job.cancelled || crate::cancel::is_requested() {
            job.cancelled = true;
            break;
        }
        job.clear(Path::new(path));
    }
    if job.cancelled {
        job.warn("cleanup stopped by user".to_owned());
    }
    job.emit(None);
    Ok(MaintenanceOutcome {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        removed_items: job.stats.removed,
        freed_bytes: Some(job.stats.freed),
        output: None,
        warnings: job.warnings,
        cancelled: job.cancelled,
    })
}

/// Age threshold for log and temporary-file cleanup actions.
pub(super) fn older_than_for(action_id: &str) -> Option<Duration> {
    match action_id {
        "chipacabra.logs" | "storage.temp" | "storage.user-logs" => Some(Duration::from_hours(168)),
        _ => None,
    }
}

/// Executes a path-clearing action that needs administrator authorisation.
fn run_admin_path_action(
    action: &MaintenanceAction,
    older_than: Option<Duration>,
    progress: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, ProviderError> {
    if crate::cancel::is_requested() {
        return Ok(MaintenanceOutcome {
            provider: action.provider.clone(),
            action_id: action.id.clone(),
            removed_items: 0,
            freed_bytes: Some(0),
            output: None,
            warnings: vec!["cleanup stopped by user".to_owned()],
            cancelled: true,
        });
    }
    let mut total = 0_u64;
    let mut before = 0_u64;
    for path in &action.paths {
        let path = Path::new(path);
        if older_than.is_none() {
            before = before.saturating_add(path_size(path));
        }
        total = total.saturating_add(count_removable(path, older_than)?);
    }
    progress(MaintenanceProgress {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        current: Some("requesting administrator authorisation".to_owned()),
        done: 0,
        total: Some(total),
        bytes: 0,
    });
    super::elevated::remove_paths(&action.paths)?;
    let after: u64 = action
        .paths
        .iter()
        .map(|path| path_size(Path::new(path)))
        .fold(0_u64, u64::saturating_add);
    let freed = if older_than.is_some() {
        0
    } else {
        before.saturating_sub(after)
    };
    Ok(MaintenanceOutcome {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        removed_items: usize::try_from(total).unwrap_or(usize::MAX),
        freed_bytes: Some(freed),
        output: None,
        warnings: Vec::new(),
        cancelled: false,
    })
}
