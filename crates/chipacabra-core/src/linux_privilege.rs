//! Administrator authorisation on Linux hosts.
//!
//! chipacabra never runs as root. Privileged package-manager operations are
//! executed one command at a time: through `sudo -n` after an interactive
//! `sudo -v` authorisation in a terminal, or through `pkexec` on desktops
//! where polkit shows its own authentication dialog.

use std::io::IsTerminal as _;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use crate::providers::ProviderError;

/// Probe timeout for `sudo -n true`.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether this process runs as root, read from `/proc/self/status`.
pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .and_then(|rest| rest.split_whitespace().next().map(|uid| uid == "0"))
        })
        .unwrap_or(false)
}

/// Refuses privileged operations when chipacabra itself runs as root.
///
/// # Errors
/// Returns [`ProviderError::Unavailable`] when the current user is root.
pub fn ensure_not_root() -> Result<(), ProviderError> {
    if is_root() {
        return Err(ProviderError::Unavailable(
            "chipacabra must run as a regular user, not root; it elevates only package-manager commands"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Whether `sudo -n true` succeeds, meaning credentials are cached or nopasswd.
pub fn sudo_cached() -> bool {
    crate::providers::process::run_command("sudo", &["-n", "true"], PROBE_TIMEOUT)
        .is_ok_and(|output| output.status.success())
}

/// Whether `pkexec` is available on `PATH`.
pub fn pkexec_available() -> bool {
    crate::ecosystems::command::find_program("pkexec").is_some()
}

/// Asks for administrator authorisation before privileged work starts.
///
/// In a terminal this runs `sudo -v` so the password prompt is handled by
/// `sudo` itself; the TUI leaves its alternate screen before calling. Without
/// a terminal (desktop GUI, scheduler) `pkexec` is used per command.
///
/// # Errors
/// Returns [`ProviderError::Unavailable`] when running as root, or
/// [`ProviderError::Unauthorized`] when authorisation fails.
pub fn authorize() -> Result<(), ProviderError> {
    ensure_not_root()?;
    if sudo_cached() {
        return Ok(());
    }
    if std::io::stdin().is_terminal() {
        let status = Command::new("sudo")
            .arg("-v")
            .status()
            .map_err(|error| ProviderError::Unavailable(format!("sudo: {error}")))?;
        if status.success() && sudo_cached() {
            return Ok(());
        }
        return Err(ProviderError::Unauthorized(
            "administrator authorisation was cancelled or failed".to_owned(),
        ));
    }
    if pkexec_available() {
        return Ok(());
    }
    Err(ProviderError::Unauthorized(
        "administrator authorisation is required; run chipacabra in a terminal or install polkit (pkexec)"
            .to_owned(),
    ))
}

/// Builds a command that runs as root, using `sudo -n` or `pkexec`.
pub(crate) fn root_command(
    program: &str,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<Command, ProviderError> {
    ensure_not_root()?;
    if !sudo_cached() && std::io::stdin().is_terminal() {
        let _ = authorize();
    }
    let mut command = if sudo_cached() {
        let mut command = Command::new("sudo");
        command.arg("-n").arg("--").arg("env").arg("LC_ALL=C");
        for (key, value) in env {
            command.arg(format!("{key}={value}"));
        }
        command.arg(program).args(args);
        command
    } else if pkexec_available() {
        let mut command = Command::new("pkexec");
        command.arg("env").arg("LC_ALL=C");
        for (key, value) in env {
            command.arg(format!("{key}={value}"));
        }
        command.arg(program).args(args);
        command
    } else {
        return Err(ProviderError::Unavailable(
            "administrator authorisation is not available; run chipacabra in a terminal or install polkit (pkexec)"
                .to_owned(),
        ));
    };
    command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command)
}

/// Runs one command as root, capturing its output.
pub(crate) fn run_root(
    program: &str,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let command = root_command(program, args, env)?;
    crate::providers::process::run(command, timeout)
}

#[cfg(test)]
mod tests {
    use super::{ensure_not_root, is_root};

    #[test]
    fn root_detection_is_consistent_with_uid() {
        // In an unprivileged test runner `id -u` reports a non-zero uid.
        if let Ok(output) = std::process::Command::new("id").arg("-u").output() {
            let uid = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            assert_eq!(is_root(), uid == "0");
        }
        if !is_root() {
            ensure_not_root().expect("regular user is allowed");
        }
    }
}
