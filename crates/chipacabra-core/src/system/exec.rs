//! Running commands against a [`Target`] with a timeout.

#[cfg(target_os = "linux")]
use std::process::Command;
use std::process::Output;
use std::time::Duration;

use crate::providers::ProviderError;

use super::Target;

/// Timeout for read-only queries.
pub(crate) const CHECK_TIMEOUT: Duration = Duration::from_secs(180);

/// Timeout for one installation; full upgrades can take several minutes.
pub(crate) const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// Runs `program` with `LC_ALL=C` and extra `env` pairs.
pub(crate) fn run(
    target: &Target,
    as_root: bool,
    env: &[(&str, &str)],
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    match target {
        // WSL runs as root without a password prompt, matching the original
        // WSL package queries and upgrades.
        Target::Wsl { distro } => {
            let _ = as_root;
            wsl_run(distro, true, env, program, args, timeout)
        }
        #[cfg(target_os = "linux")]
        Target::Host => {
            let command = host_command(as_root, env, program, args)?;
            crate::providers::process::run(command, timeout)
        }
    }
}

/// Runs a shell script as the default user or as root.
pub(crate) fn run_script(
    target: &Target,
    as_root: bool,
    shell: &str,
    script: &str,
    timeout: Duration,
) -> Result<Output, ProviderError> {
    match target {
        Target::Wsl { distro } => wsl_run_script(distro, as_root, shell, script, timeout),
        #[cfg(target_os = "linux")]
        Target::Host => {
            let command = host_command(as_root, &[], shell, &["-c", script])?;
            crate::providers::process::run(command, timeout)
        }
    }
}

/// Runs a script and streams its output to `observer`.
pub(crate) fn run_observed_script(
    target: &Target,
    shell: &str,
    script: &str,
    timeout: Duration,
    observer: &mut crate::system::progress::UpdateObserver<'_>,
) -> Result<Output, ProviderError> {
    match target {
        Target::Wsl { distro } => wsl_run_observed(distro, shell, script, timeout, observer),
        #[cfg(target_os = "linux")]
        Target::Host => {
            let command = host_command(true, &[], shell, &["-c", script])?;
            crate::system::progress::run_observed_command(command, timeout, observer)
        }
    }
}

/// Builds a local host command, elevating it when `as_root` is set.
#[cfg(target_os = "linux")]
fn host_command(
    as_root: bool,
    env: &[(&str, &str)],
    program: &str,
    args: &[&str],
) -> Result<Command, ProviderError> {
    if as_root {
        return crate::linux_privilege::root_command(program, args, env);
    }
    let mut command = Command::new(program);
    command.args(args).env("LC_ALL", "C");
    for (key, value) in env {
        command.env(key, value);
    }
    Ok(command)
}

/// Runs a program inside a WSL distribution on Windows.
#[cfg(windows)]
fn wsl_run(
    distro: &str,
    as_root: bool,
    env: &[(&str, &str)],
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, ProviderError> {
    crate::wsl::run_wsl_command(distro, as_root, env, program, args, timeout)
}

/// WSL is unavailable off Windows.
#[cfg(not(windows))]
fn wsl_run(
    _distro: &str,
    _as_root: bool,
    _env: &[(&str, &str)],
    _program: &str,
    _args: &[&str],
    _timeout: Duration,
) -> Result<Output, ProviderError> {
    Err(ProviderError::Unavailable(
        "WSL is only available on Windows".to_owned(),
    ))
}

/// Runs a script inside a WSL distribution on Windows.
#[cfg(windows)]
fn wsl_run_script(
    distro: &str,
    as_root: bool,
    shell: &str,
    script: &str,
    timeout: Duration,
) -> Result<Output, ProviderError> {
    crate::wsl::run_wsl_script(distro, as_root, shell, script, timeout)
}

/// WSL is unavailable off Windows.
#[cfg(not(windows))]
fn wsl_run_script(
    _distro: &str,
    _as_root: bool,
    _shell: &str,
    _script: &str,
    _timeout: Duration,
) -> Result<Output, ProviderError> {
    Err(ProviderError::Unavailable(
        "WSL is only available on Windows".to_owned(),
    ))
}

/// Runs an observed script inside a WSL distribution on Windows.
#[cfg(windows)]
fn wsl_run_observed(
    distro: &str,
    shell: &str,
    script: &str,
    timeout: Duration,
    observer: &mut crate::system::progress::UpdateObserver<'_>,
) -> Result<Output, ProviderError> {
    crate::wsl::run_observed_script(distro, Some("root"), shell, script, timeout, observer)
}

/// WSL is unavailable off Windows.
#[cfg(not(windows))]
fn wsl_run_observed(
    _distro: &str,
    _shell: &str,
    _script: &str,
    _timeout: Duration,
    _observer: &mut crate::system::progress::UpdateObserver<'_>,
) -> Result<Output, ProviderError> {
    Err(ProviderError::Unavailable(
        "WSL is only available on Windows".to_owned(),
    ))
}
