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

/// MSI properties that avoid Restart Manager waiting on processes it cannot restart.
#[cfg(any(windows, test))]
const MSI_RESTART_ARGS: &str = "MSIRMSHUTDOWN=2 MSIDISABLERMRESTART=1 REBOOT=ReallySuppress";

/// Whether a Chocolatey package directory runs an MSI installer.
#[cfg(any(windows, test))]
fn package_dir_uses_msi(dir: &Path) -> bool {
    let tools = dir.join("tools");
    let Ok(entries) = std::fs::read_dir(tools) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ps1"))
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lower = text.to_ascii_lowercase();
        if lower.contains("filetype") && lower.contains("msi") {
            return true;
        }
    }
    false
}

/// Package ids listed as dependencies in a Chocolatey nuspec.
#[cfg(any(windows, test))]
fn package_dependencies(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let nuspec = entries.flatten().map(|entry| entry.path()).find(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("nuspec"))
    });
    let Some(text) = nuspec.and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("<dependency") {
        rest = &rest[start + "<dependency".len()..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..end];
        if let Some(id_start) = tag.find("id=\"") {
            let value = &tag[id_start + 4..];
            if let Some(id_end) = value.find('"') {
                ids.push(value[..id_end].to_owned());
            }
        }
        rest = &rest[end + 1..];
    }
    ids
}

/// Extra `choco upgrade` arguments for MSI-based packages and meta packages.
#[cfg(any(windows, test))]
fn msi_update_arguments_in(root: &Path, package: &str) -> Vec<String> {
    let lib = root.join("lib");
    let dir = lib.join(package);
    let self_msi = package_dir_uses_msi(&dir);
    let dependency_msi = package_dependencies(&dir)
        .iter()
        .any(|dependency| package_dir_uses_msi(&lib.join(dependency)));
    if !self_msi && !dependency_msi {
        return Vec::new();
    }
    let mut args = vec![format!("--install-arguments={MSI_RESTART_ARGS}")];
    if dependency_msi {
        args.push("--apply-install-arguments-to-dependencies".to_owned());
    }
    args
}

/// Extra `choco upgrade` arguments for the installed package on this machine.
#[cfg(windows)]
fn msi_update_arguments(package: &str) -> Vec<String> {
    install_root().map_or_else(Vec::new, |root| msi_update_arguments_in(&root, package))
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
            let text = crate::text::decode_console(&output.stdout);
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
                    "chocolatey: invalid package name {:?}",
                    update.package
                )));
            }
            let mut args = vec![
                "upgrade".to_owned(),
                update.package.clone(),
                "-y".to_owned(),
                "--no-progress".to_owned(),
                "--limit-output".to_owned(),
            ];
            args.extend(msi_update_arguments(&update.package));
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            run_choco_elevated(&refs, UPDATE_TIMEOUT)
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
    fn adds_msi_restart_arguments_for_direct_and_meta_packages() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-choco-msi-{}", std::process::id()));
        let lib = root.join("lib");
        let install = lib.join("sample.install");
        let meta = lib.join("sample");
        std::fs::create_dir_all(install.join("tools")).expect("install dir");
        std::fs::create_dir_all(&meta).expect("meta dir");
        std::fs::write(
            install.join("tools").join("chocolateyInstall.ps1"),
            "$args = @{ FileType = 'msi'; SilentArgs = '/quiet' }",
        )
        .expect("install script");
        std::fs::write(
            meta.join("sample.nuspec"),
            "<package><metadata><id>sample</id><dependencies><dependency id=\"sample.install\" version=\"[1.0]\" /></dependencies></metadata></package>",
        )
        .expect("meta nuspec");
        let direct = super::msi_update_arguments_in(&root, "sample.install");
        assert_eq!(direct.len(), 1);
        assert!(direct[0].contains("MSIDISABLERMRESTART=1"));
        let via_meta = super::msi_update_arguments_in(&root, "sample");
        assert_eq!(via_meta.len(), 2);
        assert!(via_meta[0].contains("MSIRMSHUTDOWN=2"));
        assert_eq!(via_meta[1], "--apply-install-arguments-to-dependencies");
        let _ = std::fs::remove_dir_all(root);
    }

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
