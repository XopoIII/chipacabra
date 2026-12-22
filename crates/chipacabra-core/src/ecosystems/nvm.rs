//! Node versions installed through nvm (and nvm-windows).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

#[cfg(not(windows))]
use super::command::run_optional;
use super::command::{HTTP_TIMEOUT, UPDATE_TIMEOUT, failed, get_text};
#[cfg(windows)]
use super::command::{find_program, run_tool};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage, package_entry_id};

/// Version of Node.js offered by the latest LTS release.
pub(crate) fn fetch_latest_lts() -> Result<String, ProviderError> {
    let body = get_text("https://nodejs.org/dist/index.json", HTTP_TIMEOUT)
        .map_err(|error| ProviderError::Unavailable(format!("nodejs.org: {error}")))?;
    parse_node_index(&body)
        .map_err(|error| ProviderError::Unavailable(format!("nodejs.org: {error}")))?
        .ok_or_else(|| ProviderError::Unavailable("nodejs.org: no LTS release found".to_owned()))
}

/// Parses the Node.js release index and picks the newest LTS version.
pub(crate) fn parse_node_index(text: &str) -> Result<Option<String>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let Some(items) = value.as_array() else {
        return Ok(None);
    };
    let mut best: Option<AppVersion> = None;
    for item in items {
        let lts = item.get("lts");
        let is_lts = lts.is_some_and(|value| {
            value.as_str().is_some_and(|name| !name.is_empty())
                || value.as_bool().is_some_and(|flag| flag)
        });
        let Some(version) = item.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if !is_lts || !valid_version(version) {
            continue;
        }
        let parsed = AppVersion::parse(version);
        if best.as_ref().is_none_or(|current| &parsed > current) {
            best = Some(parsed);
        }
    }
    Ok(best.map(|version| version.as_str().to_owned()))
}

/// Whether a Node version string is safe to pass to nvm commands.
pub(crate) fn valid_version(version: &str) -> bool {
    version.len() <= 64
        && version.strip_prefix('v').is_some_and(|rest| {
            !rest.is_empty()
                && rest.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
                })
        })
}

/// Finds nvm-managed Node directories as `(version, directory)` pairs.
pub(crate) fn version_dirs() -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        if let Some(home) = std::env::var_os("NVM_HOME") {
            roots.push(PathBuf::from(home));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            roots.push(PathBuf::from(appdata).join("nvm"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            roots.push(PathBuf::from(profile).join("nvm"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = std::env::var_os("NVM_DIR") {
            roots.push(PathBuf::from(dir).join("versions").join("node"));
        } else if let Some(home) = std::env::var_os("HOME") {
            roots.push(
                PathBuf::from(home)
                    .join(".nvm")
                    .join("versions")
                    .join("node"),
            );
        }
    }
    version_dirs_in(&roots)
}

/// Scans explicit nvm version roots for version directories.
pub(crate) fn version_dirs_in(roots: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for root in roots {
        if let Some(entries) = read_dirs(root) {
            for (name, path) in entries {
                if valid_version(&name) {
                    found.entry(name).or_insert(path);
                }
            }
        }
        let nested = root.join("versions").join("node");
        if let Some(entries) = read_dirs(&nested) {
            for (name, path) in entries {
                if valid_version(&name) {
                    found.entry(name).or_insert(path);
                }
            }
        }
    }
    found.into_iter().collect()
}

/// Lists subdirectories of `root` without failing on a missing directory.
fn read_dirs(root: &Path) -> Option<Vec<(String, PathBuf)>> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        dirs.push((name.to_owned(), path));
    }
    Some(dirs)
}

/// Path of the node executable inside one version directory.
fn node_program(node_dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let candidate = node_dir.join("node.exe");
    #[cfg(not(windows))]
    let candidate = node_dir.join("bin").join("node");
    candidate.is_file().then_some(candidate)
}

/// Installed Node versions on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    version_dirs()
        .into_iter()
        .map(|(version, dir)| InstalledPackage {
            name: "Node.js".to_owned(),
            entry_id: package_entry_id("nvm", Some(&version), "node"),
            package: "node".to_owned(),
            version: Some(version.clone()),
            target: Some(version),
            executable: node_program(&dir),
            location: Some(dir),
        })
        .collect()
}

/// Checks installed Node versions against the newest LTS release.
pub(crate) fn check() -> EcosystemCheck {
    let versions = version_dirs();
    if versions.is_empty() {
        return EcosystemCheck::default();
    }
    let latest = match fetch_latest_lts() {
        Ok(version) => version,
        Err(error) => {
            return EcosystemCheck {
                updates: Vec::new(),
                errors: vec![error],
            };
        }
    };
    let offered = AppVersion::parse(&latest);
    let mut found = EcosystemCheck::default();
    for (version, dir) in versions {
        if AppVersion::parse(&version) >= offered {
            continue;
        }
        found.updates.push(OutdatedPackage {
            name: "Node.js".to_owned(),
            entry_id: package_entry_id("nvm", Some(&version), "node"),
            package: "node".to_owned(),
            installed: Some(version.clone()),
            available: latest.clone(),
            target: Some(version),
            executable: node_program(&dir),
            location: Some(dir),
        });
    }
    found
}

/// Shell script that installs `new`, keeps global packages from `old` and
/// removes the superseded `old` version so it is not offered for update again.
pub(crate) fn update_script(old: &str, new: &str) -> String {
    format!(
        "export NVM_DIR=\"${{NVM_DIR:-$HOME/.nvm}}\"\n\
         [ -s \"$NVM_DIR/nvm.sh\" ] || exit 127\n\
         . \"$NVM_DIR/nvm.sh\"\n\
         nvm install --reinstall-packages-from={old} {new} || exit $?\n\
         if [ \"$(nvm version default 2>/dev/null)\" = \"{old}\" ]; then\n\
           nvm alias default {new} || exit $?\n\
         fi\n\
         if [ \"$(nvm current 2>/dev/null)\" = \"{old}\" ]; then\n\
           nvm use {new} >/dev/null || exit $?\n\
         fi\n\
         nvm uninstall {old}\n"
    )
}

/// Installs the newer Node version for one nvm-managed installation.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let old =
        update.app.meta.ecosystem_target.as_deref().ok_or_else(|| {
            ProviderError::Unavailable("nvm: missing installed version".to_owned())
        })?;
    if !valid_version(old) || !valid_version(&update.available) {
        return Err(ProviderError::Unavailable(format!(
            "nvm: invalid version {:?} -> {:?}",
            old, update.available
        )));
    }
    if old == update.available {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let program = find_program("nvm")
            .ok_or_else(|| ProviderError::Unavailable("nvm is not available".to_owned()))?;
        let Some(output) = run_tool(&program, &["install", &update.available], UPDATE_TIMEOUT)?
        else {
            return Err(ProviderError::Unavailable(
                "nvm is not available".to_owned(),
            ));
        };
        if output.status.success() {
            let Some(use_output) = run_tool(&program, &["use", &update.available], UPDATE_TIMEOUT)?
            else {
                return Ok(());
            };
            if use_output.status.success() {
                Ok(())
            } else {
                Err(failed("nvm use", &use_output))
            }
        } else {
            Err(failed("nvm install", &output))
        }
    }
    #[cfg(not(windows))]
    {
        let script = update_script(old, &update.available);
        let Some(output) = run_optional("bash", &["-c", &script], UPDATE_TIMEOUT)? else {
            return Err(ProviderError::Unavailable(
                "bash is not available".to_owned(),
            ));
        };
        if output.status.success() {
            Ok(())
        } else {
            Err(failed("nvm install", &output))
        }
    }
}

/// Uninstalls one nvm-managed Node version.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let version =
        update.app.meta.ecosystem_target.as_deref().ok_or_else(|| {
            ProviderError::Unavailable("nvm: missing installed version".to_owned())
        })?;
    if !valid_version(version) {
        return Err(ProviderError::Unavailable(format!(
            "nvm: invalid version {version:?}"
        )));
    }
    #[cfg(windows)]
    {
        let program = find_program("nvm")
            .ok_or_else(|| ProviderError::Unavailable("nvm is not available".to_owned()))?;
        let Some(output) = run_tool(&program, &["uninstall", version], UPDATE_TIMEOUT)? else {
            return Err(ProviderError::Unavailable(
                "nvm is not available".to_owned(),
            ));
        };
        if output.status.success() {
            Ok(())
        } else {
            Err(failed("nvm uninstall", &output))
        }
    }
    #[cfg(not(windows))]
    {
        let script = format!(
            "export NVM_DIR=\"${{NVM_DIR:-$HOME/.nvm}}\"\n\
             [ -s \"$NVM_DIR/nvm.sh\" ] || exit 127\n\
             . \"$NVM_DIR/nvm.sh\"\n\
             nvm uninstall {version}\n"
        );
        let Some(output) = run_optional("bash", &["-c", &script], UPDATE_TIMEOUT)? else {
            return Err(ProviderError::Unavailable(
                "bash is not available".to_owned(),
            ));
        };
        if output.status.success() {
            Ok(())
        } else {
            Err(failed("nvm uninstall", &output))
        }
    }
}

/// Command preview for one nvm uninstall.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map(|version| format!("nvm uninstall {version}"))
}

#[cfg(test)]
mod tests {
    use super::{parse_node_index, update_script, valid_version, version_dirs_in};
    use std::path::PathBuf;

    #[test]
    fn picks_the_newest_lts_release() {
        let text = r#"[
            {"version":"v25.1.0","lts":false},
            {"version":"v24.11.0","lts":"Krypton"},
            {"version":"v22.21.1","lts":"Jod"},
            {"version":"v20.19.0","lts":false}
        ]"#;
        assert_eq!(
            parse_node_index(text).expect("valid index").as_deref(),
            Some("v24.11.0")
        );
        assert_eq!(parse_node_index("[]").expect("empty"), None);
    }

    #[test]
    fn scans_nvm_version_directories() {
        let root = std::env::temp_dir().join(format!("chipacabra-nvm-{}", std::process::id()));
        let node = root.join("v22.1.0");
        std::fs::create_dir_all(&node).expect("dir");
        std::fs::write(root.join("not-a-version"), "x").expect("file");
        let dirs = version_dirs_in(&[PathBuf::from(&root)]);
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].0, "v22.1.0");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validates_versions_and_builds_update_script() {
        assert!(valid_version("v20.11.0"));
        assert!(!valid_version("20.11.0"));
        assert!(!valid_version("v20;rm -rf /"));
        let script = update_script("v20.11.0", "v22.12.0");
        assert!(script.contains("nvm install --reinstall-packages-from=v20.11.0 v22.12.0"));
        assert!(script.contains("nvm alias default v22.12.0"));
        assert!(script.contains("nvm use v22.12.0"));
        assert!(script.contains("nvm uninstall v20.11.0"));
    }
}
