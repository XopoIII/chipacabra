//! Executing cleanup actions with progress and cancellation.

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

use crate::providers::ProviderError;
use crate::providers::process::{ProcessEvent, run_observed};

use super::actions::{gem_cleanup_requires_admin, path_size};
use super::output::{concise_failure_text, count_removed_lines, output_summary, truncate_tail};
use super::{
    COMMAND_TIMEOUT, MAX_WARNINGS, MaintenanceAction, MaintenanceOutcome, MaintenanceProgress,
    find_action,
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
    mut progress: F,
) -> Result<MaintenanceOutcome, ProviderError>
where
    F: FnMut(MaintenanceProgress),
{
    let provider = provider.trim().to_ascii_lowercase();
    let action = find_action(&provider, action_id).ok_or_else(|| {
        ProviderError::Unavailable(format!("unknown maintenance action {provider}/{action_id}"))
    })?;
    if let Some(command) = action.command.clone() {
        run_command_action(&action, &command, &mut progress)
    } else {
        run_path_action(&action, &mut progress)
    }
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

/// Builds a `Command` for a tool path, using `cmd /C` for Windows shims.
fn tool_command(program: &Path, args: &[&str]) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(program).args(args);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new(program);
        command.args(args);
        command
    }
}

/// Runs a prepared command while streaming each output line to `on_line`.
fn stream_command(
    command: Command,
    on_line: &mut dyn FnMut(&str),
) -> Result<Output, ProviderError> {
    let mut line_buffer = String::new();
    run_observed(command, COMMAND_TIMEOUT, |event| {
        if let ProcessEvent::Output { bytes } = event {
            let text = String::from_utf8_lossy(bytes);
            line_buffer.push_str(&text);
            while let Some(index) = line_buffer.find(['\n', '\r']) {
                let line = line_buffer[..index].trim().to_owned();
                line_buffer.drain(..=index);
                if !line.is_empty() {
                    on_line(&line);
                }
            }
            if line_buffer.len() > 8192 {
                on_line(line_buffer.trim());
                line_buffer.clear();
            }
        }
    })
}

/// Executes a package-manager cleanup command.
#[expect(
    clippy::too_many_lines,
    reason = "command actions share progress streaming and partial-success handling"
)]
fn run_command_action(
    action: &MaintenanceAction,
    command: &str,
    notify: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, ProviderError> {
    if action.provider == "wsl" {
        return super::wsl::run_command_action(action, notify);
    }
    let before: u64 = action
        .paths
        .iter()
        .map(|path| path_size(Path::new(path)))
        .fold(0_u64, u64::saturating_add);
    notify(MaintenanceProgress {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        current: Some(command.to_owned()),
        done: 0,
        total: None,
        bytes: 0,
    });
    let mut lines_seen = 0_u64;
    let mut on_line = |line: &str| {
        lines_seen = lines_seen.saturating_add(1);
        notify(MaintenanceProgress {
            provider: action.provider.clone(),
            action_id: action.id.clone(),
            current: Some(truncate_tail(line, 200)),
            done: lines_seen,
            total: None,
            bytes: 0,
        });
    };
    let result = match action.id.as_str() {
        "brew.cleanup" => {
            stream_command(brew_command(&["cleanup", "--prune=all"]), &mut on_line).map(Some)
        }
        "brew.autoremove" => stream_command(brew_command(&["autoremove"]), &mut on_line).map(Some),
        "npm.cache" => run_npm(["cache", "clean", "--force"], &mut on_line),
        "pip.cache" => crate::ecosystems::pip::run_pip(&["cache", "purge"], COMMAND_TIMEOUT),
        "gem.cleanup" => run_gem_cleanup(&mut on_line),
        _ => Ok(None),
    };
    let output = match result {
        Ok(Some(output)) => output,
        Ok(None) => {
            return Err(ProviderError::Unavailable(format!(
                "{command}: cleanup tool is not available"
            )));
        }
        Err(ProviderError::Cancelled) => {
            let after: u64 = action
                .paths
                .iter()
                .map(|path| path_size(Path::new(path)))
                .fold(0_u64, u64::saturating_add);
            return Ok(MaintenanceOutcome {
                provider: action.provider.clone(),
                action_id: action.id.clone(),
                removed_items: usize::try_from(lines_seen).unwrap_or(usize::MAX),
                freed_bytes: (!action.paths.is_empty()).then(|| before.saturating_sub(after)),
                output: None,
                warnings: vec!["cleanup stopped by user".to_owned()],
                cancelled: true,
            });
        }
        Err(error) => return Err(error),
    };
    let after: u64 = action
        .paths
        .iter()
        .map(|path| path_size(Path::new(path)))
        .fold(0_u64, u64::saturating_add);
    let freed_bytes = (!action.paths.is_empty()).then(|| before.saturating_sub(after));
    if !output.status.success() {
        let removed = count_removed_lines(&output);
        if action.provider == "brew" && removed > 0 {
            let warning = concise_failure_text(&output);
            return Ok(MaintenanceOutcome {
                provider: action.provider.clone(),
                action_id: action.id.clone(),
                removed_items: usize::try_from(removed).unwrap_or(usize::MAX),
                freed_bytes,
                output: Some(output_summary(&output)),
                warnings: vec![warning],
                cancelled: false,
            });
        }
        return Err(ProviderError::CommandFailed {
            program: command.to_owned(),
            status: output.status.to_string(),
            stderr: concise_failure_text(&output),
        });
    }
    let removed = count_removed_lines(&output);
    let mut warnings = Vec::new();
    let stderr = crate::text::decode_console(&output.stderr);
    let stderr = stderr.trim();
    if !stderr.is_empty() {
        warnings.push(truncate_tail(stderr, 800));
    }
    Ok(MaintenanceOutcome {
        provider: action.provider.clone(),
        action_id: action.id.clone(),
        removed_items: usize::try_from(removed).unwrap_or(usize::MAX),
        freed_bytes,
        output: Some(output_summary(&output)),
        warnings,
        cancelled: false,
    })
}

/// Builds a non-interactive Homebrew command.
fn brew_command(args: &[&str]) -> Command {
    let mut command = Command::new("brew");
    command.args(args);
    command
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("NONINTERACTIVE", "1");
    command
}

/// Runs `npm` from PATH with line streaming.
fn run_npm<const N: usize>(
    args: [&str; N],
    on_line: &mut dyn FnMut(&str),
) -> Result<Option<Output>, ProviderError> {
    let Some(program) = crate::ecosystems::command::find_program("npm") else {
        return Ok(None);
    };
    stream_command(tool_command(&program, &args), on_line).map(Some)
}

/// Runs `gem cleanup`, elevating on macOS when the gem directory is protected.
fn run_gem_cleanup(on_line: &mut dyn FnMut(&str)) -> Result<Option<Output>, ProviderError> {
    let Some(program) = crate::ecosystems::gem::gem_program() else {
        return Ok(None);
    };
    let needs_admin = gem_cleanup_requires_admin();
    #[cfg(target_os = "macos")]
    if needs_admin {
        let command = format!(
            "{} cleanup",
            crate::privilege::shell_quote(&program.to_string_lossy())
        );
        let output = crate::privilege::run_admin_command(&command, COMMAND_TIMEOUT)?;
        return Ok(Some(output));
    }
    let _ = needs_admin;
    stream_command(tool_command(&program, &["cleanup"]), on_line).map(Some)
}
