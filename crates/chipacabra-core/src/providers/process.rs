//! Running provider commands with a timeout.
//!
//! Output is captured through pipes, so this is meant for commands that print
//! a bounded amount of text; a child flooding a pipe could block until the
//! timeout kills it.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use wait_timeout::ChildExt;

use super::ProviderError;

/// `CREATE_NO_WINDOW`: keeps child processes from flashing a console.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs a command with a timeout, capturing its output.
///
/// # Errors
/// Returns [`ProviderError`] when the command cannot be started or times out.
pub(super) fn run_command(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let mut command = Command::new(program);
    command.args(args);
    run(command, timeout)
}

/// Runs a prepared command with a timeout, capturing its output.
///
/// # Errors
/// Returns [`ProviderError`] when the command cannot be started or times out.
pub(super) fn run(mut command: Command, timeout: Duration) -> Result<Output, ProviderError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|error| ProviderError::Unavailable(format!("{program}: {error}")))?;
    match child.wait_timeout(timeout) {
        Ok(Some(_)) => child
            .wait_with_output()
            .map_err(|error| ProviderError::Unavailable(error.to_string())),
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(ProviderError::Timeout)
        }
        Err(error) => Err(ProviderError::Unavailable(error.to_string())),
    }
}
