//! Deciding which updates run through the elevated Windows helper.

use chipacabra_core::model::AppUpdate;
#[cfg(windows)]
use chipacabra_core::model::{InstallSource, InstalledApp};

use super::InstallSummary;

/// Splits selected updates into elevated machine-wide work and direct
/// user-scope work.
pub(super) fn partition_updates(
    updates: &[AppUpdate],
    mode: Option<&str>,
) -> (Vec<AppUpdate>, Vec<AppUpdate>) {
    #[cfg(windows)]
    {
        if mode == Some("never") {
            return (Vec::new(), updates.to_vec());
        }
        updates.iter().cloned().partition(needs_elevation)
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
        (Vec::new(), updates.to_vec())
    }
}

/// Adds another batch summary into the combined result.
pub(super) fn merge_summary(into: &mut InstallSummary, other: InstallSummary) {
    into.succeeded = into.succeeded.saturating_add(other.succeeded);
    into.failed = into.failed.saturating_add(other.failed);
    into.cancelled |= other.cancelled;
    if other.log_path.is_some() {
        into.log_path = other.log_path;
    }
}

/// Whether one host update needs the elevated helper on Windows.
#[cfg(windows)]
fn needs_elevation(update: &AppUpdate) -> bool {
    if !update.scope.is_host() {
        return false;
    }
    match update.provider.as_str() {
        // User-installed tools and per-user installers must keep the user's
        // environment and token. Elevating them breaks PATH lookups, leaves
        // stale per-user registry entries or is rejected by winget.
        "npm" | "nvm" | "cargo" | "pip" | "pipx" | "gem" | "go" | "scoop" | "roblox"
        | "msstore" => false,
        "winget" | "github" => app_is_machine_wide(&update.app),
        _ => true,
    }
}

/// Whether the installed application lives in a machine-wide location.
#[cfg(windows)]
fn app_is_machine_wide(app: &InstalledApp) -> bool {
    if app.source == InstallSource::LocalAppData {
        return false;
    }
    if let Some(key) = app
        .uninstall
        .as_ref()
        .map(|info| info.key.as_str())
        .filter(|key| !key.is_empty())
        .or_else(|| app.entry_id.as_str().strip_prefix("windows-registry:"))
    {
        let upper = key.to_ascii_uppercase();
        if upper.starts_with("HKCU\\") || upper.starts_with("HKEY_CURRENT_USER\\") {
            return false;
        }
        if upper.starts_with("HKLM\\") || upper.starts_with("HKEY_LOCAL_MACHINE\\") {
            return true;
        }
    }
    if let Some(location) = &app.install.location {
        let path = normalized_path(location);
        for variable in ["LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
            if let Some(root) = std::env::var_os(variable) {
                let root = normalized_path(std::path::Path::new(&root));
                if !root.is_empty()
                    && (path == root
                        || path
                            .strip_prefix(&root)
                            .is_some_and(|rest| rest.starts_with('\\')))
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Lowercase path with forward slashes normalized to backslashes.
#[cfg(windows)]
fn normalized_path(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned()
}

#[cfg(all(test, windows))]
mod tests {
    use super::partition_updates;
    use chipacabra_core::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope, UninstallInfo,
    };
    use std::path::PathBuf;

    fn update(provider: &str, app: InstalledApp) -> AppUpdate {
        AppUpdate {
            app,
            package: "Example.App".to_owned(),
            available: "2.0".to_owned(),
            provider: provider.to_owned(),
            source: Some(provider.to_owned()),
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    fn app(source: InstallSource, key: Option<&str>, location: Option<&str>) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new("test:example"),
            name: "Example".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source,
            install: InstallInfo {
                location: location.map(PathBuf::from),
                ..InstallInfo::default()
            },
            uninstall: key.map(|key| UninstallInfo {
                key: key.to_owned(),
                product_code: None,
                command: String::new(),
                quiet_command: None,
            }),
            meta: AppMeta::default(),
        }
    }

    #[test]
    fn keeps_user_scope_updates_out_of_the_elevated_helper() {
        let updates = vec![
            update(
                "winget",
                app(
                    InstallSource::WindowsRegistry,
                    Some(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\FFmpeg"),
                    Some(r"C:\Users\Me\AppData\Local\Microsoft\WinGet\Packages\FFmpeg"),
                ),
            ),
            update("pip", app(InstallSource::PackageManager, None, None)),
            update(
                "roblox",
                app(
                    InstallSource::WindowsRegistry,
                    Some(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\roblox-studio"),
                    Some(r"C:\Users\Me\AppData\Local\Roblox\Versions\version-a"),
                ),
            ),
            update("scoop", app(InstallSource::PackageManager, None, None)),
        ];
        let (elevated, direct) = partition_updates(&updates, Some("auto"));
        assert!(elevated.is_empty());
        assert_eq!(direct.len(), 4);
    }

    #[test]
    fn elevates_machine_scope_packages_only() {
        let updates = vec![
            update(
                "winget",
                app(
                    InstallSource::WindowsRegistry,
                    Some(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\VSCode"),
                    Some(r"C:\Program Files\Microsoft VS Code"),
                ),
            ),
            update(
                "winget",
                app(
                    InstallSource::WindowsRegistry,
                    Some(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\FFmpeg"),
                    None,
                ),
            ),
        ];
        let (elevated, direct) = partition_updates(&updates, Some("auto"));
        assert_eq!(elevated.len(), 1);
        assert_eq!(
            elevated[0].app.uninstall.as_ref().map(|u| u.key.as_str()),
            Some(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\VSCode")
        );
        assert_eq!(direct.len(), 1);
    }

    #[test]
    fn never_mode_runs_everything_directly() {
        let updates = vec![update(
            "winget",
            app(
                InstallSource::WindowsRegistry,
                Some(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\VSCode"),
                None,
            ),
        )];
        let (elevated, direct) = partition_updates(&updates, Some("never"));
        assert!(elevated.is_empty());
        assert_eq!(direct.len(), 1);
    }
}
