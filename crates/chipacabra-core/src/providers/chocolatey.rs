//! The Chocolatey provider backed by `choco outdated -r`.

use std::path::{Path, PathBuf};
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

/// The Chocolatey provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Chocolatey;

/// Whether a package id is safe to pass to Chocolatey.
pub(crate) fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+')
        })
}

/// Default Chocolatey installation root.
fn install_root() -> Option<PathBuf> {
    std::env::var_os("ChocolateyInstall")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("ProgramData").map(|root| PathBuf::from(root).join("chocolatey"))
        })
}

/// Extracts the text of the first `<tag>` element.
fn xml_tag(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    let value = text[start..end].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Builds application entries from the Chocolatey `lib` directory.
pub fn installed_apps_in(lib: &Path) -> Vec<InstalledApp> {
    let Ok(entries) = std::fs::read_dir(lib) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    let mut apps = Vec::new();
    for dir in dirs {
        let nuspec = std::fs::read_dir(&dir).ok().and_then(|entries| {
            entries.flatten().map(|entry| entry.path()).find(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("nuspec"))
            })
        });
        let text = nuspec
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let dir_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let id = xml_tag(&text, "id").unwrap_or_else(|| dir_name.clone());
        if !valid_package(&id) {
            continue;
        }
        let version = xml_tag(&text, "version");
        let name = xml_tag(&text, "title").unwrap_or_else(|| id.clone());
        let publisher = xml_tag(&text, "authors");
        apps.push(InstalledApp {
            entry_id: EntryId::new(format!("chocolatey:{}", id.to_lowercase())),
            name,
            publisher,
            version: version.as_deref().map(AppVersion::parse),
            reported_versions: ReportedVersions {
                installer: version,
                executable: None,
            },
            source: InstallSource::PackageManager,
            install: InstallInfo {
                location: Some(dir),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta: AppMeta {
                chocolatey_package: Some(id),
                ..AppMeta::default()
            },
        });
    }
    apps
}

/// Chocolatey packages installed on this machine, discovered from `lib`.
pub fn installed_app_packages() -> Vec<InstalledApp> {
    let Some(root) = install_root() else {
        return Vec::new();
    };
    installed_apps_in(&root.join("lib"))
}

/// Runs Chocolatey elevated through one UAC prompt.
#[cfg(windows)]
fn run_choco_elevated(args: &[&str], timeout: Duration) -> Result<(), ProviderError> {
    let command = args
        .iter()
        .map(|arg| format!("'{}'", arg.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n& choco {command}\nif ($LASTEXITCODE -ne 0) {{ throw \"choco failed with exit code $LASTEXITCODE\" }}"
    );
    crate::elevate::run_script(&script, timeout)
        .map(|_| ())
        .map_err(|error| ProviderError::Unavailable(format!("chocolatey: {error}")))
}

/// Removes one Chocolatey package with administrator rights.
///
/// # Errors
/// Returns [`ProviderError`] when Chocolatey fails or the package name is invalid.
pub fn uninstall(package: &str) -> Result<(), ProviderError> {
    if !valid_package(package) {
        return Err(ProviderError::Unavailable(format!(
            "chocolatey: invalid package name {package:?}"
        )));
    }
    #[cfg(windows)]
    {
        run_choco_elevated(
            &[
                "uninstall",
                package,
                "-y",
                "--no-progress",
                "--limit-output",
            ],
            UPDATE_TIMEOUT,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = package;
        Err(ProviderError::Unsupported)
    }
}

/// One outdated Chocolatey package.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(windows, test))]
struct Outdated {
    name: String,
    installed: String,
    available: String,
}

/// Parses `choco outdated -r` output (`name|current|available|pinned`).
#[cfg(any(windows, test))]
fn parse_outdated(text: &str) -> Vec<Outdated> {
    let mut items = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let columns: Vec<&str> = line.split('|').map(str::trim).collect();
        if columns.len() < 3 {
            continue;
        }
        let name = columns[0];
        let installed = columns[1];
        let available = columns[2];
        let pinned = columns
            .get(3)
            .is_some_and(|value| value.eq_ignore_ascii_case("true"));
        if name.is_empty() || installed.is_empty() || available.is_empty() || pinned {
            continue;
        }
        if name.eq_ignore_ascii_case("name") {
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

impl Provider for Chocolatey {
    fn id(&self) -> &'static str {
        "chocolatey"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(windows)]
        {
            let Ok(output) = crate::providers::process::run_command(
                "choco",
                &["outdated", "-r", "--no-progress"],
                CHECK_TIMEOUT,
            ) else {
                return ProviderCheck::default();
            };
            let text = String::from_utf8_lossy(&output.stdout);
            let updates = parse_outdated(&text)
                .into_iter()
                .map(|item| {
                    update_for_package(
                        "chocolatey",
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
                    "chocolatey: invalid package name {:?}",
                    update.package
                )));
            }
            run_choco_elevated(
                &[
                    "upgrade",
                    update.package.as_str(),
                    "-y",
                    "--no-progress",
                    "--limit-output",
                ],
                UPDATE_TIMEOUT,
            )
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
    use super::{installed_apps_in, parse_outdated};

    #[test]
    fn discovers_packages_from_lib_nuspecs() {
        let root = std::env::temp_dir().join(format!("chipacabra-choco-{}", std::process::id()));
        let pkg = root.join("7zip");
        std::fs::create_dir_all(&pkg).expect("choco dir");
        std::fs::write(
            pkg.join("7zip.nuspec"),
            "<package><metadata><id>7zip</id><version>25.01</version><title>7-Zip</title><authors>Igor Pavlov</authors></metadata></package>",
        )
        .expect("nuspec");
        let apps = installed_apps_in(&root);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "7-Zip");
        assert_eq!(apps[0].publisher.as_deref(), Some("Igor Pavlov"));
        assert_eq!(apps[0].meta.chocolatey_package.as_deref(), Some("7zip"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn parses_choco_outdated_lines_and_skips_pinned() {
        let text = "\
7zip|24.09|25.01|false
git|2.40.0|2.45.0|false
pinned-tool|1.0|2.0|true
";
        let items = parse_outdated(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "7zip");
        assert_eq!(items[0].installed, "24.09");
        assert_eq!(items[0].available, "25.01");
        assert_eq!(items[1].name, "git");
    }
}
