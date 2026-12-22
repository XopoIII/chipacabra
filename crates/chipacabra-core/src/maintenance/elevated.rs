//! Administrator-authorised removal of system cache paths.

use std::path::Path;

use crate::providers::ProviderError;

#[cfg(target_os = "macos")]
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
        stderr: super::output::concise_failure_text(&output),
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

/// Administrator cleanup is only supported on macOS.
#[cfg(not(target_os = "macos"))]
pub(super) fn remove_paths(paths: &[String]) -> Result<(), ProviderError> {
    if paths.iter().any(|path| Path::new(path.as_str()).exists()) {
        return Err(ProviderError::Unavailable(
            "administrator cleanup is not supported on this platform".to_owned(),
        ));
    }
    Ok(())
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
