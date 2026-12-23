//! Administrator-authorised removal of system cache paths.

use std::path::Path;

use crate::providers::ProviderError;

#[cfg(any(target_os = "macos", windows))]
use super::COMMAND_TIMEOUT;

/// Removes the listed paths through one administrator prompt.
#[cfg(target_os = "macos")]
pub(super) fn remove_paths(paths: &[String]) -> Result<(), ProviderError> {
    let existing: Vec<&String> = paths
        .iter()
        .filter(|path| Path::new(path.as_str()).exists())
        .collect();
    if existing.is_empty() {
        return Ok(());
    }
    let command = removal_command(&existing);
    let output = crate::privilege::run_admin_command(&command, COMMAND_TIMEOUT)?;
    if output.status.success() {
        return Ok(());
    }
    Err(ProviderError::CommandFailed {
        program: "administrator cleanup".to_owned(),
        status: output.status.to_string(),
        stderr: crate::privilege::clean_osascript_error(&super::output::concise_failure_text(
            &output,
        )),
    })
}

/// Builds the shell command for the existing paths.
#[cfg(target_os = "macos")]
fn removal_command(paths: &[&String]) -> String {
    let quoted = paths
        .iter()
        .map(|path| crate::privilege::shell_quote(path))
        .collect::<Vec<_>>()
        .join(" ");
    format!("/bin/rm -rf -- {quoted}")
}

/// Administrator cleanup is only supported on macOS and Windows.
#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn remove_paths(paths: &[String]) -> Result<(), ProviderError> {
    if paths.iter().any(|path| Path::new(path.as_str()).exists()) {
        return Err(ProviderError::Unavailable(
            "administrator cleanup is not supported on this platform".to_owned(),
        ));
    }
    Ok(())
}

/// Removes the listed system caches through one Windows UAC prompt.
#[cfg(windows)]
pub(super) fn remove_paths(paths: &[String]) -> Result<(), ProviderError> {
    let existing: Vec<&String> = paths
        .iter()
        .filter(|path| Path::new(path.as_str()).exists())
        .collect();
    if existing.is_empty() {
        return Ok(());
    }
    let script = removal_script(&existing);
    crate::elevate::run_script(&script, COMMAND_TIMEOUT).map_err(|message| {
        ProviderError::CommandFailed {
            program: "administrator cleanup".to_owned(),
            status: "failed".to_owned(),
            stderr: message,
        }
    })?;
    Ok(())
}

/// Builds a PowerShell script that clears existing cache paths recursively.
#[cfg(windows)]
fn removal_script(paths: &[&String]) -> String {
    let mut lines = vec!["$ErrorActionPreference = 'SilentlyContinue'".to_owned()];
    for path in paths {
        let literal = path.replace('\'', "''");
        lines.push(format!(
            "if (Test-Path -LiteralPath '{literal}') {{ Get-ChildItem -LiteralPath '{literal}' -Force | Remove-Item -Recurse -Force }}"
        ));
    }
    lines.join("\n")
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::removal_command;

    #[test]
    fn quotes_paths_for_admin_removal() {
        let first = "/tmp/a b".to_owned();
        let second = "/tmp/it's".to_owned();
        let command = removal_command(&[&first, &second]);
        assert!(command.starts_with("/bin/rm -rf -- "));
        assert!(command.contains("'/tmp/a b'"));
        assert!(command.contains("'/tmp/it'\\''s'"));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::removal_script;

    #[test]
    fn quotes_paths_for_windows_admin_removal() {
        let path = "C:\\Windows\\Temp\\it's".to_owned();
        let script = removal_script(&[&path]);
        assert!(script.contains("Remove-Item -Recurse -Force"));
        assert!(script.contains("'C:\\Windows\\Temp\\it''s'"));
    }
}
