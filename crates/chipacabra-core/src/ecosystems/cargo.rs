//! Cargo-installed binaries and crates.io update checks.

use std::path::{Path, PathBuf};

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{HTTP_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, get_text, run_tool};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// One crate installed with `cargo install`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CrateInstall {
    /// Crate name.
    pub(crate) name: String,
    /// Installed version.
    pub(crate) version: String,
    /// Cargo source string, when recorded.
    pub(crate) source: Option<String>,
}

/// Cargo home directory (`CARGO_HOME` or `~/.cargo`).
fn cargo_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("CARGO_HOME") {
        return Some(PathBuf::from(home));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".cargo"))
}

/// Reads installed crates from the Cargo metadata files on the host.
pub(crate) fn read_metadata() -> Vec<CrateInstall> {
    let Some(home) = cargo_home() else {
        return Vec::new();
    };
    read_metadata_in(&home)
}

/// Reads installed crates from `.crates2.json` or `.crates.toml` in `home`.
pub(crate) fn read_metadata_in(home: &Path) -> Vec<CrateInstall> {
    let json = home.join(".crates2.json");
    if let Ok(text) = std::fs::read_to_string(&json) {
        return parse_crates_metadata(&text);
    }
    let toml = home.join(".crates.toml");
    match std::fs::read_to_string(toml) {
        Ok(text) => parse_crates_metadata(&text),
        Err(_) => Vec::new(),
    }
}

/// Parses `.crates2.json` or `.crates.toml` metadata.
pub(crate) fn parse_crates_metadata(text: &str) -> Vec<CrateInstall> {
    let trimmed = text.trim();
    let keys: Vec<String> = if trimmed.starts_with('{') {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return Vec::new();
        };
        value
            .get("installs")
            .and_then(serde_json::Value::as_object)
            .map_or_else(Vec::new, |installs| installs.keys().cloned().collect())
    } else {
        parse_toml_keys(trimmed)
    };
    let mut installs: Vec<CrateInstall> = keys
        .iter()
        .filter_map(|key| parse_install_key(key))
        .collect();
    installs.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then(left.version.cmp(&right.version))
    });
    installs
        .dedup_by(|later, earlier| later.name == earlier.name && later.version == earlier.version);
    installs
}

/// Extracts keys from the `[v1]` table of `.crates.toml`.
fn parse_toml_keys(text: &str) -> Vec<String> {
    let Ok(value) = toml::from_str::<toml::Value>(text) else {
        return Vec::new();
    };
    value
        .get("v1")
        .and_then(toml::Value::as_table)
        .map_or_else(Vec::new, |table| table.keys().cloned().collect())
}

/// Parses one `"name version (source)"` metadata key.
pub(crate) fn parse_install_key(key: &str) -> Option<CrateInstall> {
    let key = key.trim();
    let mut fields = key.splitn(3, char::is_whitespace);
    let name = fields.next()?.trim();
    let version = fields.next()?.trim();
    let source = fields.next().map(str::trim).filter(|rest| !rest.is_empty());
    if !valid_crate_name(name) || version.is_empty() {
        return None;
    }
    let source = source.map(|rest| {
        rest.strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
            .unwrap_or(rest)
            .trim()
            .to_owned()
    });
    Some(CrateInstall {
        name: name.to_owned(),
        version: version.to_owned(),
        source,
    })
}

/// Whether a crate name is safe to pass to Cargo and the crates.io API.
pub(crate) fn valid_crate_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('-')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
}

/// Target identifier for a Cargo install: `None` for crates.io, source otherwise.
fn crate_target(source: Option<&str>) -> Option<String> {
    match source {
        None => None,
        Some(source)
            if source.contains("crates.io") || source.contains("rust-lang/crates.io-index") =>
        {
            None
        }
        Some(source) => Some(source.to_owned()),
    }
}

/// Parses the latest version from the crates.io crate document.
pub(crate) fn parse_latest_version(text: &str) -> Result<Option<String>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let latest = value
        .get("crate")
        .and_then(|entry| {
            entry
                .get("max_stable_version")
                .and_then(serde_json::Value::as_str)
                .filter(|version| !version.trim().is_empty())
                .or_else(|| {
                    entry
                        .get("max_version")
                        .and_then(serde_json::Value::as_str)
                        .filter(|version| !version.trim().is_empty())
                })
        })
        .map(str::to_owned);
    Ok(latest)
}

/// Installed crates on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    installed_from(read_metadata())
}

/// Converts parsed Cargo metadata into inventory rows.
pub(crate) fn installed_from(installs: Vec<CrateInstall>) -> Vec<InstalledPackage> {
    installs
        .into_iter()
        .map(|install| InstalledPackage {
            name: install.name.clone(),
            entry_id: package_entry_id(
                "cargo",
                crate_target(install.source.as_deref()).as_deref(),
                &install.name,
            ),
            package: install.name,
            version: Some(install.version),
            target: crate_target(install.source.as_deref()),
            location: None,
            executable: None,
        })
        .collect()
}

/// Checks registry-installed crates against crates.io.
pub(crate) fn check() -> EcosystemCheck {
    check_installs(read_metadata())
}

/// Checks parsed Cargo installs against crates.io.
pub(crate) fn check_installs(installs: Vec<CrateInstall>) -> EcosystemCheck {
    let mut found = EcosystemCheck::default();
    for install in installs {
        if crate_target(install.source.as_deref()).is_some() {
            continue;
        }
        let url = format!("https://crates.io/api/v1/crates/{}", install.name);
        let body = match get_text(&url, HTTP_TIMEOUT) {
            Ok(body) => body,
            Err(error) if error.contains("HTTP 404") => continue,
            Err(error) => {
                found.errors.push(ProviderError::Unavailable(format!(
                    "crates.io {}: {error}",
                    install.name
                )));
                break;
            }
        };
        let Ok(Some(available)) = parse_latest_version(&body) else {
            continue;
        };
        if AppVersion::parse(&install.version) >= AppVersion::parse(&available) {
            continue;
        }
        found.updates.push(OutdatedPackage {
            name: install.name.clone(),
            entry_id: package_entry_id("cargo", None, &install.name),
            package: install.name,
            installed: Some(install.version),
            available,
            target: None,
            location: None,
            executable: None,
        });
    }
    found
}

/// Reinstalls one crate at its latest version.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_crate_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "cargo: invalid crate name {name:?}"
        )));
    }
    let program = find_program("cargo")
        .ok_or_else(|| ProviderError::Unavailable("cargo is not available".to_owned()))?;
    let target = update.app.meta.ecosystem_target.as_deref();
    let mut args: Vec<String> = vec!["install".to_owned(), "--force".to_owned()];
    if let Some(target) = target {
        if let Some(url) = target.strip_prefix("git+") {
            let url = url.split('#').next().unwrap_or(url);
            args.push("--git".to_owned());
            args.push(url.to_owned());
        } else {
            return Err(ProviderError::Unavailable(format!(
                "cargo: source {target:?} cannot be updated automatically"
            )));
        }
    }
    args.push(name.to_owned());
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(output) = run_tool(&program, &borrowed, UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "cargo is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("cargo install", &output))
    }
}

/// Removes one installed crate.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let name = update.package.as_str();
    if !valid_crate_name(name) {
        return Err(ProviderError::Unavailable(format!(
            "cargo: invalid crate name {name:?}"
        )));
    }
    let program = find_program("cargo")
        .ok_or_else(|| ProviderError::Unavailable("cargo is not available".to_owned()))?;
    let Some(output) = run_tool(&program, &["uninstall", name], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable(
            "cargo is not available".to_owned(),
        ));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("cargo uninstall", &output))
    }
}

/// Command preview for uninstalling one crate.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    Some(format!("cargo uninstall {}", update.package))
}

#[cfg(test)]
mod tests {
    use super::{parse_crates_metadata, parse_install_key, parse_latest_version};

    #[test]
    fn parses_json_and_toml_metadata() {
        let json = r#"{"installs":{
            "ripgrep 14.1.1 (registry+https://github.com/rust-lang/crates.io-index)":{"bins":["rg"]},
            "cargo-edit 0.12.0 (git+https://github.com/killercup/cargo-edit#abc)":{"bins":["cargo-add"]}
        }}"#;
        let installs = parse_crates_metadata(json);
        assert_eq!(installs.len(), 2);
        assert_eq!(installs[0].name, "cargo-edit");
        assert!(
            installs[0]
                .source
                .as_deref()
                .is_some_and(|s| s.starts_with("git+"))
        );
        assert_eq!(installs[1].name, "ripgrep");
        let toml = "[v1]\n\"fd 10.2.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"fd\"]\n";
        let installs = parse_crates_metadata(toml);
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].name, "fd");
        assert_eq!(installs[0].version, "10.2.0");
    }

    #[test]
    fn parses_install_keys_and_latest_version() {
        let item = parse_install_key("foo 1.2.3").expect("bare key");
        assert_eq!(item.source, None);
        assert!(parse_install_key("-bad 1.0").is_none());
        let body = r#"{"crate":{"max_stable_version":"2.0.0","max_version":"2.1.0-rc.1"}}"#;
        assert_eq!(
            parse_latest_version(body).expect("json").as_deref(),
            Some("2.0.0")
        );
        let prerelease = r#"{"crate":{"max_stable_version":null,"max_version":"0.1.0-alpha"}}"#;
        assert_eq!(
            parse_latest_version(prerelease).expect("json").as_deref(),
            Some("0.1.0-alpha")
        );
    }
}
