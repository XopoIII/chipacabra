//! Running commands inside a WSL distribution with a timeout.

use std::process::{Command, Output};
use std::time::Duration;

use crate::providers::ProviderError;

/// Timeout for read-only queries inside one distribution.
pub(crate) const CHECK_TIMEOUT: Duration = Duration::from_secs(180);

/// Timeout for one installation; full upgrades can take several minutes.
pub(crate) const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// Runs a program inside `distro` as root, non-interactively, with `LC_ALL=C`.
///
/// # Errors
/// Returns [`ProviderError`] when `wsl.exe` cannot be started, times out or
/// WSL is not available on this platform.
pub(crate) fn run_wsl(
    distro: &str,
    env: &[(&str, &str)],
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let command = command(distro, env, program, args);
    run_command(command, timeout)
}

/// Runs a program inside `distro` as root or as the default user.
pub(crate) fn run_wsl_command(
    distro: &str,
    as_root: bool,
    env: &[(&str, &str)],
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let command = if as_root {
        command(distro, env, program, args)
    } else {
        user_command(distro, env, program, args)
    };
    run_command(command, timeout)
}

/// Runs a shell script inside `distro` as root or as the default user.
pub(crate) fn run_wsl_script(
    distro: &str,
    as_root: bool,
    shell: &str,
    script: &str,
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let user = as_root.then_some("root");
    run_command(shell_command(distro, user, shell, script), timeout)
}

/// Runs a shell script inside `distro` as the default user.
pub(crate) fn run_wsl_user_script(
    distro: &str,
    script: &str,
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let command = script_command(distro, None, script);
    run_command(command, timeout)
}

/// Runs a bash script inside `distro` as the default user.
pub(crate) fn run_wsl_user_bash_script(
    distro: &str,
    script: &str,
    timeout: Duration,
) -> Result<Output, ProviderError> {
    let command = shell_command(distro, None, "bash", script);
    run_command(command, timeout)
}

/// Runs an update shell script and streams its progress to `observer`.
pub(crate) fn run_observed_script(
    distro: &str,
    user: Option<&str>,
    shell: &str,
    script: &str,
    timeout: Duration,
    observer: &mut super::progress::UpdateObserver<'_>,
) -> Result<Output, ProviderError> {
    #[cfg(windows)]
    {
        let command = shell_command(distro, user, shell, script);
        super::progress::run_observed_command(command, timeout, observer)
    }
    #[cfg(not(windows))]
    {
        let _ = (distro, user, shell, script, timeout, observer);
        Err(ProviderError::Unavailable(
            "WSL is only available on Windows".to_owned(),
        ))
    }
}

/// Runs a prepared `wsl.exe` command on Windows.
fn run_command(command: Command, timeout: Duration) -> Result<Output, ProviderError> {
    #[cfg(windows)]
    {
        crate::providers::process::run(command, timeout)
    }
    #[cfg(not(windows))]
    {
        let _ = (command, timeout);
        Err(ProviderError::Unavailable(
            "WSL is only available on Windows".to_owned(),
        ))
    }
}

/// Builds a `wsl.exe ... sh -c <script>` invocation.
pub(crate) fn script_command(distro: &str, user: Option<&str>, script: &str) -> Command {
    shell_command(distro, user, "sh", script)
}

/// Builds a `wsl.exe ... <shell> -c <script>` invocation.
fn shell_command(distro: &str, user: Option<&str>, shell: &str, script: &str) -> Command {
    let mut command = Command::new("wsl.exe");
    if let Some(user) = user {
        command.arg("-u").arg(user);
    }
    command
        .arg("-d")
        .arg(distro)
        .arg("--exec")
        .arg("env")
        .arg("LC_ALL=C")
        .arg(shell)
        .arg("-c")
        .arg(script);
    command
}

/// Builds the `wsl.exe` invocation for one Linux program.
fn command(distro: &str, env: &[(&str, &str)], program: &str, args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command
        .arg("-u")
        .arg("root")
        .arg("-d")
        .arg(distro)
        .arg("--exec")
        .arg("env")
        .arg("LC_ALL=C");
    for (key, value) in env {
        command.arg(format!("{key}={value}"));
    }
    command.arg(program).args(args);
    command
}

/// Builds the `wsl.exe` invocation for one Linux program as the default user.
fn user_command(distro: &str, env: &[(&str, &str)], program: &str, args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command
        .arg("-d")
        .arg(distro)
        .arg("--exec")
        .arg("env")
        .arg("LC_ALL=C");
    for (key, value) in env {
        command.arg(format!("{key}={value}"));
    }
    command.arg(program).args(args);
    command
}

/// Turns a failed command result into a provider error.
pub(crate) fn failed(program: &str, output: &Output) -> ProviderError {
    let stderr = crate::text::decode_console(&output.stderr)
        .trim()
        .to_owned();
    let detail = if stderr.is_empty() {
        crate::text::decode_console(&output.stdout)
            .trim()
            .to_owned()
    } else {
        stderr
    };
    ProviderError::CommandFailed {
        program: program.to_owned(),
        status: output.status.to_string(),
        stderr: detail,
    }
}

#[cfg(test)]
mod tests {
    use super::{command, script_command};

    #[test]
    fn builds_a_user_script_invocation() {
        let command = script_command("Ubuntu", None, "echo hi");
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-d", "Ubuntu", "--exec", "env", "LC_ALL=C", "sh", "-c", "echo hi",
            ]
        );
        let root = script_command("Ubuntu", Some("root"), "echo hi");
        let root_args: Vec<String> = root
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(root_args[0], "-u");
        assert_eq!(root_args[1], "root");
    }

    #[test]
    fn builds_a_non_interactive_wsl_invocation() {
        let command = command(
            "Ubuntu",
            &[("DEBIAN_FRONTEND", "noninteractive")],
            "apt-get",
            &["--just-print", "upgrade"],
        );
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-u",
                "root",
                "-d",
                "Ubuntu",
                "--exec",
                "env",
                "LC_ALL=C",
                "DEBIAN_FRONTEND=noninteractive",
                "apt-get",
                "--just-print",
                "upgrade",
            ]
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn fails_cleanly_off_windows() {
        let error = super::run_wsl(
            "Ubuntu",
            &[],
            "true",
            &[],
            std::time::Duration::from_secs(1),
        )
        .expect_err("WSL is unavailable off Windows");
        assert!(error.to_string().contains("only available on Windows"));
    }
}
