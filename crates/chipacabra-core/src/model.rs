//! Domain types shared by scanners, providers and frontends.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::version::AppVersion;

/// Stable identity of one installed entry on this machine.
///
/// On Windows this is the normalized uninstall registry key path, so two
/// entries with the same id are the same installation. Other platforms will
/// use their own stable location (a bundle path on macOS).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntryId(String);

impl EntryId {
    /// Wraps an already normalized identifier.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The identifier as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An application discovered on the machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledApp {
    /// Stable identity of this installation.
    pub entry_id: EntryId,
    /// Human readable name.
    pub name: String,
    /// Publisher or company, when the installer or executable reports one.
    pub publisher: Option<String>,
    /// Best known version: executable metadata first, installer metadata second.
    pub version: Option<AppVersion>,
    /// Every version string the sources reported, kept for diagnostics.
    pub reported_versions: ReportedVersions,
    /// How the application was discovered.
    pub source: InstallSource,
    /// Where it lives on disk.
    pub install: InstallInfo,
    /// How to remove it, when the platform knows.
    pub uninstall: Option<UninstallInfo>,
    /// Extra platform metadata discovered for the application.
    #[serde(flatten)]
    pub meta: AppMeta,
}

/// Platform metadata that complements [`InstalledApp`].
///
/// All fields are optional and serialized flattened, so a `cpc scan --json`
/// entry carries them next to the core fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppMeta {
    /// macOS bundle identifier (`CFBundleIdentifier`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Installer receipts (`pkgutil --pkgs`) that own files of this app.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub receipts: Vec<String>,
    /// Homebrew cask token when the app came from a cask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cask_token: Option<String>,
    /// Homebrew formula name for command-line packages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// Mac App Store ADAM id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adam_id: Option<u64>,
    /// Sparkle appcast URL from `SUFeedURL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparkle_feed: Option<String>,
    /// Sparkle `EdDSA` public key from `SUPublicEDKey`, in `base64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparkle_public_key: Option<String>,
    /// `CFBundleVersion` (build number) when it differs from the short version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_version: Option<String>,
    /// App group identifiers from the code signature entitlements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group_ids: Vec<String>,
    /// Path of the `.app` bundle this entry describes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_path: Option<PathBuf>,
    /// Whether the uninstall entry is orphaned: its recorded files are gone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub orphaned: bool,
    /// Scoop package name when the application is managed by Scoop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scoop_package: Option<String>,
    /// Chocolatey package id when the application is managed by Chocolatey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chocolatey_package: Option<String>,
    /// `MacPorts` port name when the application belongs to a port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macports_port: Option<String>,
    /// Language package ecosystem that owns this entry (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecosystem: Option<String>,
    /// Package identifier inside the ecosystem (npm package, crate, Python distribution, gem or Go module).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecosystem_package: Option<String>,
    /// Variant inside the ecosystem, such as the nvm-managed Node version directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecosystem_target: Option<String>,
    /// XDG desktop-entry id (file name without `.desktop`) on Linux.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_id: Option<String>,
    /// Path of the `.desktop` file that described this application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_file: Option<PathBuf>,
    /// Flatpak application id (`org.example.App`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flatpak_id: Option<String>,
    /// Snap package name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snap_name: Option<String>,
    /// Icon name as written in a desktop entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Linux distribution package that owns the desktop entry, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_package: Option<String>,
}

/// Serde helper that omits `false` flags.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Version strings as reported by each discovery source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReportedVersions {
    /// `DisplayVersion` from the installer's uninstall database.
    pub installer: Option<String>,
    /// `FileVersion`/`ProductVersion` string from the executable.
    pub executable: Option<String>,
}

/// Where an application is installed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallInfo {
    /// Install directory, when known.
    pub location: Option<PathBuf>,
    /// Main executable, when known.
    pub executable: Option<PathBuf>,
    /// Version resource of the executable, when it could be read.
    pub exe: Option<ExeMeta>,
}

/// Metadata from an executable's `VS_VERSIONINFO` resource.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExeMeta {
    /// `ProductName`.
    pub product_name: Option<String>,
    /// `CompanyName`.
    pub company_name: Option<String>,
    /// `FileDescription`.
    pub file_description: Option<String>,
    /// Numeric file version from `VS_FIXEDFILEINFO`, as `a.b.c.d`.
    pub file_version: Option<String>,
    /// Numeric product version from `VS_FIXEDFILEINFO`, as `a.b.c.d`.
    pub product_version: Option<String>,
}

/// How to uninstall an application.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallInfo {
    /// Platform-specific key that owns the entry (Windows: full registry path).
    pub key: String,
    /// MSI product code or equivalent, when the installer exposes one.
    pub product_code: Option<String>,
    /// Command that removes the application.
    pub command: String,
    /// Command that removes it without prompting.
    pub quiet_command: Option<String>,
}

/// How chipacabra found an installed application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InstallSource {
    /// A Windows uninstall registry entry.
    WindowsRegistry,
    /// An executable under `Program Files`.
    ProgramFiles,
    /// An executable under `%LocalAppData%`.
    LocalAppData,
    /// An application bundle in `/Applications`.
    MacApplication,
    /// An application installed from the Mac App Store.
    MacAppStore,
    /// An application installed by a Homebrew cask.
    HomebrewCask,
    /// An application whose files belong to an installer receipt.
    PkgInstaller,
    /// A package registered in the Windows AppX/MSIX package repository.
    AppxPackage,
    /// A package manager database.
    PackageManager,
    /// A package installed inside a WSL distribution.
    WslPackage,
    /// A Windows device driver update offered by Windows Update.
    Driver,
    /// An application entry from an XDG `.desktop` file.
    LinuxDesktopEntry,
    /// A Flatpak application.
    Flatpak,
    /// A Snap package.
    Snap,
    /// A package of the Linux distribution's package manager.
    SystemPackage,
}

/// Which environment an update belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// The native host operating system.
    #[default]
    Host,
    /// A package inside a WSL2 distribution.
    Wsl {
        /// Name of the WSL distribution, as shown by WSL.
        distro: String,
    },
}

impl Scope {
    /// The WSL distribution name, when the update is inside WSL.
    pub fn wsl_distro(&self) -> Option<&str> {
        match self {
            Self::Host => None,
            Self::Wsl { distro } => Some(distro),
        }
    }

    /// Whether the update belongs to the native host.
    pub fn is_host(&self) -> bool {
        matches!(self, Self::Host)
    }
}

/// An update offered by a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdate {
    /// The installed application.
    pub app: InstalledApp,
    /// Provider-specific package identifier, for example a winget id.
    pub package: String,
    /// Version the provider offers, as published by the provider.
    pub available: String,
    /// Provider that knows how to install it.
    pub provider: String,
    /// Upstream source within the provider, when installing needs it
    /// (for example the winget source id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Release date of the installed version (`YYYY-MM-DD`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_released: Option<String>,
    /// Release date of the offered version (`YYYY-MM-DD`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_released: Option<String>,
    /// Release notes of the offered version, when the provider publishes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<String>,
    /// Link to the offered release's page or notes, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_url: Option<String>,
    /// Whether the update is on the host or inside a WSL distribution.
    #[serde(default)]
    pub scope: Scope,
}

/// Whether an update belongs to an application or to the operating system.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateOrigin {
    /// An application or developer tool installed on the machine.
    #[default]
    Application,
    /// An operating-system component: OS updates, drivers, firmware, system
    /// packages or Flatpak runtimes.
    System,
}

/// Returns the origin of updates offered by `provider`.
///
/// System providers are shown in the separate System section of the TUI and
/// GUI instead of the application update list.
#[must_use]
pub fn provider_origin(provider: &str) -> UpdateOrigin {
    match provider {
        "windows-update" | "macos-update" | "linux" | "firmware" | "flatpak-runtime"
        | "drivers" => UpdateOrigin::System,
        _ => UpdateOrigin::Application,
    }
}

/// Source marker set on system updates that are already installed/staged and waiting for reboot.
pub const SOURCE_REBOOT_PENDING: &str = "reboot-pending";

/// Source marker set on system updates that will require a restart after installation.
pub const SOURCE_REBOOT_REQUIRED: &str = "reboot";

impl AppUpdate {
    /// Whether this update belongs to the operating system.
    #[must_use]
    pub fn origin(&self) -> UpdateOrigin {
        provider_origin(&self.provider)
    }

    /// Whether this update belongs to the operating system.
    #[must_use]
    pub fn is_system(&self) -> bool {
        self.origin() == UpdateOrigin::System
    }

    /// Whether this system update is already installed/staged and only waits for a restart.
    #[must_use]
    pub fn is_pending_reboot(&self) -> bool {
        self.is_system() && self.source.as_deref() == Some(SOURCE_REBOOT_PENDING)
    }

    /// Whether installing this system update will require a restart afterward.
    #[must_use]
    pub fn requires_restart(&self) -> bool {
        self.is_system() && self.source.as_deref() == Some(SOURCE_REBOOT_REQUIRED)
    }
}

/// Stable key identifying one offered update in check reports.
#[must_use]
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
