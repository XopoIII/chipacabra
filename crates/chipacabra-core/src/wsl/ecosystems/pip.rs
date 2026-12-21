//! Python packages installed with pip inside WSL2 distributions.

use std::process::Output;
use std::time::Duration;

use crate::ecosystems::command::shell_quote;
use crate::ecosystems::pip as host_pip;
use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{entry_id, failed, run_script};

/// Builds a shell body that runs pip through a global Python interpreter.
///
/// Virtual environments and project environments are skipped so packages
/// inside a project checkout are never listed or upgraded.
fn pip_body(args: &[&str]) -> String {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted.join(" ");
    format!(
        "p=$(pick_global_python) || exit 127\n\
         exec \"$p\" -m pip {args}\n"
    )
}

/// Runs pip inside `distro` and maps a missing interpreter to `None`.
fn run_pip(
    distro: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    run_script(distro, &pip_body(args), timeout)
}

/// Runs a mutating pip command with PEP 668 support and old-pip fallback.
fn run_pip_mutating(
    distro: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    let flagged = host_pip::with_break_system_packages(args);
    let refs: Vec<&str> = flagged.iter().map(String::as_str).collect();
    let output = run_pip(distro, &refs, timeout)?;
    if output
        .as_ref()
        .is_some_and(|out| !out.status.success() && host_pip::unsupported_break_switch(out))
    {
        return run_pip(distro, args, timeout);
    }
    Ok(output)
}

/// Checks outdated pip distributions inside `distro`.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    let args = [
        "list",
        "--outdated",
        "--format=json",
        "--disable-pip-version-check",
    ];
    let output = match run_pip(distro, &args, CHECK_TIMEOUT) {
        Ok(Some(output)) => output,
        Ok(None) => return EcosystemCheck::default(),
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let text = crate::text::decode_console(&output.stdout).into_owned();
    if !output.status.success() && text.trim().is_empty() {
        return EcosystemCheck {
            updates: Vec::new(),
            errors: vec![failed("pip list --outdated", &output)],
        };
    }
    match host_pip::parse_outdated(&text) {
        Ok(items) => EcosystemCheck {
            updates: items
                .into_iter()
                .map(|item| OutdatedPackage {
                    entry_id: entry_id("pip", None, &item.name),
                    name: item.name.clone(),
                    package: item.name,
                    installed: Some(item.installed),
                    available: item.available,
                    target: None,
                    location: None,
                    executable: None,
                })
                .collect(),
            errors: Vec::new(),
        },
        Err(error) => EcosystemCheck {
            updates: Vec::new(),
            errors: vec![ProviderError::Unavailable(format!(
                "pip list --outdated: cannot parse JSON: {error}"
            ))],
        },
    }
}

/// Installed pip distributions inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    let args = ["list", "--format=json", "--disable-pip-version-check"];
    let Ok(Some(output)) = run_pip(distro, &args, CHECK_TIMEOUT) else {
        return Vec::new();
    };
    let text = crate::text::decode_console(&output.stdout);
    host_pip::parse_installed(&text)
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: entry_id("pip", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Upgrades one pip distribution inside `distro`.
pub(crate) fn update(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_pip::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: invalid distribution name {name:?}"
        )));
    }
    let args = ["install", "--upgrade", "--disable-pip-version-check", name];
    let Some(output) = run_pip_mutating(distro, &args, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: pip is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pip install", &output))
    }
}

/// Uninstalls one pip distribution inside `distro`.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_pip::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: invalid distribution name {name:?}"
        )));
    }
    let Some(output) = run_pip_mutating(distro, &["uninstall", "-y", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pip: pip is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pip uninstall", &output))
    }
}

/// Command preview for one pip uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    Some(format!(
        "pip uninstall -y --break-system-packages {}",
        update.package
    ))
}

#[cfg(test)]
mod tests {
    use super::pip_body;

    #[test]
    fn selects_a_global_python_for_pip() {
        let body = pip_body(&["list", "--outdated"]);
        assert!(body.contains("pick_global_python"));
        assert!(body.contains("-m pip 'list' '--outdated'"));
        assert!(!body.contains("pick_bin pip3"));
    }
}
