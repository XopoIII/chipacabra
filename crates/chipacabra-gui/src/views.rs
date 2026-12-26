//! Serializable view models sent from the Tauri host to the webview.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};
use chipacabra_core::model::{AppUpdate, InstallSource, InstalledApp, Scope, UpdateOrigin};
use chipacabra_core::ops;
use serde::Serialize;

/// Human-readable label describing how an installed application was discovered.
pub(crate) fn install_source_label(source: InstallSource) -> &'static str {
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
fn install_path(app: &InstalledApp) -> Option<String> {
    app.install
        .location
        .as_ref()
        .or(app.meta.bundle_path.as_ref())
        .or(app.meta.desktop_file.as_ref())
        .map(|path| path.display().to_string())
}

/// Key used by the webview to identify one offered update.
pub(crate) fn update_key(update: &AppUpdate) -> String {
    let target = update
        .app
        .meta
        .ecosystem_target
        .as_deref()
        .map(|target| format!("@{target}"))
        .unwrap_or_default();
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

/// Key used by the webview to identify one up-to-date managed application.
pub(crate) fn up_to_date_key(provider: &str, source: Option<&str>, entry_id: &str) -> String {
    format!("uptodate:{provider}:{}", source.unwrap_or(entry_id))
}

/// Builds a synthetic [`AppUpdate`] from an up-to-date app for uninstall flows.
pub(crate) fn up_to_date_as_update(item: &ops::UpToDateApp) -> AppUpdate {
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
        .map(ToString::to_string)
        .unwrap_or_default();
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

/// One update as sent to the webview.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateView {
    /// Provider-specific package id.
    pub(crate) package: String,
    /// Provider identifier, for example `winget` or `brew`.
    pub(crate) provider: String,
    /// Upstream provider source, when present.
    pub(crate) source: Option<String>,
    /// WSL distribution name when the update is inside WSL2.
    pub(crate) wsl_distro: Option<String>,
    /// Package manager inside WSL (`apt`, `dnf`, `pacman`, `zypper`).
    pub(crate) manager: Option<String>,
    /// Variant of the package, such as an nvm-managed Node version.
    pub(crate) target: Option<String>,
    /// Display name of the installed application.
    pub(crate) name: String,
    /// Publisher or vendor, when known.
    pub(crate) publisher: Option<String>,
    /// Installed version, when known.
    pub(crate) version: Option<String>,
    /// Version the provider offers.
    pub(crate) available: String,
    /// Release date of the installed version (`YYYY-MM-DD`), when known.
    pub(crate) current_released: Option<String>,
    /// Release date of the offered version (`YYYY-MM-DD`), when known.
    pub(crate) available_released: Option<String>,
    /// Release notes of the offered version, when the provider publishes them.
    pub(crate) release_notes: Option<String>,
    /// Link to the offered release's page or notes, when known.
    pub(crate) release_url: Option<String>,
    /// PNG application icon as a data URL, when one could be extracted.
    pub(crate) icon: Option<String>,
    /// Install folder or application bundle path, when known.
    pub(crate) install_path: Option<String>,
    /// Main executable path, when known.
    pub(crate) executable_path: Option<String>,
    /// macOS bundle identifier, when known.
    pub(crate) bundle_id: Option<String>,
    /// Discovery mechanism label.
    pub(crate) install_source: String,
    /// Raw installer version string, when reported.
    pub(crate) installer_version: Option<String>,
    /// Raw executable version string, when reported.
    pub(crate) executable_version: Option<String>,
    /// Whether the update targets an application or the operating system.
    pub(crate) origin: UpdateOrigin,
}

impl From<&AppUpdate> for UpdateView {
    fn from(update: &AppUpdate) -> Self {
        let wsl_distro = update.scope.wsl_distro().map(str::to_owned);
        let manager = wsl_distro.as_ref().and_then(|_| update.source.clone());
        Self {
            package: update.package.clone(),
            provider: update.provider.clone(),
            source: update.source.clone(),
            wsl_distro,
            manager,
            target: update.app.meta.ecosystem_target.clone(),
            name: update.app.name.clone(),
            publisher: update.app.publisher.clone(),
            version: update.app.version.as_ref().map(ToString::to_string),
            available: update.available.clone(),
            current_released: update.current_released.clone(),
            available_released: update.available_released.clone(),
            release_notes: update.release_notes.clone(),
            release_url: update.release_url.clone(),
            icon: update
                .scope
                .is_host()
                .then(|| chipacabra_core::icon::icon_data_url(&update.app))
                .flatten(),
            install_path: install_path(&update.app),
            executable_path: update
                .app
                .install
                .executable
                .as_ref()
                .map(|path| path.display().to_string()),
            bundle_id: update.app.meta.bundle_id.clone(),
            install_source: install_source_label(update.app.source).to_owned(),
            installer_version: update.app.reported_versions.installer.clone(),
            executable_version: update.app.reported_versions.executable.clone(),
            origin: update.origin(),
        }
    }
}

/// Managed application with no available update, sent to the webview.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpToDateView {
    /// Stable uninstall/inspector key.
    pub(crate) key: String,
    /// Display name of the installed application.
    pub(crate) name: String,
    /// Publisher or vendor, when known.
    pub(crate) publisher: Option<String>,
    /// Installed version, when known.
    pub(crate) version: Option<String>,
    /// Provider covering the application.
    pub(crate) provider: String,
    /// Provider-specific package id or repository, when known.
    pub(crate) source: Option<String>,
    /// PNG application icon as a data URL, when one could be extracted.
    pub(crate) icon: Option<String>,
    /// Install folder or application bundle path, when known.
    pub(crate) install_path: Option<String>,
    /// Main executable path, when known.
    pub(crate) executable_path: Option<String>,
    /// macOS bundle identifier, when known.
    pub(crate) bundle_id: Option<String>,
    /// Discovery mechanism label.
    pub(crate) install_source: String,
}

impl UpToDateView {
    /// Builds a view from an installed application and its resolved provider.
    pub(crate) fn from_parts(app: &InstalledApp, provider: String, source: Option<String>) -> Self {
        let key = up_to_date_key(&provider, source.as_deref(), app.entry_id.as_str());
        Self {
            key,
            name: app.name.clone(),
            publisher: app.publisher.clone(),
            version: app.version.as_ref().map(ToString::to_string),
            provider,
            source,
            icon: chipacabra_core::icon::icon_data_url(app),
            install_path: install_path(app),
            executable_path: app
                .install
                .executable
                .as_ref()
                .map(|path| path.display().to_string()),
            bundle_id: app.meta.bundle_id.clone(),
            install_source: install_source_label(app.source).to_owned(),
        }
    }
}

impl From<&ops::UpToDateApp> for UpToDateView {
    fn from(item: &ops::UpToDateApp) -> Self {
        Self::from_parts(&item.app, item.provider.clone(), item.source.clone())
    }
}

/// Installed package inside a WSL2 distribution, sent to the Apps tab.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WslAppView {
    /// Stable uninstall key matching `update_key`.
    pub(crate) key: String,
    /// Display name.
    pub(crate) name: String,
    /// Package identifier passed to the package manager.
    pub(crate) package: String,
    /// WSL distribution name.
    pub(crate) distro: String,
    /// Package manager or ecosystem (`apt`, `pip`, `npm`, ...).
    pub(crate) manager: String,
    /// Variant target such as an nvm Node version.
    pub(crate) target: Option<String>,
    /// Installed version.
    pub(crate) version: Option<String>,
    /// Newer version offered by the check, when one exists.
    pub(crate) available: Option<String>,
}

impl WslAppView {
    /// Builds a view from an inventory package and optional offered version.
    pub(crate) fn from_package(update: &AppUpdate, available: Option<String>) -> Self {
        Self {
            key: update_key(update),
            name: update.app.name.clone(),
            package: update.package.clone(),
            distro: update
                .scope
                .wsl_distro()
                .unwrap_or(if cfg!(target_os = "linux") {
                    "Linux"
                } else {
                    ""
                })
                .to_owned(),
            manager: update.source.clone().unwrap_or_default(),
            target: update.app.meta.ecosystem_target.clone(),
            version: update.app.version.as_ref().map(ToString::to_string),
            available,
        }
    }
}

/// Progress event emitted while a check is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckProgress {
    /// Current stage label, for example `Checking winget packages`.
    pub(crate) label: String,
    /// Approximate completion percentage from 0 to 100.
    pub(crate) percent: u8,
    /// Keyed translation of the stage label.
    pub(crate) message: TextMessage,
}

/// One installed application without an update source.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UnmanagedView {
    /// Display name of the application.
    pub(crate) name: String,
    /// Why no source covers it.
    pub(crate) reason: String,
    /// Keyed translation of the reason.
    pub(crate) reason_message: TextMessage,
    /// Installed version, when known.
    pub(crate) version: Option<String>,
    /// Publisher or vendor, when known.
    pub(crate) publisher: Option<String>,
    /// Install folder or application bundle path, when known.
    pub(crate) install_path: Option<String>,
    /// PNG application icon as a data URL, when one could be extracted.
    pub(crate) icon: Option<String>,
}

impl UnmanagedView {
    /// Builds an unmanaged application view from a scanned app and reason message.
    pub(crate) fn from_app(app: &InstalledApp, reason: TextMessage) -> Self {
        Self {
            name: app.name.clone(),
            reason: reason.fallback.clone(),
            reason_message: reason,
            version: app.version.as_ref().map(ToString::to_string),
            publisher: app.publisher.clone(),
            install_path: install_path(app),
            icon: chipacabra_core::icon::icon_data_url(app),
        }
    }
}

/// One leftover row with keyed detail and reason messages.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverListView {
    /// Stable identifier.
    pub(crate) id: String,
    /// Kind of leftover.
    pub(crate) kind: LeftoverKind,
    /// Human-readable name.
    pub(crate) name: String,
    /// English description kept as fallback.
    pub(crate) detail: String,
    /// Keyed description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) detail_message: Option<TextMessage>,
    /// File or directory to remove, when the item is a filesystem leftover.
    pub(crate) path: Option<String>,
    /// English reason kept as fallback.
    pub(crate) reason: String,
    /// Keyed reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason_message: Option<TextMessage>,
    /// Approximate size in bytes.
    pub(crate) size_bytes: u64,
    /// How safe it is to remove the item.
    pub(crate) risk: LeftoverRisk,
}

impl From<&Leftover> for LeftoverListView {
    fn from(item: &Leftover) -> Self {
        Self {
            id: item.id.clone(),
            kind: item.kind,
            name: item.name.clone(),
            detail: item.detail.clone(),
            detail_message: item.detail_message.clone(),
            path: item.path.as_ref().map(|path| path.display().to_string()),
            reason: item.reason.clone(),
            reason_message: item.reason_message.clone(),
            size_bytes: item.size_bytes,
            risk: item.risk,
        }
    }
}

/// Result of one check.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckView {
    /// Updates offered by the providers.
    pub(crate) updates: Vec<UpdateView>,
    /// Updates withheld because the offered version was skipped.
    pub(crate) skipped: Vec<UpdateView>,
    /// Managed applications with no active or skipped update.
    pub(crate) up_to_date: Vec<UpToDateView>,
    /// Provider errors that did not stop the check.
    pub(crate) errors: Vec<TextMessage>,
    /// Orphaned uninstall entries and broken shortcuts available for cleanup.
    pub(crate) leftovers: Vec<LeftoverListView>,
    /// Installed applications no provider or rule can update, with reasons.
    pub(crate) unmanaged: Vec<UnmanagedView>,
    /// Installed packages inside WSL2 distributions, for the Apps tab.
    pub(crate) wsl_apps: Vec<WslAppView>,
    /// Failure of the automatic profile sync, when Gist sync is configured.
    pub(crate) sync_error: Option<TextMessage>,
    /// Identifier used to discard stale background WSL2 results.
    pub(crate) check_id: u64,
    /// Whether a follow-up WSL2 background check is pending.
    pub(crate) wsl_pending: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chipacabra_core::model::{AppMeta, EntryId, InstallInfo, ReportedVersions, UpdateOrigin};
    use chipacabra_core::version::AppVersion;

    #[test]
    fn marks_system_provider_updates_with_system_origin() {
        let update = AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("test:kb"),
                name: "Security Update".to_owned(),
                publisher: None,
                version: Some(AppVersion::parse("1.0")),
                reported_versions: ReportedVersions::default(),
                source: InstallSource::PackageManager,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: "KB5034441".to_owned(),
            available: "2.0".to_owned(),
            provider: "windows-update".to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        };
        let json = serde_json::to_value(UpdateView::from(&update)).expect("view serializes");
        assert_eq!(json["origin"], "system");
        assert_eq!(json["provider"], "windows-update");
        assert_eq!(update.origin(), UpdateOrigin::System);
    }
}
