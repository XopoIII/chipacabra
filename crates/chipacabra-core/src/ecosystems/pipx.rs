//! Applications installed in isolated environments with pipx.

use std::collections::BTreeMap;
use std::process::Output;

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    HTTP_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, get_text, run_tool, stdout,
};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// One pipx virtual environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PipxApp {
    /// Environment name, used by `pipx upgrade` and `pipx uninstall`.
    pub(crate) app: String,
    /// Python distribution backing the environment.
    pub(crate) package: String,
    /// Installed distribution version.
    pub(crate) version: String,
}

/// Runs pipx arguments when pipx is available.
fn run_pipx(args: &[&str], timeout: std::time::Duration) -> Result<Option<Output>, ProviderError> {
    let Some(program) = find_program("pipx") else {
        return Ok(None);
    };
    run_tool(&program, args, timeout)
}

/// Parses `pipx list --json`.
pub(crate) fn parse_list(text: &str) -> Result<Vec<PipxApp>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let Some(venvs) = value.get("venvs").and_then(serde_json::Value::as_object) else {
        return Ok(Vec::new());
    };
    let mut apps = Vec::new();
    for (app, venv) in venvs {
        if !valid_name(app) {
            continue;
        }
        let Some(main) = venv.get("main_package") else {
            continue;
        };
        let package = main
            .get("package")
            .and_then(serde_json::Value::as_str)
            .filter(|package| valid_name(package))
            .unwrap_or(app);
        let Some(version) = main
            .get("package_version")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|version| !version.is_empty())
        else {
            continue;
        };
        apps.push(PipxApp {
            app: app.clone(),
            package: package.to_owned(),
            version: version.to_owned(),
        });
    }
    apps.sort_by_key(|left| left.app.to_lowercase());
    Ok(apps)
}

/// Whether a pipx environment or distribution name is safe as one argument.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

/// Parses the latest version from the `PyPI` JSON document.
pub(crate) fn parse_pypi_version(text: &str) -> Result<Option<String>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    Ok(value
        .get("info")
        .and_then(|info| info.get("version"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned))
}

/// Fetches the latest `PyPI` version of `package`.
fn fetch_latest(package: &str) -> Result<Option<String>, ProviderError> {
    let url = format!("https://pypi.org/pypi/{package}/json");
    let body = match get_text(&url, HTTP_TIMEOUT) {
        Ok(body) => body,
        Err(error) if error.contains("HTTP 404") => return Ok(None),
        Err(error) => {
            return Err(ProviderError::Unavailable(format!(
                "pypi {package}: {error}"
            )));
        }
    };
    parse_pypi_version(&body)
        .map_err(|error| ProviderError::Unavailable(format!("pypi {package}: {error}")))
}

/// Reads the installed pipx environments from the host.
fn read_list() -> Result<Vec<PipxApp>, ProviderError> {
    let Some(output) = run_pipx(&["list", "--json"], QUERY_TIMEOUT)? else {
        return Ok(Vec::new());
    };
    parse_list(&stdout(&output))
        .map_err(|error| ProviderError::Unavailable(format!("pipx list: invalid JSON: {error}")))
}

/// Installed pipx applications on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    let Ok(apps) = read_list() else {
        return Vec::new();
    };
    installed_from(apps)
}

/// Converts parsed pipx environments into inventory rows.
pub(crate) fn installed_from(apps: Vec<PipxApp>) -> Vec<InstalledPackage> {
    apps.into_iter()
        .map(|app| InstalledPackage {
            entry_id: package_entry_id("pipx", None, &app.app),
            name: app.app.clone(),
            package: app.app,
            version: Some(app.version),
            target: None,
            location: None,
            executable: None,
        })
        .collect()
}

/// Checks pipx applications against `PyPI`.
pub(crate) fn check() -> EcosystemCheck {
    let apps = match read_list() {
        Ok(apps) => apps,
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    check_apps(apps)
}

/// Checks parsed pipx environments against `PyPI`.
pub(crate) fn check_apps(apps: Vec<PipxApp>) -> EcosystemCheck {
    let mut found = EcosystemCheck::default();
    let mut latest_cache: BTreeMap<String, Option<String>> = BTreeMap::new();
    for app in apps {
        let latest = if let Some(cached) = latest_cache.get(&app.package) {
            cached.clone()
        } else {
            match fetch_latest(&app.package) {
                Ok(latest) => {
                    latest_cache.insert(app.package.clone(), latest.clone());
                    latest
                }
                Err(error) => {
                    found.errors.push(error);
                    break;
                }
            }
        };
        let Some(available) = latest else {
            continue;
        };
        if AppVersion::parse(&app.version) >= AppVersion::parse(&available) {
            continue;
        }
        found.updates.push(OutdatedPackage {
            entry_id: package_entry_id("pipx", None, &app.app),
            name: app.app.clone(),
            package: app.app,
            installed: Some(app.version),
            available,
            target: None,
            location: None,
            executable: None,
        });
    }
    found
}

/// Upgrades one pipx environment.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let app = update.package.as_str();
    if !valid_name(app) {
        return Err(ProviderError::Unavailable(format!(
            "pipx: invalid environment name {app:?}"
        )));
    }
    let Some(output) = run_pipx(&["upgrade", app], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "pipx is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pipx upgrade", &output))
    }
}

/// Uninstalls one pipx environment.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let app = update.package.as_str();
    if !valid_name(app) {
        return Err(ProviderError::Unavailable(format!(
            "pipx: invalid environment name {app:?}"
        )));
    }
    let Some(output) = run_pipx(&["uninstall", app], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "pipx is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("pipx uninstall", &output))
    }
}

/// Command preview for uninstalling one pipx environment.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    Some(format!("pipx uninstall {}", update.package))
}

#[cfg(test)]
mod tests {
    use super::{parse_list, parse_pypi_version};

    #[test]
    fn parses_pipx_list_and_pypi_versions() {
        let text = r#"{"venvs":{
            "black":{"main_package":{"package":"black","package_version":"24.4.2"}},
            "poetry":{"main_package":{"package":"poetry","package_version":"1.8.2"}}
        }}"#;
        let apps = parse_list(text).expect("valid json");
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].app, "black");
        assert_eq!(apps[0].version, "24.4.2");
        assert_eq!(
            parse_pypi_version(r#"{"info":{"version":"24.8.0"}}"#)
                .expect("json")
                .as_deref(),
            Some("24.8.0")
        );
    }
}
