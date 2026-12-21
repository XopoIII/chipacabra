//! Global npm packages inside WSL2 distributions, including nvm environments.

use std::process::Output;

use crate::ecosystems::command::shell_quote;
use crate::ecosystems::npm as host_npm;
use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{entry_id, failed, run_script};

/// Runs one npm command for an nvm target or the system npm.
fn run_npm(
    distro: &str,
    target: Option<&str>,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<Output>, ProviderError> {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted.join(" ");
    let body = match target {
        Some(version) => {
            if !crate::ecosystems::nvm::valid_version(version) {
                return Err(ProviderError::Unavailable(format!(
                    "wsl {distro}/npm: invalid Node version {version:?}"
                )));
            }
            format!(
                "d=\"$NVM_DIR/versions/node/{version}\"\n\
                 [ -x \"$d/bin/npm\" ] || exit 127\n\
                 PATH=\"$d/bin:$PATH\" exec \"$d/bin/npm\" {args}\n"
            )
        }
        None => format!("p=$(pick_bin npm) || exit 127\nexec \"$p\" {args}\n"),
    };
    run_script(distro, &body, timeout)
}

/// nvm-managed Node version directories inside `distro`.
fn nvm_versions(distro: &str) -> Vec<String> {
    crate::wsl::ecosystems::nvm::versions(distro).unwrap_or_default()
}

/// Parses outdated output from one npm invocation.
fn outdated_items(
    output: &Output,
    label: &str,
) -> Result<Vec<host_npm::NpmOutdated>, ProviderError> {
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if text.trim().is_empty() {
        if output.status.success() {
            return Ok(Vec::new());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if stderr.is_empty() {
            return Ok(Vec::new());
        }
        return Err(failed(label, output));
    }
    host_npm::parse_outdated(&text)
        .map_err(|error| ProviderError::Unavailable(format!("{label}: cannot parse JSON: {error}")))
}

/// Builds updates from one npm environment.
fn push_updates(found: &mut EcosystemCheck, env_target: Option<&str>, output: &Output) {
    let label = env_target.map_or_else(
        || "npm outdated".to_owned(),
        |v| format!("npm outdated ({v})"),
    );
    match outdated_items(output, &label) {
        Ok(items) => {
            for item in items {
                let target = env_target.map(str::to_owned);
                found.updates.push(OutdatedPackage {
                    name: item.package.clone(),
                    entry_id: entry_id("npm", target.as_deref(), &item.package),
                    package: item.package,
                    installed: item.installed,
                    available: item.available,
                    target,
                    location: None,
                    executable: None,
                });
            }
        }
        Err(error) => found.errors.push(error),
    }
}

/// Checks global npm packages in every nvm Node version and the system npm.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    let mut found = EcosystemCheck::default();
    let args = ["outdated", "-g", "--depth=0", "--json", "--loglevel=error"];
    for version in nvm_versions(distro) {
        match run_npm(distro, Some(&version), &args, CHECK_TIMEOUT) {
            Ok(Some(output)) => push_updates(&mut found, Some(&version), &output),
            Ok(None) => {}
            Err(error) => found.errors.push(error),
        }
    }
    match run_npm(distro, None, &args, CHECK_TIMEOUT) {
        Ok(Some(output)) => push_updates(&mut found, None, &output),
        Ok(None) => {}
        Err(error) => found.errors.push(error),
    }
    found
}

/// Builds inventory rows from `npm ls -g --json` output for one environment.
fn installed_from_output(target: Option<&str>, output: &Output) -> Vec<InstalledPackage> {
    let text = String::from_utf8_lossy(&output.stdout);
    host_npm::parse_installed(&text)
        .into_iter()
        .map(|(package, version)| InstalledPackage {
            entry_id: entry_id("npm", target, &package),
            name: package.clone(),
            package,
            version: Some(version),
            target: target.map(str::to_owned),
            location: None,
            executable: None,
        })
        .collect()
}

/// Installed global npm packages inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    let args = ["ls", "-g", "--depth=0", "--json", "--loglevel=error"];
    let mut packages = Vec::new();
    for version in nvm_versions(distro) {
        if let Ok(Some(output)) = run_npm(distro, Some(&version), &args, CHECK_TIMEOUT) {
            packages.extend(installed_from_output(Some(&version), &output));
        }
    }
    if let Ok(Some(output)) = run_npm(distro, None, &args, CHECK_TIMEOUT) {
        packages.extend(installed_from_output(None, &output));
    }
    packages
}

/// Updates one global npm package inside `distro`.
pub(crate) fn update(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let package = update.package.as_str();
    if !host_npm::valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/npm: invalid package name {package:?}"
        )));
    }
    let spec = format!("{package}@latest");
    let args = [
        "install",
        "-g",
        "--no-audit",
        "--no-fund",
        "--loglevel=error",
        &spec,
    ];
    let target = update.app.meta.ecosystem_target.as_deref();
    let Some(output) = run_npm(distro, target, &args, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/npm: npm is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("npm install -g", &output))
    }
}

/// Uninstalls one global npm package inside `distro`.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let package = update.package.as_str();
    if !host_npm::valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/npm: invalid package name {package:?}"
        )));
    }
    let args = [
        "uninstall",
        "-g",
        "--no-audit",
        "--no-fund",
        "--loglevel=error",
        package,
    ];
    let target = update.app.meta.ecosystem_target.as_deref();
    let Some(output) = run_npm(distro, target, &args, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/npm: npm is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("npm uninstall -g", &output))
    }
}

/// Command preview for one npm uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    let target = update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map_or_else(String::new, |version| format!(" (Node {version})"));
    Some(format!("npm uninstall -g {}{target}", update.package))
}
