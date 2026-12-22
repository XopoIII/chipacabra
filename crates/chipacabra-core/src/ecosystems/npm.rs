//! Global npm packages, including environments managed by nvm.

use std::path::{Path, PathBuf};

use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    CHECK_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, run_tool, stdout,
};
use super::nvm;
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// One `npm` installation whose global packages are checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NpmEnv {
    /// nvm-managed Node version directory name, or `None` for the system npm.
    pub(crate) target: Option<String>,
    /// Path of the `npm` executable or script.
    pub(crate) program: PathBuf,
}

/// One outdated npm package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NpmOutdated {
    /// Package name.
    pub(crate) package: String,
    /// Installed version reported by npm.
    pub(crate) installed: Option<String>,
    /// Latest version npm offers.
    pub(crate) available: String,
}

/// Lists npm installations: system npm plus every nvm-managed Node version.
pub(crate) fn environments() -> Vec<NpmEnv> {
    let versions = nvm::version_dirs();
    let version_roots: Vec<PathBuf> = versions.iter().map(|(_, dir)| dir.clone()).collect();
    let mut envs = Vec::new();
    for (version, dir) in versions {
        if let Some(program) = npm_program(&dir) {
            envs.push(NpmEnv {
                target: Some(version),
                program,
            });
        }
    }
    if let Some(program) = find_program("npm")
        && !version_roots.iter().any(|root| program.starts_with(root))
    {
        envs.push(NpmEnv {
            target: None,
            program,
        });
    }
    envs
}

/// Path of npm inside one nvm Node directory.
fn npm_program(node_dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let candidate = node_dir.join("npm.cmd");
    #[cfg(not(windows))]
    let candidate = node_dir.join("bin").join("npm");
    candidate.is_file().then_some(candidate)
}

/// Finds the npm environment selected by an update's target.
pub(crate) fn environment_for(target: Option<&str>) -> Result<NpmEnv, ProviderError> {
    environments()
        .into_iter()
        .find(|env| env.target.as_deref() == target)
        .ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "npm: no npm installation for target {:?}",
                target.unwrap_or("system")
            ))
        })
}

/// Parses `npm ls -g --depth=0 --json`.
pub(crate) fn parse_installed(text: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(dependencies) = value
        .get("dependencies")
        .and_then(serde_json::Value::as_object)
    else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (name, entry) in dependencies {
        let Some(version) = entry.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if valid_package(name)
            && let Some(version) = clean_version(version)
        {
            items.push((name.clone(), version));
        }
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    items
}

/// Parses `npm outdated -g --json --depth=0`.
pub(crate) fn parse_outdated(text: &str) -> Result<Vec<NpmOutdated>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let Some(map) = value.as_object() else {
        return Ok(Vec::new());
    };
    let mut items = Vec::new();
    for (name, entry) in map {
        if !valid_package(name) {
            continue;
        }
        let current = entry
            .get("current")
            .and_then(serde_json::Value::as_str)
            .and_then(clean_version);
        let latest = entry
            .get("latest")
            .and_then(serde_json::Value::as_str)
            .and_then(clean_version);
        let Some(available) = latest else {
            continue;
        };
        let newer = current
            .as_deref()
            .is_none_or(|installed| AppVersion::parse(installed) < AppVersion::parse(&available));
        if newer {
            items.push(NpmOutdated {
                package: name.clone(),
                installed: current,
                available,
            });
        }
    }
    items.sort_by(|left, right| left.package.cmp(&right.package));
    Ok(items)
}

/// Whether an npm package name is safe to pass as one argument.
pub(crate) fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 214
        && !name.starts_with('-')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '@' | '/' | '.' | '_' | '-' | '~')
        })
}

/// Whether an npm version is safe to pin in a `package@version` spec.
pub(crate) fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && !version.starts_with('-')
        && version.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+')
        })
}

/// Builds an exact `package@version` install spec from an offered update.
///
/// Pinning the version selected during the check avoids installing `@latest`
/// when the newest release does not support the active Node.js version.
pub(crate) fn install_spec(package: &str, available: &str) -> Option<String> {
    (valid_package(package) && valid_version(available)).then(|| format!("{package}@{available}"))
}

/// Trims a version and drops npm's `missing`/empty placeholders.
fn clean_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && trimmed != "missing" && trimmed != "undefined")
        .then(|| trimmed.to_owned())
}

/// Package name and version pairs returned by one npm query.
type PackageVersions = Vec<(String, String)>;

/// Lists installed packages and versions for one npm environment.
fn run_installed(env: &NpmEnv) -> Result<PackageVersions, ProviderError> {
    let Some(output) = run_tool(
        &env.program,
        &["ls", "-g", "--depth=0", "--json", "--loglevel=error"],
        QUERY_TIMEOUT,
    )?
    else {
        return Ok(Vec::new());
    };
    Ok(parse_installed(&stdout(&output)))
}

/// Lists outdated packages for one npm environment.
fn run_outdated(env: &NpmEnv) -> Result<Vec<NpmOutdated>, ProviderError> {
    let Some(output) = run_tool(
        &env.program,
        &["outdated", "-g", "--depth=0", "--json", "--loglevel=error"],
        CHECK_TIMEOUT,
    )?
    else {
        return Ok(Vec::new());
    };
    let text = stdout(&output);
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
        return Err(failed("npm outdated", &output));
    }
    parse_outdated(&text).map_err(|error| {
        ProviderError::Unavailable(format!("npm outdated: cannot parse JSON: {error}"))
    })
}

/// Installed npm packages on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    let mut packages = Vec::new();
    for env in environments() {
        let Ok(items) = run_installed(&env) else {
            continue;
        };
        for (package, version) in items {
            packages.push(InstalledPackage {
                name: package.clone(),
                entry_id: package_entry_id("npm", env.target.as_deref(), &package),
                package,
                version: Some(version),
                target: env.target.clone(),
                location: None,
                executable: None,
            });
        }
    }
    packages
}

/// Checks outdated npm packages on the host.
pub(crate) fn check() -> EcosystemCheck {
    let mut found = EcosystemCheck::default();
    for env in environments() {
        let label = env
            .target
            .as_deref()
            .map_or_else(|| "npm".to_owned(), |target| format!("npm ({target})"));
        match run_outdated(&env) {
            Ok(items) => {
                for item in items {
                    found.updates.push(OutdatedPackage {
                        name: item.package.clone(),
                        entry_id: package_entry_id("npm", env.target.as_deref(), &item.package),
                        package: item.package,
                        installed: item.installed,
                        available: item.available,
                        target: env.target.clone(),
                        location: None,
                        executable: None,
                    });
                }
            }
            Err(error) => found
                .errors
                .push(ProviderError::Unavailable(format!("{label}: {error}"))),
        }
    }
    found
}

/// Installs the latest version of one global npm package.
pub(crate) fn update(update: &crate::model::AppUpdate) -> Result<(), ProviderError> {
    let package = update.package.as_str();
    if !valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "npm: invalid package name {package:?}"
        )));
    }
    let env = environment_for(update.app.meta.ecosystem_target.as_deref())?;
    let Some(spec) = install_spec(package, &update.available) else {
        return Err(ProviderError::Unavailable(format!(
            "npm: invalid version {:?} for {package}",
            update.available
        )));
    };
    let Some(output) = run_tool(
        &env.program,
        &[
            "install",
            "-g",
            "--no-audit",
            "--no-fund",
            "--loglevel=error",
            &spec,
        ],
        UPDATE_TIMEOUT,
    )?
    else {
        return Err(ProviderError::Unavailable(
            "npm is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("npm install -g", &output))
    }
}

/// Removes one global npm package.
pub(crate) fn uninstall(update: &crate::model::AppUpdate) -> Result<(), ProviderError> {
    let package = update.package.as_str();
    if !valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "npm: invalid package name {package:?}"
        )));
    }
    let env = environment_for(update.app.meta.ecosystem_target.as_deref())?;
    let Some(output) = run_tool(
        &env.program,
        &[
            "uninstall",
            "-g",
            "--no-audit",
            "--no-fund",
            "--loglevel=error",
            package,
        ],
        UPDATE_TIMEOUT,
    )?
    else {
        return Err(ProviderError::Unavailable(
            "npm is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("npm uninstall -g", &output))
    }
}

/// Command preview for uninstalling one npm package.
pub(crate) fn uninstall_preview(update: &crate::model::AppUpdate) -> Option<String> {
    Some(format!("npm uninstall -g {}", update.package))
}

#[cfg(test)]
mod tests {
    use super::{parse_installed, parse_outdated};

    #[test]
    fn parses_installed_packages() {
        let text = r#"{"dependencies":{"typescript":{"version":"5.4.5"},"@types/node":{"version":"20.12.0"},"broken":{}}}"#;
        assert_eq!(
            parse_installed(text),
            vec![
                ("@types/node".to_owned(), "20.12.0".to_owned()),
                ("typescript".to_owned(), "5.4.5".to_owned()),
            ]
        );
    }

    #[test]
    fn builds_exact_npm_install_specs() {
        assert_eq!(
            super::install_spec("npm", "11.21.3").as_deref(),
            Some("npm@11.21.3")
        );
        assert_eq!(
            super::install_spec("@scope/pkg", "1.0.0-rc.1").as_deref(),
            Some("@scope/pkg@1.0.0-rc.1")
        );
        assert_eq!(super::install_spec("npm", "1.0.0; rm -rf /"), None);
        assert_eq!(super::install_spec("npm", "-bad"), None);
    }

    #[test]
    fn parses_outdated_packages() {
        let text = r#"{
            "typescript": {"current": "5.4.5", "wanted": "5.4.5", "latest": "5.6.2", "location": "/usr/lib/node_modules/typescript"},
            "same": {"current": "1.0.0", "latest": "1.0.0"},
            "bad name": {"current": "1.0.0", "latest": "2.0.0"}
        }"#;
        let items = parse_outdated(text).expect("valid json");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].package, "typescript");
        assert_eq!(items[0].installed.as_deref(), Some("5.4.5"));
        assert_eq!(items[0].available, "5.6.2");
        let empty: Vec<super::NpmOutdated> = parse_outdated("[]").expect("array");
        assert_eq!(empty, Vec::new());
    }
}
