//! Unmanaged-app detection and GitHub rule learning.

use std::collections::BTreeSet;

use super::github_provider;
use crate::config::{AppRule, Profile};
use crate::matching::{self, RepoMatch};
use crate::model::InstalledApp;
use crate::providers::ProviderError;
use crate::scan::normalize;

/// Installed applications that no provider or profile rule can update.
///
/// On macOS provenance metadata (cask, formula, App Store, Sparkle feed) and
/// GitHub rules count as coverage. On Windows a package reported by
/// `winget list` or a matching GitHub rule counts.
pub fn unmanaged_apps(profile: &Profile, apps: &[InstalledApp]) -> Vec<InstalledApp> {
    let github_names: BTreeSet<String> = profile
        .apps
        .iter()
        .filter(|rule| rule.provider == "github")
        .map(|rule| normalize::name(&rule.name))
        .collect();
    #[cfg(windows)]
    let winget_managed = crate::providers::winget::managed_entry_ids(apps);
    apps.iter()
        .filter(|app| !app.meta.orphaned)
        .filter(|app| {
            let github = github_names.contains(&normalize::name(&app.name));
            #[cfg(target_os = "macos")]
            let covered = github || macos_managed(app);
            #[cfg(windows)]
            let covered = github || winget_managed.contains(&app.entry_id);
            #[cfg(not(any(windows, target_os = "macos")))]
            let covered = github;
            !covered
        })
        .cloned()
        .collect()
}

/// Whether macOS provenance says a provider can update this application.
#[cfg(target_os = "macos")]
fn macos_managed(app: &InstalledApp) -> bool {
    use crate::model::InstallSource;
    matches!(
        app.source,
        InstallSource::HomebrewCask | InstallSource::MacAppStore | InstallSource::PackageManager
    ) || app.meta.cask_token.is_some()
        || app.meta.formula.is_some()
        || app.meta.adam_id.is_some()
        || (app.meta.sparkle_feed.is_some() && app.meta.sparkle_public_key.is_some())
}

/// Error from looking up or adding a GitHub rule for an application.
#[derive(Debug)]
pub enum LearnError {
    /// GitHub returned no plausible repository.
    NoMatch,
    /// Several candidates tied closely enough that a human should choose.
    Ambiguous(Vec<RepoMatch>),
    /// The GitHub request itself failed.
    Provider(ProviderError),
}

impl std::fmt::Display for LearnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoMatch => f.write_str("no GitHub repository looks like this application"),
            Self::Ambiguous(_) => f.write_str("ambiguous GitHub repository match"),
            Self::Provider(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LearnError {}

/// Result of learning a GitHub rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearnResult {
    /// Repository rule written to the profile.
    pub repo: String,
    /// Whether the repository was picked automatically by heuristic search.
    pub matched: bool,
}

/// Adds or updates a GitHub rule in `profile`.
///
/// Without `repo`, searches GitHub and accepts only a confident match.
/// Existing rule fields (`pin`, `skip`, `asset`, `silent_args`, `sha256`) are
/// preserved when the caller omits the matching arguments.
///
/// # Errors
/// Returns [`LearnError`] when the search fails, finds no match or is ambiguous.
pub fn learn_github(
    profile: &mut Profile,
    apps: &[InstalledApp],
    name: &str,
    repo: Option<&str>,
    asset: Option<&str>,
    silent_args: Option<&str>,
) -> Result<LearnResult, LearnError> {
    let (repo, matched) = if let Some(repo) = repo {
        (repo.to_owned(), false)
    } else {
        let normalized = normalize::name(name);
        let app = apps
            .iter()
            .find(|app| normalize::name(&app.name) == normalized)
            .cloned()
            .unwrap_or_else(|| synthetic_app(name));
        let matches = github_provider(profile)
            .suggest(&app)
            .map_err(LearnError::Provider)?;
        if let Some(best) = matching::pick(&matches) {
            (best.candidate.full_name.clone(), true)
        } else if matches.is_empty() {
            return Err(LearnError::NoMatch);
        } else {
            return Err(LearnError::Ambiguous(matches));
        }
    };
    let existing = profile.find(name, "github").cloned();
    let rule = AppRule {
        name: name.to_owned(),
        provider: "github".to_owned(),
        id: repo.clone(),
        pin: existing.as_ref().and_then(|rule| rule.pin.clone()),
        asset: asset
            .map(str::to_owned)
            .or_else(|| existing.as_ref().and_then(|rule| rule.asset.clone())),
        silent_args: silent_args
            .map(str::to_owned)
            .or_else(|| existing.as_ref().and_then(|rule| rule.silent_args.clone())),
        sha256: existing.as_ref().and_then(|rule| rule.sha256.clone()),
        skip: existing
            .as_ref()
            .map_or_else(Vec::new, |rule| rule.skip.clone()),
        auto: existing.as_ref().is_some_and(|rule| rule.auto),
    };
    profile.upsert(rule);
    Ok(LearnResult { repo, matched })
}

/// An entry standing in for an application that is not installed here.
fn synthetic_app(name: &str) -> InstalledApp {
    InstalledApp {
        entry_id: crate::model::EntryId::new("learn"),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: crate::model::ReportedVersions::default(),
        source: crate::model::InstallSource::PackageManager,
        install: crate::model::InstallInfo::default(),
        uninstall: None,
        meta: crate::model::AppMeta::default(),
    }
}
