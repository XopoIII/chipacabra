//! The GitHub Releases provider.
//!
//! Profile rules map an installed application to a repository. The provider
//! asks the API for the latest release, compares versions and can download,
//! verify and run the installer asset.

pub mod client;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::process::Command;
#[cfg(not(target_os = "macos"))]
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::config::AppRule;
use crate::matching::{self, RepoMatch};
use crate::model::{AppUpdate, InstalledApp};
#[cfg(not(target_os = "macos"))]
use crate::providers::process::{run, split_args};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;
use client::{Asset, GithubClient, Release};

/// Timeout for one installer, matching the winget provider.
#[cfg(not(target_os = "macos"))]
const INSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// The GitHub Releases provider.
#[derive(Debug)]
pub struct Github {
    client: GithubClient,
    rules: Vec<AppRule>,
}

impl Github {
    /// Creates the provider from profile rules; other providers' rules are ignored.
    pub fn new(rules: Vec<AppRule>, cache_dir: PathBuf, token: Option<String>) -> Self {
        Self {
            client: GithubClient::new(cache_dir, token),
            rules: rules
                .into_iter()
                .filter(|rule| rule.provider == "github")
                .collect(),
        }
    }

    /// Searches GitHub for repositories that could host the app's releases.
    ///
    /// # Errors
    /// Returns [`ProviderError`] when the GitHub search request fails.
    pub fn suggest(&self, app: &InstalledApp) -> Result<Vec<RepoMatch>, ProviderError> {
        let query = matching::search_query(app);
        let candidates = self.client.search_repositories(&query)?;
        Ok(matching::rank(app, &candidates))
    }

    /// Looks up the publication date of the installed version, best effort.
    ///
    /// Tries the common `v<version>` and `<version>` tags; a missing tag or a
    /// failed request just leaves the date absent.
    fn installed_release_date(&self, package: &str, version: &str) -> Option<String> {
        let base = version.split('+').next().unwrap_or(version);
        let mut tags: Vec<String> = Vec::new();
        for candidate in [base, version] {
            for tag in [format!("v{candidate}"), candidate.to_owned()] {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
        for tag in tags {
            if let Ok(release) = self.client.release_by_tag(package, &tag)
                && let Some(date) = release_date(&release)
            {
                return Some(date);
            }
        }
        None
    }
}

/// Publication date (`YYYY-MM-DD`) of a release, when GitHub reported one.
fn release_date(release: &Release) -> Option<String> {
    let stamp = release.published_at.as_deref()?;
    let date = stamp.get(..10)?;
    let bytes = date.as_bytes();
    let valid = bytes.len() == 10
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    valid.then(|| date.to_owned())
}

impl Provider for Github {
    fn id(&self) -> &'static str {
        "github"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let inventory: BTreeMap<String, &InstalledApp> = apps
            .iter()
            .map(|app| (normalize::name(&app.name), app))
            .collect();
        let mut found = ProviderCheck::default();
        for rule in &self.rules {
            if rule.pin.is_some() {
                continue;
            }
            let Some(app) = inventory.get(&normalize::name(&rule.name)) else {
                continue;
            };
            let release = match self.client.latest_release(&rule.id) {
                Ok(release) => release,
                Err(error) => {
                    found.errors.push(error);
                    continue;
                }
            };
            let available = AppVersion::parse(&release.tag_name);
            let newer = app
                .version
                .as_ref()
                .is_none_or(|installed| installed < &available);
            if newer {
                let current_released = app.version.as_ref().and_then(|installed| {
                    self.installed_release_date(&rule.id, installed.as_str())
                });
                let available_released = release_date(&release);
                found.updates.push(AppUpdate {
                    app: (*app).clone(),
                    package: rule.id.clone(),
                    available: release.tag_name,
                    provider: "github".to_owned(),
                    source: None,
                    current_released,
                    available_released,
                    release_notes: release
                        .body
                        .as_deref()
                        .map(str::trim)
                        .filter(|body| !body.is_empty())
                        .map(str::to_owned),
                    release_url: release.html_url.clone(),
                    scope: crate::model::Scope::Host,
                });
            }
        }
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let rule = self
            .rules
            .iter()
            .find(|rule| rule.id == update.package)
            .ok_or_else(|| {
                ProviderError::Unavailable(format!("no github rule for {}", update.package))
            })?;
        let release = self.client.latest_release(&rule.id)?;
        let asset = select_asset(&release, rule.asset.as_deref()).ok_or_else(|| {
            ProviderError::Unavailable(format!("github {}: no installer asset", rule.id))
        })?;

        let bytes = self.client.download(asset)?;
        verify_sha256(&bytes, rule.sha256.as_deref().or(asset.digest.as_deref()))?;
        #[cfg(target_os = "macos")]
        {
            let destination = update.app.meta.bundle_path.as_deref().or(update
                .app
                .install
                .location
                .as_deref());
            crate::providers::mac_install::install_archive(
                &asset.name,
                &bytes,
                destination,
                update.app.meta.bundle_id.as_deref(),
            )
        }
        #[cfg(not(target_os = "macos"))]
        {
            let installer = TempInstaller::create(&asset.name, &bytes)?;
            crate::verify::verify_installer(installer.path())?;
            run_installer(installer.path(), rule.silent_args.as_deref())
        }
    }
}

/// Picks the installer asset: the rule's substring, or the most preferred one.
fn select_asset<'a>(release: &'a Release, pattern: Option<&str>) -> Option<&'a Asset> {
    match pattern {
        Some(pattern) => release
            .assets
            .iter()
            .filter(|asset| is_installer(&asset.name))
            .find(|asset| asset.name.contains(pattern)),
        None => release
            .assets
            .iter()
            .filter(|asset| is_installer(&asset.name))
            .min_by_key(|asset| preference(&asset.name)),
    }
}

/// Whether an asset name is something we can install on this platform.
#[cfg(target_os = "macos")]
fn is_installer(name: &str) -> bool {
    is_dmg(name) || is_zip(name) || is_pkg(name)
}

/// Whether an asset name is something we can install on this platform.
#[cfg(not(target_os = "macos"))]
fn is_installer(name: &str) -> bool {
    is_exe(name) || is_msi(name)
}

/// Whether the asset is a Windows executable.
#[cfg(not(target_os = "macos"))]
fn is_exe(name: &str) -> bool {
    has_extension(name, "exe")
}

/// Whether the asset is an MSI package.
#[cfg(not(target_os = "macos"))]
fn is_msi(name: &str) -> bool {
    has_extension(name, "msi")
}

/// Whether the asset is a macOS disk image.
#[cfg(target_os = "macos")]
fn is_dmg(name: &str) -> bool {
    has_extension(name, "dmg")
}

/// Whether the asset is a ZIP archive.
#[cfg(target_os = "macos")]
fn is_zip(name: &str) -> bool {
    has_extension(name, "zip")
}

/// Whether the asset is a macOS installer package.
#[cfg(target_os = "macos")]
fn is_pkg(name: &str) -> bool {
    has_extension(name, "pkg")
}

/// Case-insensitive extension check.
fn has_extension(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

/// Lower is better.
#[cfg(target_os = "macos")]
fn preference(name: &str) -> u8 {
    if is_dmg(name) {
        0
    } else if is_zip(name) {
        1
    } else if is_pkg(name) {
        2
    } else {
        9
    }
}

/// Lower is better: an MSI needs no bundled silent flags.
#[cfg(not(target_os = "macos"))]
fn preference(name: &str) -> u8 {
    u8::from(!is_msi(name))
}

/// Checks a SHA-256 hash when one is known; `sha256:` prefixes are accepted.
fn verify_sha256(bytes: &[u8], expected: Option<&str>) -> Result<(), ProviderError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let expected = expected
        .strip_prefix("sha256:")
        .unwrap_or(expected)
        .to_lowercase();
    let actual = Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        });
    if actual == expected {
        Ok(())
    } else {
        Err(ProviderError::ChecksumMismatch { expected, actual })
    }
}

/// A downloaded installer in its own temporary directory, removed on drop.
#[cfg(not(target_os = "macos"))]
struct TempInstaller {
    dir: PathBuf,
    path: PathBuf,
}

#[cfg(not(target_os = "macos"))]
impl TempInstaller {
    /// Creates a unique temporary directory and writes the installer into it.
    fn create(name: &str, bytes: &[u8]) -> Result<Self, ProviderError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir = std::env::temp_dir().join(format!("chipacabra-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|error| {
            ProviderError::Unavailable(format!("cannot create temp dir: {error}"))
        })?;
        let file_name = Path::new(name)
            .file_name()
            .map_or_else(|| "installer.exe".into(), std::ffi::OsStr::to_os_string);
        let path = dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|error| {
            let _ = std::fs::remove_dir_all(&dir);
            ProviderError::Unavailable(format!("cannot write installer: {error}"))
        })?;
        Ok(Self { dir, path })
    }

    /// Path of the written installer.
    fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(not(target_os = "macos"))]
impl Drop for TempInstaller {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Runs the downloaded installer, silently.
#[cfg(not(target_os = "macos"))]
fn run_installer(path: &Path, silent_args: Option<&str>) -> Result<(), ProviderError> {
    let is_msi = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("msi"));
    let command = if is_msi {
        let mut command = Command::new("msiexec");
        command.arg("/i").arg(path).arg("/qn");
        command
    } else {
        let mut command = Command::new(path);
        if let Some(args) = silent_args {
            command.args(split_args(args));
        }
        command
    };

    let output = run(command, INSTALL_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(ProviderError::CommandFailed {
            program: path.display().to_string(),
            status: output.status.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Asset, Release, release_date, select_asset, verify_sha256};

    fn release() -> Release {
        Release {
            tag_name: "v2.0.0".to_owned(),
            published_at: Some("2026-12-16T10:00:00Z".to_owned()),
            body: None,
            html_url: None,
            assets: vec![
                Asset {
                    name: "app-2.0.0.zip".to_owned(),
                    browser_download_url: "https://example.invalid/app.zip".to_owned(),
                    digest: None,
                },
                Asset {
                    name: "app-2.0.0-setup.exe".to_owned(),
                    browser_download_url: "https://example.invalid/app-setup.exe".to_owned(),
                    digest: Some(
                        "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
                            .to_owned(),
                    ),
                },
                Asset {
                    name: "app-2.0.0.msi".to_owned(),
                    browser_download_url: "https://example.invalid/app.msi".to_owned(),
                    digest: None,
                },
                Asset {
                    name: "app-2.0.0.dmg".to_owned(),
                    browser_download_url: "https://example.invalid/app.dmg".to_owned(),
                    digest: None,
                },
                Asset {
                    name: "app-2.0.0.pkg".to_owned(),
                    browser_download_url: "https://example.invalid/app.pkg".to_owned(),
                    digest: None,
                },
            ],
        }
    }

    #[test]
    fn selects_assets_by_pattern_and_preference() {
        let release = release();
        #[cfg(target_os = "macos")]
        {
            assert_eq!(
                select_asset(&release, Some(".pkg")).map(|asset| asset.name.as_str()),
                Some("app-2.0.0.pkg")
            );
            assert_eq!(
                select_asset(&release, None).map(|asset| asset.name.as_str()),
                Some("app-2.0.0.dmg")
            );
            assert_eq!(
                select_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
                None
            );
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(
                select_asset(&release, Some("-setup")).map(|asset| asset.name.as_str()),
                Some("app-2.0.0-setup.exe")
            );
            assert_eq!(
                select_asset(&release, None).map(|asset| asset.name.as_str()),
                Some("app-2.0.0.msi")
            );
            assert_eq!(
                select_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
                None
            );
        }
    }

    #[test]
    fn verifies_sha256_when_known() {
        let bytes = b"test";
        let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        assert!(verify_sha256(bytes, None).is_ok());
        assert!(verify_sha256(bytes, Some(digest)).is_ok());
        assert!(verify_sha256(bytes, Some(&format!("sha256:{digest}"))).is_ok());
        assert!(verify_sha256(bytes, Some("00")).is_err());
    }

    #[test]
    fn extracts_publication_dates_from_releases() {
        let release = release();
        assert_eq!(release_date(&release).as_deref(), Some("2026-12-16"));

        let mut missing = release.clone();
        missing.published_at = None;
        assert_eq!(release_date(&missing), None);

        let mut malformed = release;
        malformed.published_at = Some("16.12.2026".to_owned());
        assert_eq!(release_date(&malformed), None);
    }
}
