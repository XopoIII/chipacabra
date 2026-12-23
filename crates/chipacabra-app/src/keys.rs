//! Stable keys and display helpers shared by every frontend.

use chipacabra_core::model::{AppUpdate, InstallSource, InstalledApp, Scope};
use chipacabra_core::ops;

/// Key identifying one offered update across caches and frontends.
pub fn update_key(update: &AppUpdate) -> String {
    let target = update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map_or_default(|target| format!("@{target}"));
    match &update.scope {
        Scope::Host => format!("{}:{}{target}", update.provider, update.package),
        Scope::Wsl { distro } => format!(
            "{}:{distro}:{}:{}{target}",
            update.provider,
            update.source.as_deref().unwrap_or(""),
            update.package
        ),
    }
}

/// Key identifying one up-to-date managed application.
pub fn up_to_date_key(provider: &str, source: Option<&str>, entry_id: &str) -> String {
    format!("uptodate:{provider}:{}", source.unwrap_or(entry_id))
}

/// Builds a synthetic [`AppUpdate`] from an up-to-date app for uninstall flows.
pub fn up_to_date_as_update(item: &ops::UpToDateApp) -> AppUpdate {
    let package = item
        .source
        .clone()
        .or_else(|| item.app.meta.ecosystem_package.clone())
        .or_else(|| item.app.meta.cask_token.clone())
        .or_else(|| item.app.meta.formula.clone())
        .or_else(|| item.app.meta.scoop_package.clone())
        .or_else(|| item.app.meta.chocolatey_package.clone())
        .or_else(|| item.app.meta.macports_port.clone())
        .unwrap_or_else(|| item.app.name.clone());
    let available = item
        .app
        .version
        .as_ref()
        .map_or_default(ToString::to_string);
    AppUpdate {
        app: item.app.clone(),
        package,
        available,
        provider: item.provider.clone(),
        source: item.source.clone(),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Human-readable label describing how an installed application was discovered.
pub fn install_source_label(source: InstallSource) -> &'static str {
    match source {
        InstallSource::WindowsRegistry => "Windows Registry",
        InstallSource::ProgramFiles => "Program Files",
        InstallSource::LocalAppData => "LocalAppData",
        InstallSource::MacApplication => "macOS Application",
        InstallSource::MacAppStore => "Mac App Store",
        InstallSource::HomebrewCask => "Homebrew Cask",
        InstallSource::PkgInstaller => "macOS Package",
        InstallSource::AppxPackage => "Windows AppX",
        InstallSource::PackageManager => "Package Manager",
        InstallSource::WslPackage => "WSL Package",
        InstallSource::Driver => "Windows Driver",
        InstallSource::LinuxDesktopEntry => "Desktop Entry",
        InstallSource::Flatpak => "Flatpak",
        InstallSource::Snap => "Snap",
        InstallSource::SystemPackage => "System Package",
        _ => "Installed",
    }
}

/// Best filesystem path representing where an application is installed.
pub fn install_path(app: &InstalledApp) -> Option<String> {
    app.install
        .location
        .as_ref()
        .or(app.meta.bundle_path.as_ref())
        .or(app.meta.desktop_file.as_ref())
        .map(|path| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::{up_to_date_key, update_key};
    use chipacabra_core::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };

    fn update(provider: &str, package: &str, scope: Scope) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("test"),
                name: "Example".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::PackageManager,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: package.to_owned(),
            available: "2.0".to_owned(),
            provider: provider.to_owned(),
            source: Some("source".to_owned()),
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope,
        }
    }

    #[test]
    fn builds_host_and_wsl_keys() {
        assert_eq!(
            update_key(&update("winget", "Vendor.App", Scope::Host)),
            "winget:Vendor.App"
        );
        assert_eq!(
            update_key(&update(
                "apt",
                "curl",
                Scope::Wsl {
                    distro: "Ubuntu".to_owned()
                }
            )),
            "apt:Ubuntu:source:curl"
        );
        assert_eq!(
            up_to_date_key("brew", Some("krita"), "id"),
            "uptodate:brew:krita"
        );
        assert_eq!(up_to_date_key("winget", None, "id"), "uptodate:winget:id");
    }
}
