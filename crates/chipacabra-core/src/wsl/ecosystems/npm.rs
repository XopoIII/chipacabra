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
    let text = crate::text::decode_console(&output.stdout).into_owned();
    if text.trim().is_empty() {
        if output.status.success() {
            return Ok(Vec::new());
        }
        let stderr = crate::text::decode_console(&output.stderr)
            .trim()
            .to_owned();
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
    let text = crate::text::decode_console(&output.stdout);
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

/// Updates one global npm package inside `distro`, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let package = update.package.as_str();
    let Some(spec) = host_npm::install_spec(package, &update.available) else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/npm: invalid package or version {package:?}@{}",
            update.available
        )));
    };
    let args = [
        "install",
        "-g",
        "--no-audit",
        "--no-fund",
        "--loglevel=error",
        &spec,
    ];
    let target = update.app.meta.ecosystem_target.as_deref();
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) = run_npm_observed(distro, target, &args, UPDATE_TIMEOUT, &mut observer)?
    else {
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

/// Runs one monitored npm command inside `distro`.
fn run_npm_observed(
    distro: &str,
    target: Option<&str>,
    args: &[&str],
    timeout: std::time::Duration,
    observer: &mut super::super::progress::UpdateObserver<'_>,
) -> Result<Option<Output>, ProviderError> {
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted.join(" ");
    let monitor = r#""$HOME/.npm/_cacache""#;
    let body = if let Some(version) = target {
        if !crate::ecosystems::nvm::valid_version(version) {
            return Err(ProviderError::Unavailable(format!(
                "wsl {distro}/npm: invalid Node version {version:?}"
            )));
        }
        let command = format!("PATH=\"$d/bin:$PATH\" \"$d/bin/npm\" {args}");
        format!(
            "d=\"$NVM_DIR/versions/node/{version}\"\n\
             [ -x \"$d/bin/npm\" ] || exit 127\n\
             {}",
            super::super::progress::monitored_script(monitor, &command)
        )
    } else {
        let command = format!("\"$p\" {args}");
        format!(
            "p=$(pick_bin npm) || exit 127\n{}",
            super::super::progress::monitored_script(monitor, &command)
        )
    };
    super::super::ecosystems::run_script_observed(distro, &body, timeout, observer)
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
    let package = update.package.as_str();
    Some(match update.app.meta.ecosystem_target.as_deref() {
        Some(version) if crate::ecosystems::nvm::valid_version(version) => format!(
            "PATH=\"$NVM_DIR/versions/node/{version}/bin:$PATH\" npm uninstall -g {package}"
        ),
        _ => format!("npm uninstall -g {package}"),
    })
}

#[cfg(test)]
mod tests {
    use super::preview;
    use crate::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };

    fn update(target: Option<&str>) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("npm:test"),
                name: "pm2".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::WslPackage,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta {
                    ecosystem: Some("npm".to_owned()),
                    ecosystem_package: Some("pm2".to_owned()),
                    ecosystem_target: target.map(str::to_owned),
                    ..AppMeta::default()
                },
            },
            package: "pm2".to_owned(),
            available: "1.0.0".to_owned(),
            provider: "wsl".to_owned(),
            source: Some("npm".to_owned()),
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Wsl {
                distro: "Ubuntu".to_owned(),
            },
        }
    }

    #[test]
    fn preview_names_the_nvm_node_version() {
        assert_eq!(
            preview(&update(Some("v26.15.1"))).as_deref(),
            Some("PATH=\"$NVM_DIR/versions/node/v26.15.1/bin:$PATH\" npm uninstall -g pm2")
        );
        assert_eq!(
            preview(&update(None)).as_deref(),
            Some("npm uninstall -g pm2")
        );
    }
}
