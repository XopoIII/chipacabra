//! The GitHub Releases provider.
//!
//! Profile rules map an installed application to a repository. The provider
//! asks the API for the latest release, compares versions and can download,
//! verify and run the installer asset.

mod assets;
pub mod client;
pub mod gist;

use assets::{is_installer, select_asset, verify_sha256};

use std::collections::BTreeMap;
#[cfg(not(target_os = "macos"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
#[cfg(not(target_os = "macos"))]
use std::time::Duration;

use serde::Serialize;

use crate::config::AppRule;
use crate::matching::{self, RepoMatch};
use crate::model::{AppUpdate, InstalledApp};
#[cfg(not(target_os = "macos"))]
use crate::providers::process::{run, split_args};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;
use client::{GithubClient, Release, RepoInfo};

/// Timeout for one installer, matching the winget provider.
#[cfg(not(target_os = "macos"))]
const INSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// The GitHub Releases provider.
#[derive(Debug)]
pub struct Github {
    client: GithubClient,
    rules: Vec<AppRule>,
}

/// Validated repository information shown when adding a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoPreview {
    /// Canonical `owner/name`.
    pub full_name: String,
    /// Repository description.
    pub description: Option<String>,
    /// Star count.
    pub stars: u64,
    /// HTML URL.
    pub html_url: Option<String>,
    /// Primary language.
    pub language: Option<String>,
    /// Last push timestamp.
    pub pushed_at: Option<String>,
    /// Whether the repository is archived.
    pub archived: bool,
    /// Whether the repository is a fork.
    pub fork: bool,
    /// Latest release tag, when one exists.
    pub latest_tag: Option<String>,
    /// Latest release date, when published.
    pub latest_released: Option<String>,
    /// Installer assets for the current platform.
    pub compatible_assets: Vec<String>,
    /// Asset that would be installed automatically.
    pub selected_asset: Option<String>,
    /// Non-fatal warning about the release or repository.
    pub warning: Option<String>,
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
        let mut by_name: BTreeMap<String, matching::RepoCandidate> = BTreeMap::new();
        for query in matching::search_queries(app) {
            for candidate in self.client.search_repositories(&query)? {
                by_name
                    .entry(candidate.full_name.clone())
                    .or_insert(candidate);
            }
            let merged: Vec<_> = by_name.values().cloned().collect();
            let ranked = matching::rank(app, &merged);
            if matching::pick(&ranked).is_some() {
                return Ok(ranked);
            }
        }
        let merged: Vec<_> = by_name.values().cloned().collect();
        Ok(matching::rank(app, &merged))
    }

    /// Validates a repository and previews its latest release for this platform.
    pub fn preview_repo(&self, package: &str) -> Result<RepoPreview, ProviderError> {
        let info = self.client.repo(package)?;
        let (release, error) = match self.client.latest_release(package) {
            Ok(release) => (Some(release), None),
            Err(error) => (None, Some(error)),
        };
        Ok(build_preview(&info, release.as_ref(), error.as_ref()))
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

/// Compares the installed version to a GitHub release tag.
///
/// macOS bundles often report a short marketing version and a numeric build
/// separately (`5.1.1` + `10`) while the release tag concatenates them
/// (`5.1.1.10`). When the tag extends the short version with a numeric suffix
/// matching that build convention, compare against the composite version too.
fn installed_version_for_release(
    version: Option<&AppVersion>,
    bundle_version: Option<&str>,
    available: &AppVersion,
) -> Option<AppVersion> {
    let installed = version?;
    let Some(build) = bundle_version.map(str::trim).filter(|build| {
        !build.is_empty()
            && build
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    }) else {
        return Some(installed.clone());
    };
    let base = installed
        .as_str()
        .trim()
        .strip_prefix(['v', 'V'])
        .unwrap_or(installed.as_str().trim());
    if base == build || base.ends_with(&format!(".{build}")) {
        return Some(installed.clone());
    }
    let available_text = available
        .as_str()
        .trim()
        .strip_prefix(['v', 'V'])
        .unwrap_or(available.as_str().trim());
    let uses_build_suffix = available_text
        .strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix
                    .split('.')
                    .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        });
    if uses_build_suffix {
        Some(AppVersion::parse(&format!("{base}.{build}")))
    } else {
        Some(installed.clone())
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

/// Builds the repository preview from metadata and an optional release.
fn build_preview(
    info: &RepoInfo,
    release: Option<&Release>,
    error: Option<&ProviderError>,
) -> RepoPreview {
    let (latest_tag, latest_released, compatible_assets, selected_asset, warning) =
        match (release, error) {
            (Some(release), _) => {
                let compatible: Vec<String> = release
                    .assets
                    .iter()
                    .filter(|asset| is_installer(&asset.name))
                    .map(|asset| asset.name.clone())
                    .collect();
                let selected = select_asset(release, None).map(|asset| asset.name.clone());
                let warning = if selected.is_none() {
                    Some("the latest release has no installer asset for this platform".to_owned())
                } else if info.archived {
                    Some("the repository is archived".to_owned())
                } else {
                    None
                };
                let date = release_date(release);
                (
                    Some(release.tag_name.clone()),
                    date,
                    compatible,
                    selected,
                    warning,
                )
            }
            (None, Some(error)) => (
                None,
                None,
                Vec::new(),
                None,
                Some(format!("no latest release could be loaded: {error}")),
            ),
            (None, None) => (
                None,
                None,
                Vec::new(),
                None,
                Some("no latest release could be loaded".to_owned()),
            ),
        };
    RepoPreview {
        full_name: info.full_name.clone(),
        description: info.description.clone(),
        stars: info.stars,
        html_url: info.html_url.clone(),
        language: info.language.clone(),
        pushed_at: info.pushed_at.clone(),
        archived: info.archived,
        fork: info.fork,
        latest_tag,
        latest_released,
        compatible_assets,
        selected_asset,
        warning,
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
            let installed = installed_version_for_release(
                app.version.as_ref(),
                app.meta.bundle_version.as_deref(),
                &available,
            );
            let newer = installed
                .as_ref()
                .is_none_or(|installed| installed < &available);
            if newer {
                let current_released = installed.as_ref().and_then(|installed| {
                    self.installed_release_date(&rule.id, installed.as_str())
                });
                let available_released = release_date(&release);
                let mut updated_app = (*app).clone();
                updated_app.version = installed;
                found.updates.push(AppUpdate {
                    app: updated_app,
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
        let asset = select_asset(&release, rule.asset_pattern()).ok_or_else(|| {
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
mod tests;
