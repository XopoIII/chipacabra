//! pipx applications inside WSL2 distributions.

use crate::ecosystems::pipx as host_pipx;
use crate::ecosystems::{EcosystemCheck, InstalledPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{failed, run_script, tool_exec_script};

/// Reads pipx environments from `distro`.
fn read_list(distro: &str) -> Result<Vec<host_pipx::PipxApp>, ProviderError> {
    let body = "p=$(pick_bin pipx) || exit 127\nexec \"$p\" list --json\n";
    let Some(output) = run_script(distro, body, CHECK_TIMEOUT)? else {
        return Ok(Vec::new());
    };
    if !output.status.success() && output.stdout.is_empty() {
        return Err(failed("pipx list", &output));
    }
    let text = crate::text::decode_console(&output.stdout);
    host_pipx::parse_list(&text)
        .map_err(|error| ProviderError::Unavailable(format!("pipx list: invalid JSON: {error}")))
}

/// Checks pipx environments against `PyPI`.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    match read_list(distro) {
        Ok(apps) => host_pipx::check_apps(apps),
        Err(error) => EcosystemCheck {
            updates: Vec::new(),
            errors: vec![error],
        },
    }
}

/// Installed pipx environments inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    match read_list(distro) {
        Ok(apps) => host_pipx::installed_from(apps),
        Err(_) => Vec::new(),
    }
}

/// Upgrades one pipx environment.
pub(crate) fn update(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let app = update.package.as_str();
    if !host_pipx::valid_name(app) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pipx: invalid environment name {app:?}"
        )));
    }
    let body = tool_exec_script("pipx", &["upgrade".to_owned(), app.to_owned()]);
    let Some(output) = run_script(distro, &body, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pipx: pipx is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pipx upgrade", &output))
    }
}

/// Uninstalls one pipx environment.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let app = update.package.as_str();
    if !host_pipx::valid_name(app) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pipx: invalid environment name {app:?}"
        )));
    }
    let body = tool_exec_script("pipx", &["uninstall".to_owned(), app.to_owned()]);
    let Some(output) = run_script(distro, &body, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/pipx: pipx is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pipx uninstall", &output))
    }
}

/// Command preview for one pipx uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    Some(format!("pipx uninstall {}", update.package))
}
