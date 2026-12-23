//! The Roblox provider for Windows Player and Studio.
//!
//! winget tracks Roblox by its bootstrapper version, which lags behind the
//! frequent LIVE deployments of the actual applications. Roblox's own
//! client-version API reports the current `version` and `clientVersionUpload`
//! for each binary type; the matching versioned installer lives on
//! `setup.rbxcdn.com`. This provider compares the API version with the version
//! of the installed product binary and installs the verified installer for the
//! offered deployment.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;

use crate::model::{AppUpdate, InstalledApp, Scope};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Timeout for metadata requests.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for downloading a versioned installer.
#[cfg(windows)]
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// Upper bound for one installer download (Roblox installers are ~14 MB).
#[cfg(windows)]
const DOWNLOAD_LIMIT: u64 = 256 * 1024 * 1024;

/// Base URL of Roblox's client-version API.
const API_BASE: &str = "https://clientsettingscdn.roblox.com/v2/client-version";

/// Base URL of Roblox's deployment CDN.
#[cfg(any(windows, test))]
const INSTALLER_BASE: &str = "https://setup.rbxcdn.com";

/// `CloudFront` distribution behind `setup.rbxcdn.com`, tried when the primary
/// name does not resolve (some local DNS filters drop the `rbxcdn.com` alias).
#[cfg(windows)]
const INSTALLER_FALLBACK_BASE: &str = "https://d19ha9ylcjiuiu.cloudfront.net";

/// Roblox product family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Flavor {
    /// Roblox Player.
    Player,
    /// Roblox Studio.
    Studio,
}

impl Flavor {
    /// Roblox `binaryType` path segment for the client-version API.
    fn binary_type(self) -> &'static str {
        match self {
            Self::Player => "WindowsPlayer",
            Self::Studio => "WindowsStudio64",
        }
    }

    /// Stable package identifier shown in updates and skip rules.
    fn package(self) -> &'static str {
        match self {
            Self::Player => "roblox-player",
            Self::Studio => "roblox-studio",
        }
    }

    /// Installer file name on the deployment CDN.
    #[cfg(any(windows, test))]
    fn installer_name(self) -> &'static str {
        match self {
            Self::Player => "RobloxPlayerInstaller.exe",
            Self::Studio => "RobloxStudioInstaller.exe",
        }
    }

    /// Actual product binary inside a `Versions\version-*` directory.
    fn product_exe(self) -> &'static str {
        match self {
            Self::Player => "RobloxPlayerBeta.exe",
            Self::Studio => "RobloxStudioBeta.exe",
        }
    }
}

/// Current LIVE deployment from the client-version API.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Deployment {
    /// Product version, for example `0.751.0.7511602`.
    version: String,
    /// Folder and installer prefix, for example `version-c1f9d027352b4852`.
    client_version_upload: String,
}

/// JSON shape returned by `/v2/client-version/<binaryType>/channel/LIVE`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientVersion {
    version: String,
    client_version_upload: String,
}

/// The Roblox provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Roblox;

impl Roblox {
    /// Creates the provider.
    pub fn new() -> Self {
        Self
    }

    /// Checks one application against the current LIVE deployment.
    fn check_installed(
        agent: &ureq::Agent,
        apps: &[&InstalledApp],
        flavor: Flavor,
        found: &mut ProviderCheck,
    ) {
        let deployment = match latest_deployment(agent, flavor) {
            Ok(deployment) => deployment,
            Err(error) => {
                found.errors.push(error);
                return;
            }
        };
        let available = AppVersion::parse(&deployment.version);
        let release_url = release_url(&deployment.version);
        let Some(app) = newest_installed(apps) else {
            return;
        };
        let newer = app
            .version
            .as_ref()
            .is_none_or(|installed| installed < &available);
        if !newer {
            return;
        }
        found.updates.push(AppUpdate {
            app: app.clone(),
            package: flavor.package().to_owned(),
            available: deployment.version.clone(),
            provider: "roblox".to_owned(),
            source: Some("roblox".to_owned()),
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url,
            scope: Scope::Host,
        });
    }
}

/// Picks the newest installed Roblox entry when stale duplicates remain.
fn newest_installed<'a>(apps: &[&'a InstalledApp]) -> Option<&'a InstalledApp> {
    apps.iter().copied().max_by(|left, right| {
        left.version
            .cmp(&right.version)
            .then_with(|| right.entry_id.as_str().cmp(left.entry_id.as_str()))
    })
}

/// Roblox flavor of an installed application, based on its install layout.
pub(crate) fn flavor(app: &InstalledApp) -> Option<Flavor> {
    if let Some(path) = app.install.executable.as_deref()
        && let Some(flavor) = flavor_from_path(path)
    {
        return Some(flavor);
    }
    let location = app.install.location.as_deref()?;
    if let Some(flavor) = flavor_from_path(location) {
        return Some(flavor);
    }
    if !is_roblox_version_dir(location) {
        return None;
    }
    [Flavor::Player, Flavor::Studio]
        .into_iter()
        .find(|flavor| location.join(flavor.product_exe()).is_file())
}

/// Whether a directory is a `Roblox\Versions\version-*` install folder.
fn is_roblox_version_dir(path: &std::path::Path) -> bool {
    path.to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\")
        .contains("\\roblox\\versions\\version-")
}

/// Flavor named by a Roblox installer or product executable path.
fn flavor_from_path(path: &std::path::Path) -> Option<Flavor> {
    let text = path.to_string_lossy();
    let name = text
        .rsplit(['/', '\\'])
        .next()
        .map(str::to_ascii_lowercase)?;
    match name.as_str() {
        "robloxplayerbeta.exe" | "robloxplayerinstaller.exe" => Some(Flavor::Player),
        "robloxstudiobeta.exe" | "robloxstudioinstaller.exe" => Some(Flavor::Studio),
        _ => None,
    }
}

/// Provider and source identifier for an app the Roblox provider manages.
#[cfg(windows)]
pub(crate) fn managed_source(app: &InstalledApp) -> Option<(&'static str, String)> {
    flavor(app).map(|flavor| ("roblox", flavor.package().to_owned()))
}

/// Whether the Roblox provider covers this application.
#[cfg(windows)]
pub(crate) fn covers(app: &InstalledApp) -> bool {
    flavor(app).is_some()
}

/// Whether a winget package id belongs to Roblox.
///
/// winget versions Roblox packages by their bootstrapper, not the engine, so
/// its offers are stale and must not compete with the Roblox provider.
pub(crate) fn is_winget_package(id: &str) -> bool {
    id.eq_ignore_ascii_case("Roblox.Roblox") || id.eq_ignore_ascii_case("Roblox.RobloxStudio")
}

/// Maps a provider package id back to its flavor.
fn flavor_from_package(package: &str) -> Option<Flavor> {
    match package.to_ascii_lowercase().as_str() {
        "roblox-player" => Some(Flavor::Player),
        "roblox-studio" => Some(Flavor::Studio),
        _ => None,
    }
}

/// Builds a metadata HTTP agent.
fn api_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build();
    ureq::Agent::new_with_config(config)
}

/// Fetches the current LIVE deployment for one flavor.
fn latest_deployment(agent: &ureq::Agent, flavor: Flavor) -> Result<Deployment, ProviderError> {
    let url = format!("{API_BASE}/{}/channel/LIVE", flavor.binary_type());
    let mut response = agent
        .get(&url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| ProviderError::Unavailable(format!("roblox {url}: {error}")))?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| ProviderError::Unavailable(format!("roblox {url}: {error}")))?;
    parse_deployment(&body)
        .map_err(|reason| ProviderError::Unavailable(format!("roblox {url}: {reason}")))
}

/// Parses and validates a client-version response.
fn parse_deployment(body: &str) -> Result<Deployment, String> {
    let raw: ClientVersion = serde_json::from_str(body)
        .map_err(|error| format!("invalid client-version response: {error}"))?;
    let version = raw.version.trim().to_owned();
    let client_version_upload = raw.client_version_upload.trim().to_owned();
    if version.is_empty() || version.chars().any(char::is_whitespace) {
        return Err(format!("invalid version {version:?}"));
    }
    let valid_upload = client_version_upload.starts_with("version-")
        && client_version_upload.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        });
    if !valid_upload {
        return Err(format!(
            "invalid clientVersionUpload {client_version_upload:?}"
        ));
    }
    Ok(Deployment {
        version,
        client_version_upload,
    })
}

/// URL of the installer for one deployment.
#[cfg(any(windows, test))]
fn installer_url(client_version_upload: &str, flavor: Flavor) -> String {
    installer_url_on(INSTALLER_BASE, client_version_upload, flavor)
}

/// URL of a deployment installer on one CDN host.
#[cfg(any(windows, test))]
fn installer_url_on(base: &str, client_version_upload: &str, flavor: Flavor) -> String {
    format!("{base}/{client_version_upload}-{}", flavor.installer_name())
}

/// Release notes page for a product version, for example `0.751.0.7511602`.
fn release_url(version: &str) -> Option<String> {
    let minor = version.split('.').nth(1)?;
    if minor.is_empty() || !minor.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "https://create.roblox.com/docs/release-notes/release-notes-{minor}"
    ))
}

/// Downloads an installer into memory, reporting transfer progress.
#[cfg(windows)]
fn download(url: &str, progress: crate::progress::ProgressSink<'_>) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| format!("roblox download {url}: {error}"))?;
    crate::download::read_body_with_progress(response.body_mut(), DOWNLOAD_LIMIT, &mut |sample| {
        progress(crate::progress::ProgressEvent::downloading(sample));
    })
    .map_err(|error| format!("roblox download {url}: {error}"))
}

/// Downloads the versioned installer, falling back to the direct CDN host when
/// the primary hostname cannot be resolved.
#[cfg(windows)]
fn download_installer(
    client_version_upload: &str,
    flavor: Flavor,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<Vec<u8>, ProviderError> {
    let primary = installer_url(client_version_upload, flavor);
    match download(&primary, &mut *progress) {
        Ok(bytes) => Ok(bytes),
        Err(primary_error) => {
            let fallback = installer_url_on(INSTALLER_FALLBACK_BASE, client_version_upload, flavor);
            download(&fallback, progress).map_err(|fallback_error| {
                ProviderError::Unavailable(format!("{primary_error}; {fallback_error}"))
            })
        }
    }
}

/// Runs the Roblox installer for one update with progress reporting.
fn install(
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let flavor = flavor_from_package(&update.package).ok_or_else(|| {
        ProviderError::Unavailable(format!("unknown roblox package {}", update.package))
    })?;
    #[cfg(windows)]
    {
        let agent = api_agent();
        let deployment = latest_deployment(&agent, flavor)?;
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Downloading,
        ));
        let bytes = download_installer(&deployment.client_version_upload, flavor, &mut *progress)?;
        let name = format!(
            "{}-{}",
            deployment.client_version_upload,
            flavor.installer_name()
        );
        let installer = crate::providers::install::TempInstaller::create(&name, &bytes)?;
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Verifying,
        ));
        crate::verify::verify_for_update(
            update,
            installer.path(),
            crate::trust::EvidenceSet::default(),
        )?;
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Installing,
        ));
        crate::providers::install::run_installer(
            installer.path(),
            Some(&deployment.client_version_upload),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (update, progress);
        let _ = flavor;
        Err(ProviderError::Unsupported)
    }
}

impl Provider for Roblox {
    fn id(&self) -> &'static str {
        "roblox"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut found = ProviderCheck::default();
        let mut groups: BTreeMap<Flavor, Vec<&InstalledApp>> = BTreeMap::new();
        for app in apps {
            if let Some(flavor) = flavor(app) {
                groups.entry(flavor).or_default().push(app);
            }
        }
        if groups.is_empty() {
            return found;
        }
        let agent = api_agent();
        for (flavor, installed) in groups {
            Roblox::check_installed(&agent, &installed, flavor, &mut found);
        }
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let mut ignore = |_event: crate::progress::ProgressEvent| {};
        install(update, &mut ignore)
    }

    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        install(update, progress)
    }
}

#[cfg(test)]
mod tests;
