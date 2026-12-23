//! Cleanup commands and command-output handling.

use std::path::Path;
use std::process::{Command, Output};

use crate::providers::ProviderError;
use crate::providers::process::{ProcessEvent, run_observed};

use super::actions::{gem_cleanup_requires_admin, path_size};
use super::output::{concise_failure_text, count_removed_lines, output_summary, truncate_tail};
use super::{COMMAND_TIMEOUT, MaintenanceAction, MaintenanceOutcome, MaintenanceProgress};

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

/// Strips the `AppleScript` error wrapper from failed administrator commands.
#[cfg(target_os = "macos")]
fn clean_admin_failure(output: &mut Output, requires_admin: bool) {
    if !requires_admin || output.status.success() {
        return;
    }
    let raw = crate::text::decode_console(&output.stderr);
    let cleaned = crate::privilege::clean_osascript_error(&raw);
    if !cleaned.is_empty() {
        output.stderr = cleaned.into_bytes();
    }
}

/// Keeps failure output as-is outside macOS.
#[cfg(not(target_os = "macos"))]
fn clean_admin_failure(_output: &mut Output, _requires_admin: bool) {}

/// Executes a package-manager cleanup command.
#[expect(
    clippy::too_many_lines,
    reason = "command actions share progress streaming and partial-success handling"
)]
pub(super) fn run_command_action(
    action: &MaintenanceAction,
    command: &str,
    notify: &mut dyn FnMut(MaintenanceProgress),
) -> Result<MaintenanceOutcome, ProviderError> {
    if action.provider == "wsl" {
        return super::wsl::run_command_action(action, notify);
    }
    #[cfg(target_os = "linux")]
    if matches!(action.provider.as_str(), "linux" | "flatpak") {
        return super::linux::run_command_action(action, notify);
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
        "storage.system-logs" => run_system_logs_cleanup(),
        _ => Ok(None),
    };
    let mut output = match result {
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
    clean_admin_failure(&mut output, action.requires_admin);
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

/// Erases the macOS system log store with its supported command.
fn run_system_logs_cleanup() -> Result<Option<Output>, ProviderError> {
    #[cfg(target_os = "macos")]
    {
        crate::privilege::run_admin_command("/usr/bin/log erase --all", COMMAND_TIMEOUT).map(Some)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(ProviderError::Unavailable(
            "system log cleanup is only available on macOS".to_owned(),
        ))
    }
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
