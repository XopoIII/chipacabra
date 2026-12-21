//! The GitHub Releases provider.
//!
//! Profile rules map an installed application to a repository. The provider
//! asks the API for the latest release, compares versions and can download,
//! verify and run the installer asset.

mod assets;
pub mod client;
pub mod gist;
#[cfg(not(target_os = "macos"))]
use crate::providers::install::{TempInstaller, run_installer};

use assets::{is_installer, select_asset, select_wsl_asset, verify_sha256};

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

use crate::config::AppRule;
use crate::matching::{self, RepoMatch};
use crate::model::{AppUpdate, InstalledApp, Scope};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;
use client::{GithubClient, Release, RepoInfo};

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
    let (latest_tag, latest_released, compatible_assets, selected_asset, warning) = match (
        release, error,
    ) {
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
        (None, Some(ProviderError::NoRelease(message))) => (
            None,
            None,
            Vec::new(),
            None,
            Some(format!(
                "{message}; choose a repository that publishes GitHub releases with installer assets"
            )),
        ),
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

impl Github {
    /// Checks host rules, excluding rules scoped to a WSL distribution.
    pub(crate) fn check_host(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut found = ProviderCheck::default();
        let host_rules: Vec<AppRule> = self
            .rules
            .iter()
            .filter(|rule| rule.distro.is_none())
            .cloned()
            .collect();
        self.check_rules(&host_rules, apps, None, &mut found);
        found
    }

    /// Checks rules scoped to WSL distributions against their package inventories.
    #[cfg(windows)]
    pub(crate) fn check_wsl(&self) -> ProviderCheck {
        let mut found = ProviderCheck::default();
        let mut by_distro: BTreeMap<String, Vec<AppRule>> = BTreeMap::new();
        for rule in &self.rules {
            if let Some(distro) = &rule.distro {
                by_distro
                    .entry(distro.clone())
                    .or_default()
                    .push(rule.clone());
            }
        }
        for (distro, rules) in by_distro {
            let wsl_apps = crate::wsl::installed_apps_in(&distro);
            self.check_rules(&rules, &wsl_apps, Some(&distro), &mut found);
        }
        found
    }

    /// Checks one set of rules against an inventory in a single scope.
    fn check_rules(
        &self,
        rules: &[AppRule],
        apps: &[InstalledApp],
        distro: Option<&str>,
        found: &mut ProviderCheck,
    ) {
        let inventory: BTreeMap<String, &InstalledApp> = apps
            .iter()
            .map(|app| (normalize::name(&app.name), app))
            .collect();
        for rule in rules {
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
                let scope = distro.map_or(Scope::Host, |distro| Scope::Wsl {
                    distro: distro.to_owned(),
                });
                found.updates.push(AppUpdate {
                    app: updated_app,
                    package: rule.id.clone(),
                    available: release.tag_name,
                    provider: "github".to_owned(),
                    source: distro.map(|_| "github".to_owned()),
                    current_released,
                    available_released,
                    release_notes: release
                        .body
                        .as_deref()
                        .map(str::trim)
                        .filter(|body| !body.is_empty())
                        .map(str::to_owned),
                    release_url: release.html_url.clone(),
                    scope,
                });
            }
        }
    }
}

impl Provider for Github {
    fn id(&self) -> &'static str {
        "github"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let found = self.check_host(apps);
        #[cfg(windows)]
        let found = {
            let mut found = found;
            let scoped = self.check_wsl();
            found.updates.extend(scoped.updates);
            found.errors.extend(scoped.errors);
            found.leftovers.extend(scoped.leftovers);
            found
        };
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let distro = update.scope.wsl_distro();
        let rule = self
            .rules
            .iter()
            .find(|rule| rule.id == update.package && rule.distro.as_deref() == distro)
            .ok_or_else(|| {
                ProviderError::Unavailable(format!("no github rule for {}", update.package))
            })?;
        let release = self.client.latest_release(&rule.id)?;
        if let Some(distro) = distro {
            let asset = select_wsl_asset(&release, rule.asset_pattern()).ok_or_else(|| {
                ProviderError::Unavailable(format!(
                    "github {}: no Linux installer asset for WSL",
                    rule.id
                ))
            })?;
            let bytes = self.client.download(asset)?;
            let expected = rule.sha256.as_deref().or(asset.digest.as_deref());
            if expected.is_none() {
                return Err(ProviderError::Unavailable(format!(
                    "github {}: WSL installs require a sha256 rule or asset digest",
                    rule.id
                )));
            }
            verify_sha256(&bytes, expected)?;
            #[cfg(windows)]
            {
                return crate::wsl::install_github_asset(distro, &asset.name, &bytes, rule);
            }
            #[cfg(not(windows))]
            {
                let _ = distro;
                return Err(ProviderError::Unsupported);
            }
        }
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

#[cfg(test)]
mod tests;
