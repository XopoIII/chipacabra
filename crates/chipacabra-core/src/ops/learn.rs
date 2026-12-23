//! Unmanaged-app detection and GitHub rule learning.

use std::collections::BTreeSet;

use super::github_provider;
use crate::config::{AppRule, Profile};
use crate::matching::{self, RepoMatch};
use crate::model::InstalledApp;
use crate::providers::ProviderError;
use crate::scan::normalize;
use hint::metadata_repo_hint;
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
pub fn unmanaged_reason(app: &InstalledApp) -> String {
    unmanaged_reason_message(app).fallback
}

/// Explains why an installed application has no update source as a translatable message.
pub fn unmanaged_reason_message(app: &InstalledApp) -> crate::i18n::TextMessage {
    let name = app.name.to_lowercase();
    let publisher = app.publisher.as_deref().unwrap_or_default().to_lowercase();
    if publisher.contains("crypto-pro")
        || publisher
            .contains("\u{043a}\u{0440}\u{0438}\u{043f}\u{0442}\u{043e}\u{043f}\u{0440}\u{043e}")
        || name.contains("crypto pro")
        || name.contains("crypto-pro")
        || name.contains("\u{043a}\u{0440}\u{0438}\u{043f}\u{0442}\u{043e}\u{043f}\u{0440}\u{043e}")
    {
        return crate::i18n::TextMessage::new(
            "reason.cryptoPro",
            "CryptoPro component: update through the CryptoPro CSP installer from cryptopro.ru.",
        );
    }
    if publisher.contains("rostelecom")
        || name.contains("rostelecom")
        || name.contains("\u{044d}\u{043b}\u{0435}\u{043a}\u{0442}\u{0440}\u{043e}\u{043d}\u{043d}\u{043e}\u{0433}\u{043e} \u{043f}\u{0440}\u{0430}\u{0432}\u{0438}\u{0442}\u{0435}\u{043b}\u{044c}\u{0441}\u{0442}\u{0432}\u{0430}")
    {
        return crate::i18n::TextMessage::new(
            "reason.rostelecom",
            "Rostelecom/Gosuslugi plugin: update from the Gosuslugi website or the installer you downloaded it from.",
        );
    }
    if name.contains("realtek") {
        return crate::i18n::TextMessage::new(
            "reason.realtek",
            "Realtek component: update the driver through Windows Update or your PC manufacturer's support site.",
        );
    }
    if name.contains("nvidia") {
        return crate::i18n::TextMessage::new(
            "reason.nvidia",
            "NVIDIA component: update drivers through NVIDIA App (Microsoft Store) or nvidia.com/drivers; FrameView and SDK ship with the driver.",
        );
    }
    if name.contains("intel") {
        return crate::i18n::TextMessage::new(
            "reason.intel",
            "Intel component: update through Intel Driver & Support Assistant, Windows Update or your PC manufacturer's support site.",
        );
    }
    if app.entry_id.as_str().contains("steam app") {
        return crate::i18n::TextMessage::new(
            "reason.steam",
            "Steam content: updates are delivered automatically by Steam.",
        );
    }
    if name.contains("microsoft edge") {
        return crate::i18n::TextMessage::new(
            "reason.edge",
            "Microsoft Edge updates itself through the browser's built-in updater.",
        );
    }
    if name.contains("office")
        || name.contains("microsoft 365")
        || name.contains("project")
        || name.contains("teams")
        || name.contains("visual studio")
        || name.contains("windows sdk")
        || name.contains("update health tools")
        || name.contains("subsystem for linux update")
        || name.contains("xbox service")
    {
        return crate::i18n::TextMessage::new(
            "reason.office",
            "Component updated by Windows Update, Microsoft Office Click-to-Run or the Visual Studio Installer.",
        );
    }
    #[cfg(windows)]
    {
        if app.source == crate::model::InstallSource::AppxPackage {
            return crate::i18n::TextMessage::new(
                "reason.msStore",
                "Microsoft Store app: updates are delivered by the Store.",
            );
        }
        crate::i18n::TextMessage::new(
            "reason.windowsDefault",
            "Not listed by winget or the Microsoft Store and no profile rule matches this application. Use Find source to search for a source.",
        )
    }
    #[cfg(target_os = "macos")]
    {
        crate::i18n::TextMessage::new(
            "reason.macosDefault",
            "No Homebrew, Mac App Store or Sparkle source metadata and no profile rule matches this application.",
        )
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        crate::i18n::TextMessage::new(
            "reason.otherDefault",
            "No provider covers this application and no profile rule matches it.",
        )
    }
}

/// Installed applications without an update source, with explanations.
pub fn unmanaged_details(profile: &Profile, apps: &[InstalledApp]) -> Vec<UnmanagedApp> {
    unmanaged_apps(profile, apps)
        .into_iter()
        .map(|app| UnmanagedApp {
            reason: unmanaged_reason(&app),
            name: app.name,
        })
        .collect()
}

/// Installed applications that no provider or profile rule can update.
///
/// On macOS provenance metadata (cask, formula, App Store, Sparkle feed) and
/// profile rules count as coverage. On Windows a package reported by
/// `winget list`, manager metadata or a profile rule counts.
pub fn unmanaged_apps(profile: &Profile, apps: &[InstalledApp]) -> Vec<InstalledApp> {
    unmanaged_apps_with_updates(profile, apps, &[], &[])
}

/// Installed applications left uncovered after providers have checked the
/// inventory.
///
/// Any application matched by an offered or skipped update is covered even
/// when winget/host metadata alone cannot prove it, which keeps the unmanaged
/// list disjoint from the update and up-to-date lists.
pub fn unmanaged_apps_with_updates(
    profile: &Profile,
    apps: &[InstalledApp],
    updates: &[crate::model::AppUpdate],
    skipped: &[crate::model::AppUpdate],
) -> Vec<InstalledApp> {
    let rule_names: BTreeSet<String> = profile
        .apps
        .iter()
        .map(|rule| normalize::coverage_key(&rule.name))
        .collect();
    let update_entry_ids: BTreeSet<&str> = updates
        .iter()
        .chain(skipped)
        .map(|update| update.app.entry_id.as_str())
        .collect();
    let update_names: BTreeSet<String> = updates
        .iter()
        .chain(skipped)
        .map(|update| normalize::coverage_key(&update.app.name))
        .collect();
    #[cfg(windows)]
    let winget_managed = crate::providers::winget::managed_entry_ids(apps);
    apps.iter()
        .filter(|app| !app.meta.orphaned && !system_appx(app))
        .filter(|app| {
            let key = normalize::coverage_key(&app.name);
            let matched = rule_names.contains(&key)
                || update_entry_ids.contains(app.entry_id.as_str())
                || update_names.contains(&key)
                || app.meta.ecosystem.is_some();
            #[cfg(target_os = "macos")]
            let covered = matched || macos_managed(app);
            #[cfg(windows)]
            let covered = matched
                || winget_managed.contains(&app.entry_id)
                || app.meta.scoop_package.is_some()
                || app.meta.chocolatey_package.is_some()
                || crate::providers::roblox::covers(app)
                || super::coverage::self_managed(app).is_some();
            #[cfg(not(any(windows, target_os = "macos")))]
            let covered = matched;
            !covered
        })
        .cloned()
        .collect()
}

/// Inbox and OS `AppX` components updated with Windows or the Store, not
/// individual applications the user manages.
fn system_appx(app: &InstalledApp) -> bool {
    if app.source != crate::model::InstallSource::AppxPackage {
        return false;
    }
    app.publisher.as_deref().is_some_and(|publisher| {
        let publisher = publisher.to_ascii_lowercase();
        publisher.starts_with("microsoft") || publisher.starts_with("windows")
    })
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
    /// Whether the repository came from the app's bundled update metadata.
    pub from_metadata: bool,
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
    let normalized = normalize::name(name);
    let installed = apps
        .iter()
        .find(|app| normalize::name(&app.name) == normalized);
    let (repo, matched, from_metadata) = if let Some(repo) = repo {
        let parsed =
            parse_repo_ref(repo).ok_or_else(|| LearnError::InvalidRepo(repo.to_owned()))?;
        (parsed, false, false)
    } else if let Some(hint) = installed.and_then(metadata_repo_hint)
        && let Ok(preview) = github_provider(profile).preview_repo(&hint)
        && preview.latest_tag.is_some()
        && preview.selected_asset.is_some()
    {
        (preview.full_name, true, true)
    } else {
        let matches = search_github(profile, apps, name)?;
        if let Some(best) = matching::pick(&matches) {
            (best.candidate.full_name.clone(), true, false)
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
        distro: None,
    };
    profile.upsert(rule);
    Ok(LearnResult {
        repo,
        matched,
        from_metadata,
    })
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
    let provider = github_provider(profile);
    if let Some(hint) = metadata_repo_hint(&app)
        && let Ok(preview) = provider.preview_repo(&hint)
    {
        let candidate = matching::RepoCandidate {
            full_name: preview.full_name,
            description: preview.description,
            stars: preview.stars,
            archived: preview.archived,
            fork: preview.fork,
            language: preview.language,
            pushed_at: preview.pushed_at,
            updated_at: None,
            html_url: preview.html_url,
        };
        return Ok(vec![RepoMatch {
            candidate,
            score: 100,
        }]);
    }
    provider.suggest(&app).map_err(LearnError::Provider)
}

mod hint;
mod packages;
#[cfg(test)]
pub(super) use packages::parse_search_table;
pub use packages::{PackageCandidate, learn_package, search_winget};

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
mod tests;
