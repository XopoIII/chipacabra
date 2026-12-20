//! Unmanaged-app detection and GitHub rule learning.

use std::collections::BTreeSet;

use super::github_provider;
use crate::config::{AppRule, Profile};
use crate::matching::{self, RepoMatch};
use crate::model::InstalledApp;
use crate::providers::ProviderError;
use crate::scan::normalize;
use serde::Serialize;

/// One installed application without an update source and why it is listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmanagedApp {
    /// Display name as printed by `scan`.
    pub name: String,
    /// Human-readable explanation of why no source covers the app.
    pub reason: String,
}

/// Explains why an installed application has no update source.
pub fn unmanaged_reason(_app: &InstalledApp) -> &'static str {
    #[cfg(windows)]
    {
        "Not listed by winget and no GitHub rule matches this application."
    }
    #[cfg(target_os = "macos")]
    {
        "No Homebrew, Mac App Store or Sparkle source metadata and no GitHub rule matches this application."
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        "No provider covers this application and no GitHub rule matches it."
    }
}

/// Installed applications without an update source, with explanations.
pub fn unmanaged_details(profile: &Profile, apps: &[InstalledApp]) -> Vec<UnmanagedApp> {
    unmanaged_apps(profile, apps)
        .into_iter()
        .map(|app| UnmanagedApp {
            reason: unmanaged_reason(&app).to_owned(),
            name: app.name,
        })
        .collect()
}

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
            let covered = github
                || winget_managed.contains(&app.entry_id)
                || app.meta.scoop_package.is_some()
                || app.meta.chocolatey_package.is_some();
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
        || app.meta.macports_port.is_some()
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
    /// The supplied repository reference is not `owner/repo` or a GitHub URL.
    InvalidRepo(String),
}

impl std::fmt::Display for LearnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoMatch => f.write_str("no GitHub repository looks like this application"),
            Self::Ambiguous(_) => f.write_str("ambiguous GitHub repository match"),
            Self::Provider(error) => write!(f, "{error}"),
            Self::InvalidRepo(raw) => {
                write!(
                    f,
                    "invalid GitHub repository: {raw:?}; use owner/repo or a GitHub URL"
                )
            }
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
        let parsed =
            parse_repo_ref(repo).ok_or_else(|| LearnError::InvalidRepo(repo.to_owned()))?;
        (parsed, false)
    } else {
        let matches = search_github(profile, apps, name)?;
        if let Some(best) = matching::pick(&matches) {
            (best.candidate.full_name.clone(), true)
        } else if matches.is_empty() {
            return Err(LearnError::NoMatch);
        } else {
            return Err(LearnError::Ambiguous(matches));
        }
    };
    let existing = profile.find(name, "github").cloned();
    let mut assets = existing
        .as_ref()
        .map_or_else(std::collections::BTreeMap::new, |rule| rule.assets.clone());
    if let Some(asset) = asset.map(str::trim).filter(|asset| !asset.is_empty()) {
        assets.insert(crate::config::platform_key(), asset.to_owned());
    }
    let rule = AppRule {
        name: name.to_owned(),
        provider: "github".to_owned(),
        id: repo.clone(),
        pin: existing.as_ref().and_then(|rule| rule.pin.clone()),
        asset: existing.as_ref().and_then(|rule| rule.asset.clone()),
        silent_args: silent_args
            .map(str::to_owned)
            .or_else(|| existing.as_ref().and_then(|rule| rule.silent_args.clone())),
        sha256: existing.as_ref().and_then(|rule| rule.sha256.clone()),
        skip: existing
            .as_ref()
            .map_or_else(Vec::new, |rule| rule.skip.clone()),
        auto: existing.as_ref().is_some_and(|rule| rule.auto),
        assets,
    };
    profile.upsert(rule);
    Ok(LearnResult { repo, matched })
}

/// Searches GitHub repositories for an installed application by display name.
///
/// # Errors
/// Returns [`LearnError::Provider`] when the GitHub search request fails.
pub fn search_github(
    profile: &Profile,
    apps: &[InstalledApp],
    name: &str,
) -> Result<Vec<RepoMatch>, LearnError> {
    let normalized = normalize::name(name);
    let app = apps
        .iter()
        .find(|app| normalize::name(&app.name) == normalized)
        .cloned()
        .unwrap_or_else(|| synthetic_app(name));
    github_provider(profile)
        .suggest(&app)
        .map_err(LearnError::Provider)
}

/// Validates a repository reference and previews its latest release.
///
/// # Errors
/// Returns [`LearnError::InvalidRepo`] for malformed references and
/// [`LearnError::Provider`] when the GitHub request fails.
pub fn preview_github(input: &str) -> Result<crate::providers::github::RepoPreview, LearnError> {
    let repo = parse_repo_ref(input).ok_or_else(|| LearnError::InvalidRepo(input.to_owned()))?;
    github_provider(&Profile::default())
        .preview_repo(&repo)
        .map_err(LearnError::Provider)
}

/// Parses `owner/repo` or a GitHub URL into a canonical `owner/repo` reference.
pub fn parse_repo_ref(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let path = lower
        .find("github.com/")
        .map_or(trimmed, |index| &trimmed[index + "github.com/".len()..]);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    let valid_owner = !owner.is_empty()
        && owner
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-');
    let valid_repo = !repo.is_empty()
        && repo != "."
        && repo != ".."
        && repo.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        });
    (valid_owner && valid_repo).then(|| format!("{owner}/{repo}"))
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

#[cfg(test)]
mod tests {
    use super::{learn_github, parse_repo_ref, unmanaged_details};
    use crate::config::Profile;
    use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

    #[test]
    fn parses_github_references_and_urls() {
        assert_eq!(
            parse_repo_ref("https://github.com/amnezia-vpn/amnezia-client/"),
            Some("amnezia-vpn/amnezia-client".to_owned())
        );
        assert_eq!(
            parse_repo_ref("github.com/amnezia-vpn/amnezia-client.git"),
            Some("amnezia-vpn/amnezia-client".to_owned())
        );
        assert_eq!(
            parse_repo_ref("https://github.com/owner/repo/releases/latest?x=1"),
            Some("owner/repo".to_owned())
        );
        assert_eq!(parse_repo_ref("owner/repo"), Some("owner/repo".to_owned()));
        assert_eq!(parse_repo_ref("not a repository"), None);
        assert_eq!(parse_repo_ref("https://example.com/owner/repo"), None);
    }

    #[test]
    fn explicit_asset_is_saved_for_the_current_platform() {
        let mut profile = Profile::default();
        learn_github(
            &mut profile,
            &[],
            "Krita",
            Some("KDE/krita"),
            Some("-arm64.dmg"),
            None,
        )
        .expect("learns");
        let rule = &profile.apps[0];
        assert_eq!(rule.asset, None);
        assert_eq!(
            rule.assets
                .get(&crate::config::platform_key())
                .map(String::as_str),
            Some("-arm64.dmg")
        );
        assert_eq!(rule.asset_pattern(), Some("-arm64.dmg"));
    }

    #[test]
    fn unmanaged_details_include_a_reason() {
        let app = InstalledApp {
            entry_id: EntryId::new("test:loose"),
            name: "Loose App".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: crate::model::AppMeta::default(),
        };
        let details = unmanaged_details(&Profile::default(), &[app]);
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].name, "Loose App");
        assert_ne!(details[0].reason, "");
    }
}
