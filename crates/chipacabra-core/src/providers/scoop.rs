//! The Scoop provider.
//!
//! Scoop has no JSON status output, so `scoop status` is parsed as a table:
//! name, installed version, latest version and an optional note column.

use std::path::PathBuf;
#[cfg(windows)]
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
};
#[cfg(windows)]
use crate::providers::update_for_package;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Timeout for read-only queries.
#[cfg(windows)]
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for updating one package.
#[cfg(windows)]
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// The Scoop provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scoop;

/// Whether a package name is safe to pass to Scoop.
pub(crate) fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+')
        })
}

/// Root directories where Scoop installs applications.
fn install_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = std::env::var_os("SCOOP") {
        roots.push(PathBuf::from(root));
    } else if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        roots.push(PathBuf::from(home).join("scoop"));
    }
    if let Some(root) = std::env::var_os("SCOOP_GLOBAL") {
        roots.push(PathBuf::from(root));
    } else if let Some(program_data) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(program_data).join("scoop"));
    }
    roots
}

/// Builds application entries from Scoop manifests below the given roots.
pub fn installed_apps_in(roots: &[PathBuf]) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    for root in roots {
        let apps_dir = root.join("apps");
        let Ok(entries) = std::fs::read_dir(&apps_dir) else {
            continue;
        };
        let mut packages: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        packages.sort();
        for package in packages {
            let current = package.join("current");
            let manifest_path = current.join("manifest.json");
            let Ok(text) = std::fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Some(name) = package
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| valid_package(name))
            else {
                continue;
            };
            let version = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|value| {
                    value
                        .get("version")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                });
            let executable = [
                current.join(format!("{name}.exe")),
                root.join("shims").join(format!("{name}.exe")),
            ]
            .into_iter()
            .find(|path| path.is_file());
            apps.push(InstalledApp {
                entry_id: EntryId::new(format!("scoop:{}", name.to_lowercase())),
                name: name.to_owned(),
                publisher: None,
                version: version.as_deref().map(AppVersion::parse),
                reported_versions: ReportedVersions {
                    installer: version,
                    executable: None,
                },
                source: InstallSource::PackageManager,
                install: InstallInfo {
                    location: Some(current),
                    executable,
                    exe: None,
                },
                uninstall: None,
                meta: AppMeta {
                    scoop_package: Some(name.to_owned()),
                    ..AppMeta::default()
                },
            });
        }
    }
    apps
}

/// Scoop packages installed on this machine, discovered from manifests.
pub fn installed_app_packages() -> Vec<InstalledApp> {
    installed_apps_in(&install_roots())
}

/// Removes one Scoop package.
///
/// # Errors
/// Returns [`ProviderError`] when Scoop fails or the package name is invalid.
pub fn uninstall(package: &str) -> Result<(), ProviderError> {
    if !valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "scoop: invalid package name {package:?}"
        )));
    }
    #[cfg(windows)]
    {
        let output = run_scoop(&["uninstall", package], UPDATE_TIMEOUT)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(ProviderError::CommandFailed {
                program: "scoop".to_owned(),
                status: output.status.to_string(),
                stderr: crate::text::decode_console(&output.stderr)
                    .trim()
                    .to_owned(),
            })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = package;
        Err(ProviderError::Unsupported)
    }
}

/// One outdated Scoop package.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(windows, test))]
struct Outdated {
    name: String,
    installed: String,
    available: String,
}

/// Parses `scoop status` output into outdated packages.
#[cfg(any(windows, test))]
fn parse_status(text: &str) -> Vec<Outdated> {
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("Name")
            || line.starts_with('-')
            || line.starts_with("Everything")
            || line.starts_with("Scoop")
            || line.starts_with("WARN")
            || line.starts_with("INFO")
            || line.starts_with("WARN ")
        {
            continue;
        }
        let columns: Vec<&str> = line
            .split("  ")
            .map(str::trim)
            .filter(|column| !column.is_empty())
            .collect();
        if columns.len() < 3 {
            continue;
        }
        let name = columns[0];
        let installed = columns[1];
        let available = columns[2];
        if name.contains(' ') || installed == "Version" || available == "Version" {
            continue;
        }
        if looks_like_divider(line) {
            continue;
        }
        items.push(Outdated {
            name: name.to_owned(),
            installed: installed.to_owned(),
            available: available.to_owned(),
        });
    }
    items
}

/// Whether a line consists only of dashes and spaces.
#[cfg(any(windows, test))]
fn looks_like_divider(line: &str) -> bool {
    line.chars()
        .all(|character| character == '-' || character.is_whitespace())
}

#[cfg(windows)]
fn run_scoop(args: &[&str], timeout: Duration) -> Result<std::process::Output, ProviderError> {
    use std::process::Command;

    let mut command = Command::new("cmd");
    command.args(["/C", "scoop"]).args(args);
    crate::providers::process::run(command, timeout)
}

impl Provider for Scoop {
    fn id(&self) -> &'static str {
        "scoop"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(windows)]
        {
            let Ok(output) = run_scoop(&["status"], CHECK_TIMEOUT) else {
                return ProviderCheck::default();
            };
            let text = crate::text::decode_console(&output.stdout);
            let updates = parse_status(&text)
                .into_iter()
                .map(|item| {
                    update_for_package(
                        "scoop",
                        &item.name,
                        Some(&item.installed),
                        &item.name,
                        &item.available,
                        apps,
                    )
                })
                .collect();
            ProviderCheck {
                updates,
                errors: Vec::new(),
                leftovers: Vec::new(),
                hints: std::collections::BTreeMap::new(),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = apps;
            ProviderCheck::default()
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        #[cfg(windows)]
        {
            if !valid_package(&update.package) {
                return Err(ProviderError::Unavailable(format!(
                    "scoop: invalid package name {:?}",
                    update.package
                )));
            }
            let output = run_scoop(&["update", update.package.as_str()], UPDATE_TIMEOUT)?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "scoop".to_owned(),
                    status: output.status.to_string(),
                    stderr: crate::text::decode_console(&output.stderr)
                        .trim()
                        .to_owned(),
                })
            }
        }
        #[cfg(not(windows))]
        {
            let _ = update;
            Err(ProviderError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{installed_apps_in, parse_status};
    use std::path::PathBuf;

    #[test]
    fn discovers_packages_from_manifests() {
        let root = std::env::temp_dir().join(format!("chipacabra-scoop-{}", std::process::id()));
        let current = root.join("apps").join("ripgrep").join("current");
        std::fs::create_dir_all(&current).expect("scoop dir");
        std::fs::write(current.join("manifest.json"), r#"{"version":"14.1.1"}"#).expect("manifest");
        let apps = installed_apps_in(&[PathBuf::from(&root)]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "ripgrep");
        assert_eq!(
            apps[0].version.as_ref().map(ToString::to_string).as_deref(),
            Some("14.1.1")
        );
        assert_eq!(apps[0].meta.scoop_package.as_deref(), Some("ripgrep"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn parses_scoop_status_table() {
        let text = "\
Name      Installed Version Latest Version Info
----      ----------------- -------------- ----
7zip      24.09             25.01
ripgrep   14.1.0            14.1.1
Everything is up to date.
";
        let items = parse_status(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "7zip");
        assert_eq!(items[0].installed, "24.09");
        assert_eq!(items[0].available, "25.01");
        assert_eq!(items[1].name, "ripgrep");
    }
}
