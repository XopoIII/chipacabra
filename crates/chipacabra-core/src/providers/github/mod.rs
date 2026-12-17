//! The GitHub Releases provider.
//!
//! Profile rules map an installed application to a repository. The provider
//! asks the API for the latest release, compares versions and can download,
//! verify and run the installer asset.

pub mod client;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::config::AppRule;
use crate::matching::{self, RepoMatch};
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::process::{run, split_args};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;
use client::{Asset, GithubClient, Release};

/// Timeout for one installer, matching the winget provider.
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
                found.updates.push(AppUpdate {
                    app: (*app).clone(),
                    package: rule.id.clone(),
                    available: release.tag_name,
                    provider: "github".to_owned(),
                    source: None,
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
        let installer = TempInstaller::create(&asset.name, &bytes)?;
        crate::verify::verify_installer(installer.path())?;
        run_installer(installer.path(), rule.silent_args.as_deref())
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

/// Whether an asset name is something we can execute as an installer.
fn is_installer(name: &str) -> bool {
    is_exe(name) || is_msi(name)
}

/// Whether the asset is a Windows executable.
fn is_exe(name: &str) -> bool {
    has_extension(name, "exe")
}

/// Whether the asset is an MSI package.
fn is_msi(name: &str) -> bool {
    has_extension(name, "msi")
}

/// Case-insensitive extension check.
fn has_extension(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

/// Lower is better: an MSI needs no bundled silent flags.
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
struct TempInstaller {
    dir: PathBuf,
    path: PathBuf,
}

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

impl Drop for TempInstaller {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Runs the downloaded installer, silently.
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
    use super::{Asset, Release, select_asset, verify_sha256};

    fn release() -> Release {
        Release {
            tag_name: "v2.0.0".to_owned(),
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
            ],
        }
    }

    #[test]
    fn selects_assets_by_pattern_and_preference() {
        let release = release();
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

    #[test]
    fn verifies_sha256_when_known() {
        let bytes = b"test";
        let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        assert!(verify_sha256(bytes, None).is_ok());
        assert!(verify_sha256(bytes, Some(digest)).is_ok());
        assert!(verify_sha256(bytes, Some(&format!("sha256:{digest}"))).is_ok());
        assert!(verify_sha256(bytes, Some("00")).is_err());
    }
}
