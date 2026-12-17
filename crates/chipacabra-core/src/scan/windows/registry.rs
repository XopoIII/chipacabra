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
    EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, UninstallInfo,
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
    let executable = string(&key, "DisplayIcon").and_then(|icon| executable_from_icon(&icon));
    let exe = executable
        .as_deref()
        .filter(|path| path.is_file())
        .and_then(exe::read_exe_meta);

    let installer = string(&key, "DisplayVersion");
    let executable_version = exe.as_ref().and_then(|meta| {
        meta.product_version
            .clone()
            .or_else(|| meta.file_version.clone())
    });
    let version = executable_version
        .as_deref()
        .or(installer.as_deref())
        .map(AppVersion::parse);
    let publisher = string(&key, "Publisher")
        .or_else(|| exe.as_ref().and_then(|meta| meta.company_name.clone()));

    let uninstall = string(&key, "UninstallString").map(|command| UninstallInfo {
        key: key_path.clone(),
        product_code: product_code.clone(),
        command,
        quiet_command: string(&key, "QuietUninstallString"),
    });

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
            location: string(&key, "InstallLocation")
                .map(|location| PathBuf::from(location.trim_matches('"'))),
            executable,
            exe,
        },
        uninstall,

        meta: crate::model::AppMeta::default(),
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{executable_from_icon, product_code};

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
}
