//! The Windows uninstall registry.
//!
//! Entries live under four locations: HKLM and HKCU crossed with the 64-bit
//! and 32-bit (`WOW6432Node`) views. Entries without a display name and
//! installer components (`SystemComponent`, patches, parent-key children) are
//! skipped: a survey of a real machine showed most registry rows are
//! components, not applications.

use std::path::PathBuf;

use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

use crate::model::{
    EntryId, ExeMeta, InstallInfo, InstallSource, InstalledApp, ReportedVersions, UninstallInfo,
};
use crate::scan::normalize;
use crate::scan::windows::exe;
use crate::version::AppVersion;

/// Registry paths holding uninstall entries, tried in both hives.
const UNINSTALL_PATHS: [&str; 2] = [
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
];

/// Prefix of every [`EntryId`] produced by this scanner.
const ID_PREFIX: &str = "windows-registry:";

/// Reads every uninstall entry visible to the current user.
pub(super) fn installed_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    for (hive_name, hive) in [("HKLM", LOCAL_MACHINE), ("HKCU", CURRENT_USER)] {
        for path in UNINSTALL_PATHS {
            let full_path = format!("{hive_name}\\{path}");
            let Ok(key) = hive.open(path) else {
                continue;
            };
            let Ok(subkeys) = key.keys() else {
                continue;
            };
            for subkey in subkeys {
                if let Some(app) = read_entry(&key, &full_path, &subkey) {
                    apps.push(app);
                }
            }
        }
    }
    apps
}

/// Reads one uninstall subkey, or `None` when it is not a real application.
fn read_entry(parent: &Key, parent_path: &str, subkey: &str) -> Option<InstalledApp> {
    let key = parent.open(subkey).ok()?;
    let name = string(&key, "DisplayName")?;
    if is_component(&key) {
        return None;
    }

    let key_path = format!("{parent_path}\\{subkey}");
    let product_code = product_code(subkey);
    let location =
        string(&key, "InstallLocation").map(|location| PathBuf::from(location.trim_matches('"')));
    let (executable, roblox_product) =
        match string(&key, "DisplayIcon").and_then(|icon| executable_from_icon(&icon)) {
            Some(path) => {
                let (path, replaced) = product_executable(path);
                let (path, replaced) = if replaced {
                    (path, true)
                } else {
                    resolve_helper_executable(path, &name, location.as_deref())
                };
                (Some(path), replaced)
            }
            None => (None, false),
        };
    let exe = executable
        .as_deref()
        .filter(|path| path.is_file())
        .and_then(exe::read_exe_meta)
        .map(|mut meta| {
            if roblox_product {
                normalize_meta_versions(&mut meta);
            }
            meta
        });

    let installer = string(&key, "DisplayVersion");
    let executable_version = exe.as_ref().and_then(|meta| {
        meta.product_version
            .clone()
            .or_else(|| meta.file_version.clone())
    });
    let version = select_version(installer.as_deref(), executable_version.as_deref());
    let publisher = string(&key, "Publisher")
        .or_else(|| exe.as_ref().and_then(|meta| meta.company_name.clone()));

    let uninstall = string(&key, "UninstallString").map(|command| UninstallInfo {
        key: key_path.clone(),
        product_code: product_code.clone(),
        command,
        quiet_command: string(&key, "QuietUninstallString"),
    });
    let orphaned = is_orphaned(
        location.as_deref(),
        executable.as_deref(),
        uninstall.as_ref(),
    );
    let meta = crate::model::AppMeta {
        orphaned,
        ..crate::model::AppMeta::default()
    };

    Some(InstalledApp {
        entry_id: EntryId::new(format!("{ID_PREFIX}{}", key_path.to_lowercase())),
        name,
        publisher,
        version,
        reported_versions: ReportedVersions {
            installer,
            executable: executable_version,
        },
        source: InstallSource::WindowsRegistry,
        install: InstallInfo {
            location,
            executable,
            exe,
        },
        uninstall,
        meta,
    })
}

/// Whether recorded installation paths exist, treating empty directories as missing.
fn path_present(path: &std::path::Path) -> bool {
    if path.is_dir() {
        std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some())
    } else {
        path.exists()
    }
}

/// Whether an uninstall entry is orphaned: every recorded application path is gone.
fn is_orphaned(
    location: Option<&std::path::Path>,
    executable: Option<&std::path::Path>,
    uninstall: Option<&UninstallInfo>,
) -> bool {
    let mut evidence: Vec<PathBuf> = Vec::new();
    if let Some(path) = location {
        evidence.push(path.to_path_buf());
    }
    if let Some(path) = executable {
        evidence.push(path.to_path_buf());
    }
    if let Some(info) = uninstall {
        for command in [Some(info.command.as_str()), info.quiet_command.as_deref()]
            .into_iter()
            .flatten()
        {
            if let Some(program) = command_program(command)
                && !is_system_tool(&program)
            {
                evidence.push(program);
            }
        }
    }
    !evidence.is_empty() && !evidence.iter().any(|path| path_present(path))
}

/// Extracts an absolute program path from an uninstall command line.
fn command_program(command: &str) -> Option<PathBuf> {
    let program = crate::providers::process::split_args(command)
        .into_iter()
        .next()?;
    let path = PathBuf::from(program);
    path.is_absolute().then_some(path)
}

/// Whether a program is a Windows tool that does not prove an app is installed.
fn is_system_tool(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "msiexec"
                    | "msiexec.exe"
                    | "rundll32.exe"
                    | "cmd.exe"
                    | "powershell.exe"
                    | "pwsh.exe"
            )
        })
}

/// Whether the entry is an installer component rather than an application.
fn is_component(key: &Key) -> bool {
    if key.get_u32("SystemComponent").is_ok_and(|value| value == 1) {
        return true;
    }
    if string(key, "ParentKeyName").is_some() {
        return true;
    }
    string(key, "ReleaseType").is_some_and(|release| {
        matches!(
            release.to_ascii_lowercase().as_str(),
            "update" | "hotfix" | "security update" | "servicepack"
        )
    })
}

/// Reads a string value, treating empty values as absent.
fn string(key: &Key, name: &str) -> Option<String> {
    key.get_string(name)
        .ok()
        .and_then(|value| normalize::non_empty(&value))
}

/// The MSI product code, when the subkey name is a GUID.
fn product_code(subkey: &str) -> Option<String> {
    let guid = subkey.strip_prefix('{')?.strip_suffix('}')?;
    let valid = guid.len() == 36 && guid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    valid.then(|| subkey.to_ascii_uppercase())
}

/// Extracts the executable from a `DisplayIcon` value.
///
/// The value is an icon path with an optional `,index` suffix, sometimes
/// quoted: `"C:\App\app.exe",0`.
fn executable_from_icon(raw: &str) -> Option<PathBuf> {
    let without_index = match raw.rsplit_once(',') {
        Some((left, right)) if right.trim().parse::<u32>().is_ok() => left,
        _ => raw,
    };
    let path = without_index.trim().trim_matches('"').trim();
    path.to_ascii_lowercase()
        .ends_with(".exe")
        .then(|| PathBuf::from(path))
}

/// Roblox registers its bootstrapper as `DisplayIcon`; the actual product
/// binary is the sibling `Roblox*Beta.exe` in the same version directory.
fn product_executable(path: PathBuf) -> (PathBuf, bool) {
    let replacement = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| {
            if name.eq_ignore_ascii_case("RobloxPlayerInstaller.exe") {
                Some("RobloxPlayerBeta.exe")
            } else if name.eq_ignore_ascii_case("RobloxStudioInstaller.exe") {
                Some("RobloxStudioBeta.exe")
            } else {
                None
            }
        });
    let Some(replacement) = replacement else {
        return (path, false);
    };
    let candidate = path.with_file_name(replacement);
    if candidate.is_file() {
        (candidate, true)
    } else {
        (path, false)
    }
}

/// Replaces a Qt maintenance or uninstaller icon path with the real app binary.
fn resolve_helper_executable(
    path: PathBuf,
    display_name: &str,
    location: Option<&std::path::Path>,
) -> (PathBuf, bool) {
    if !is_helper_executable(&path) {
        return (path, false);
    }
    let Some(dir) = location
        .filter(|dir| dir.is_dir())
        .or_else(|| path.parent())
    else {
        return (path, false);
    };
    let wanted = normalize::name(display_name);
    let dir_name = dir
        .file_name()
        .map_or_else(String::new, |name| normalize::name(&name.to_string_lossy()));
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (path, false);
    };
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|candidate| {
            candidate.is_file()
                && candidate
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
                && !is_helper_executable(candidate)
        })
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .find(|candidate| {
            let stem = candidate
                .file_stem()
                .map_or_else(String::new, |stem| normalize::name(&stem.to_string_lossy()));
            (!wanted.is_empty() && stem == wanted) || (!dir_name.is_empty() && stem == dir_name)
        })
        .map_or((path, false), |candidate| (candidate, true))
}

/// Whether a path names a maintenance tool or uninstaller rather than the app.
fn is_helper_executable(path: &std::path::Path) -> bool {
    let Some(name) = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return false;
    };
    name == "maintenancetool.exe"
        || name == "setup.exe"
        || name == "update.exe"
        || name == "installer.exe"
        || name.starts_with("unins")
        || name.starts_with("uninstall")
}

/// Chooses the newest version reported by the registry or the executable.
fn select_version(installer: Option<&str>, executable: Option<&str>) -> Option<AppVersion> {
    match (installer, executable) {
        (Some(installer), Some(executable)) => {
            let installer = AppVersion::parse(installer);
            let executable = AppVersion::parse(executable);
            Some(if executable > installer {
                executable
            } else {
                installer
            })
        }
        (Some(installer), None) => Some(AppVersion::parse(installer)),
        (None, Some(executable)) => Some(AppVersion::parse(executable)),
        (None, None) => None,
    }
}

/// Converts `0, 740, 19, 7400003` style versions to dot-separated form.
fn normalize_meta_versions(meta: &mut ExeMeta) {
    for value in [&mut meta.file_version, &mut meta.product_version] {
        if let Some(raw) = value.as_deref()
            && raw.contains(',')
        {
            let parts: Vec<&str> = raw
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            if !parts.is_empty() {
                *value = Some(parts.join("."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        executable_from_icon, is_orphaned, normalize_meta_versions, product_code,
        product_executable, resolve_helper_executable, select_version,
    };
    use crate::model::{ExeMeta, UninstallInfo};
    use std::path::Path;

    #[test]
    fn recognizes_msi_product_codes() {
        assert_eq!(
            product_code("{23170F69-40C1-2702-2401-000001000000}").as_deref(),
            Some("{23170F69-40C1-2702-2401-000001000000}")
        );
        assert_eq!(product_code("7-Zip"), None);
        assert_eq!(product_code("{not-a-guid}"), None);
    }

    #[test]
    fn extracts_executables_from_display_icons() {
        assert_eq!(
            executable_from_icon(r#""C:\App\app.exe",0"#),
            Some(PathBuf::from(r"C:\App\app.exe"))
        );
        assert_eq!(
            executable_from_icon(r"C:\App\app.exe"),
            Some(PathBuf::from(r"C:\App\app.exe"))
        );
        assert_eq!(executable_from_icon(r"C:\App\icon.ico"), None);
    }

    #[test]
    fn prefers_the_roblox_product_binary_over_the_bootstrapper() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-roblox-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let installer = root.join("RobloxStudioInstaller.exe");
        let product = root.join("RobloxStudioBeta.exe");
        std::fs::write(&installer, b"").expect("installer file");
        let (chosen, replaced) = product_executable(installer.clone());
        assert_eq!(chosen, installer);
        assert!(!replaced);
        std::fs::write(&product, b"").expect("product file");
        let (chosen, replaced) = product_executable(installer);
        assert_eq!(chosen, product);
        assert!(replaced);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolves_qt_maintenance_tool_to_product_executable() {
        let root = std::env::temp_dir().join(format!("chipacabra-qt-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let helper = root.join("maintenancetool.exe");
        let product = root.join("AmneziaVPN.exe");
        std::fs::write(&helper, b"").expect("helper file");
        let (unchanged, replaced) =
            resolve_helper_executable(helper.clone(), "AmneziaVPN", Some(&root));
        assert_eq!(unchanged, helper);
        assert!(!replaced);
        std::fs::write(&product, b"").expect("product file");
        let (resolved, replaced) = resolve_helper_executable(helper, "AmneziaVPN", Some(&root));
        assert_eq!(resolved, product);
        assert!(replaced);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn selects_the_newer_reported_version() {
        let version = select_version(Some("5.1.1.10"), Some("4.8.1.0")).expect("version");
        assert_eq!(version.as_str(), "5.1.1.10");
        let version = select_version(Some("1.0"), Some("2.0")).expect("version");
        assert_eq!(version.as_str(), "2.0");
        assert_eq!(select_version(None, None), None);
    }

    #[test]
    fn normalizes_comma_separated_versions() {
        let mut meta = ExeMeta {
            product_name: None,
            company_name: None,
            file_description: None,
            file_version: Some("1.2.3".to_owned()),
            product_version: Some("0, 740, 19, 7400003".to_owned()),
        };
        normalize_meta_versions(&mut meta);
        assert_eq!(meta.product_version.as_deref(), Some("0.740.19.7400003"));
        assert_eq!(meta.file_version.as_deref(), Some("1.2.3"));
    }

    #[test]
    fn detects_orphaned_entries_when_all_recorded_files_are_missing() {
        let temp =
            std::env::temp_dir().join(format!("chipacabra-orphan-test-{}", std::process::id()));
        let missing = temp.join("missing.exe");
        let info = |command: &str| UninstallInfo {
            key: "HKLM\\Uninstall\\test".to_owned(),
            product_code: None,
            command: command.to_owned(),
            quiet_command: None,
        };
        assert!(is_orphaned(Some(&missing), None, None));
        assert!(!is_orphaned(None, None, None));
        assert!(!is_orphaned(None, None, Some(&info("MsiExec.exe /X{ABC}"))));
        assert!(is_orphaned(
            Some(&missing),
            Some(&missing),
            Some(&info(r#""C:\Gone\unins000.exe" /SILENT"#))
        ));
        assert!(!is_orphaned(
            Some(Path::new(env!("CARGO_MANIFEST_DIR"))),
            Some(&missing),
            None
        ));
        let _ = temp;
    }
}
