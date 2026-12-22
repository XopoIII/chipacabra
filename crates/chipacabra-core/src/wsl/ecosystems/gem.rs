//! Ruby gems inside WSL2 distributions.

use std::process::Output;
use std::time::Duration;

use crate::ecosystems::gem as host_gem;
use crate::ecosystems::{EcosystemCheck, InstalledPackage, OutdatedPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{entry_id, failed, run_script, run_script_observed, tool_exec_script};

/// Runs a gem command inside `distro`.
fn run_gem(
    distro: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<Option<Output>, ProviderError> {
    let owned: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let body = tool_exec_script("gem", &owned);
    run_script(distro, &body, timeout)
}

/// Checks outdated gems inside `distro`.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    let output = match run_gem(distro, &["outdated"], CHECK_TIMEOUT) {
        Ok(Some(output)) => output,
        Ok(None) => return EcosystemCheck::default(),
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let text = crate::text::decode_console(&output.stdout);
    let items = host_gem::parse_outdated(&text);
    if !output.status.success() && items.is_empty() {
        return EcosystemCheck {
            updates: Vec::new(),
            errors: vec![failed("gem outdated", &output)],
        };
    }
    EcosystemCheck {
        updates: items
            .into_iter()
            .map(|item| OutdatedPackage {
                entry_id: entry_id("gem", None, &item.name),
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
    }
}

/// Installed gems inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    let Ok(Some(output)) = run_gem(distro, &["list", "--local"], CHECK_TIMEOUT) else {
        return Vec::new();
    };
    let text = crate::text::decode_console(&output.stdout);
    host_gem::parse_installed(&text)
        .into_iter()
        .map(|(name, version)| InstalledPackage {
            entry_id: entry_id("gem", None, &name),
            name: name.clone(),
            package: name,
            version: Some(version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Updates one gem inside `distro`, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_gem::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/gem: invalid gem name {name:?}"
        )));
    }
    let command = format!(
        "\"$p\" update --no-document {}",
        crate::ecosystems::command::shell_quote(name)
    );
    let body = format!(
        "p=$(pick_bin gem) || exit 127\n{}",
        super::super::progress::monitored_script(r#""$HOME/.gem""#, &command)
    );
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) = run_script_observed(distro, &body, UPDATE_TIMEOUT, &mut observer)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/gem: gem is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("gem update", &output))
    }
}

/// Removes one gem inside `distro`.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !host_gem::valid_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/gem: invalid gem name {name:?}"
        )));
    }
    let Some(output) = run_gem(distro, &["uninstall", "-aIx", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/gem: gem is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("gem uninstall", &output))
    }
}

/// Command preview for one gem uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    Some(format!("gem uninstall {} -a -x", update.package))
}
