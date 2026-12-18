//! Update operations shared by the CLI and the TUI.

use std::collections::BTreeSet;

use crate::cache;
use crate::config::{AppRule, Profile};
use crate::leftovers::Leftover;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::Provider;
use crate::providers::ProviderError;
#[cfg(target_os = "macos")]
use crate::providers::appstore::AppStore;
#[cfg(target_os = "macos")]
use crate::providers::brew::Brew;
#[cfg(windows)]
use crate::providers::chocolatey::Chocolatey;
#[cfg(windows)]
use crate::providers::drivers::Drivers;
use crate::providers::github::Github;
#[cfg(target_os = "macos")]
use crate::providers::macports::MacPorts;
#[cfg(windows)]
use crate::providers::msstore::MsStore;
#[cfg(windows)]
use crate::providers::scoop::Scoop;
#[cfg(target_os = "macos")]
use crate::providers::sparkle::Sparkle;
#[cfg(windows)]
use crate::providers::winget::Winget;
use crate::scan;
use crate::scan::normalize;
#[cfg(windows)]
use crate::wsl::Wsl;

/// Outcome of checking every configured provider.
#[derive(Debug, Default)]
pub struct CheckReport {
    /// Updates offered, sorted deterministically by name and package.
    pub updates: Vec<AppUpdate>,
    /// Providers that failed while checking.
    pub errors: Vec<ProviderError>,
    /// Orphaned uninstall entries and broken shortcuts that can be cleaned up.
    pub leftovers: Vec<Leftover>,
    /// Installed applications no provider or rule knows how to update.
    pub unmanaged: Vec<InstalledApp>,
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
            if github_names.contains(&normalize::name(&app.name)) {
                return false;
            }
            #[cfg(target_os = "macos")]
            if macos_managed(app) {
                return false;
            }
            #[cfg(windows)]
            if winget_managed.contains(&app.entry_id) {
                return false;
            }
            true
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
        InstallSource::HomebrewCask
            | InstallSource::MacAppStore
            | InstallSource::PackageManager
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
    Ambiguous(Vec<crate::matching::RepoMatch>),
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
    let (repo, matched) = match repo {
        Some(repo) => (repo.to_owned(), false),
        None => {
            let normalized = normalize::name(name);
            let app = apps
                .iter()
                .find(|app| normalize::name(&app.name) == normalized)
                .cloned()
                .unwrap_or_else(|| synthetic_app(name));
            let matches = github_provider(profile)
                .suggest(&app)
                .map_err(LearnError::Provider)?;
            if let Some(best) = crate::matching::pick(&matches) {
                (best.candidate.full_name.clone(), true)
            } else if matches.is_empty() {
                return Err(LearnError::NoMatch);
            } else {
                return Err(LearnError::Ambiguous(matches));
            }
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

/// Splits scanned apps into live entries and orphan names that must not get updates.
fn split_inventory(apps: Vec<InstalledApp>) -> (Vec<InstalledApp>, BTreeSet<String>) {
    let live_names: BTreeSet<String> = apps
        .iter()
        .filter(|app| !app.meta.orphaned)
        .map(|app| normalize::name(&app.name))
        .collect();
    let orphan_names: BTreeSet<String> = apps
        .iter()
        .filter(|app| app.meta.orphaned)
        .map(|app| normalize::name(&app.name))
        .filter(|name| !live_names.contains(name))
        .collect();
    let live = apps.into_iter().filter(|app| !app.meta.orphaned).collect();
    (live, orphan_names)
}

/// Checks every configured provider against the scanned inventory.
pub fn check(profile: &Profile) -> CheckReport {
    check_with_progress(profile, |_, _| {})
}

/// Checks every configured provider, reporting the current stage and an
/// approximate percentage through `progress`.
///
/// Stage names reflect what is actually running on this system: Windows lists
/// winget, WSL and Windows Update drivers, macOS lists Homebrew, the Mac App
/// Store and Sparkle feeds.
pub fn check_with_progress<F>(profile: &Profile, mut progress: F) -> CheckReport
where
    F: FnMut(&str, u8),
{
    let github = profile.apps.iter().any(|rule| rule.provider == "github");
    #[cfg(windows)]
    let provider_count = 6 + usize::from(github);
    #[cfg(target_os = "macos")]
    let provider_count = 4 + usize::from(github);
    #[cfg(not(any(windows, target_os = "macos")))]
    let provider_count = usize::from(github);
    let provider_count = provider_count.max(1);
    let mut step = 0usize;
    let next_percent = |index: usize| -> u8 {
        let span = 74usize;
        let value = 18 + index * span / provider_count;
        u8::try_from(value.min(95)).unwrap_or(95)
    };

    progress("Scanning installed applications", 4);
    let scanned = scan::installed_apps();
    progress("Looking for leftover files", 12);
    let leftovers = crate::leftovers::scan(&scanned);
    let (apps, orphan_names) = split_inventory(scanned);
    let unmanaged = unmanaged_apps(profile, &apps);
    let mut report = CheckReport {
        leftovers,
        unmanaged,
        ..CheckReport::default()
    };
    #[cfg(windows)]
    {
        progress("Checking winget packages", next_percent(step));
        step += 1;
        collect(&Winget::new(profile), &apps, &mut report);
        progress("Checking Scoop packages", next_percent(step));
        step += 1;
        collect(&Scoop, &apps, &mut report);
        progress("Checking Chocolatey packages", next_percent(step));
        step += 1;
        collect(&Chocolatey, &apps, &mut report);
        progress("Checking Microsoft Store packages", next_percent(step));
        step += 1;
        collect(&MsStore, &apps, &mut report);
        progress("Checking WSL2 packages", next_percent(step));
        step += 1;
        collect(&Wsl, &apps, &mut report);
        progress("Checking Windows Update drivers", next_percent(step));
        step += 1;
        collect(&Drivers, &apps, &mut report);
    }
    #[cfg(target_os = "macos")]
    {
        progress("Checking Homebrew packages", next_percent(step));
        step += 1;
        collect(&Brew, &apps, &mut report);
        progress("Checking MacPorts packages", next_percent(step));
        step += 1;
        collect(&MacPorts, &apps, &mut report);
        progress("Checking the Mac App Store", next_percent(step));
        step += 1;
        let cache_dir = cache::cache_dir();
        collect(&AppStore::new(cache_dir.clone()), &apps, &mut report);
        progress("Checking Sparkle updates", next_percent(step));
        step += 1;
        collect(&Sparkle::new(cache_dir), &apps, &mut report);
    }
    if github {
        progress("Checking GitHub releases", next_percent(step));
        step += 1;
        collect(&github_provider(profile), &apps, &mut report);
    }
    let _ = step;
    progress("Combining results", 96);
    report.leftovers.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    // Winget reports packages from stale uninstall entries; never offer those.
    report.updates.retain(|update| {
        !update.scope.is_host() || !orphan_names.contains(&normalize::name(&update.app.name))
    });
    // One update per installed application: provider priority decides which
    // source wins when two of them see the same newer version.
    report.updates.sort_by(|left, right| {
        provider_priority(&left.provider)
            .cmp(&provider_priority(&right.provider))
            .then_with(|| normalize::name(&left.app.name).cmp(&normalize::name(&right.app.name)))
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| left.provider.cmp(&right.provider))
            .then_with(|| left.app.entry_id.cmp(&right.app.entry_id))
    });
    report
        .updates
        .dedup_by(|later, earlier| later.app.entry_id == earlier.app.entry_id);
    // Skipped versions are withheld until a different version is released.
    report.updates.retain(|update| !profile.skips_update(update));
    progress("Finishing up", 100);
    report
}

/// Runs one provider check, recording both its updates and its partial errors.
fn collect<P: Provider + ?Sized>(provider: &P, apps: &[InstalledApp], report: &mut CheckReport) {
    let found = provider.check(apps);
    report.updates.extend(found.updates);
    report.errors.extend(found.errors);
    report.leftovers.extend(found.leftovers);
}

/// Installs one update through the provider that offers it.
///
/// # Errors
/// Returns [`ProviderError`] when no provider knows the update or the
/// installation command fails.
pub fn install(profile: &Profile, update: &AppUpdate) -> Result<(), ProviderError> {
    match update.provider.as_str() {
        #[cfg(windows)]
        "winget" => Winget::default().update(update),
        #[cfg(windows)]
        "scoop" => Scoop.update(update),
        #[cfg(windows)]
        "chocolatey" => Chocolatey.update(update),
        #[cfg(windows)]
        "msstore" => MsStore.update(update),
        #[cfg(target_os = "macos")]
        "brew" => Brew.update(update),
        #[cfg(target_os = "macos")]
        "macports" => MacPorts.update(update),
        #[cfg(target_os = "macos")]
        "appstore" => AppStore::new(cache::cache_dir()).update(update),
        #[cfg(target_os = "macos")]
        "sparkle" => Sparkle::new(cache::cache_dir()).update(update),
        "github" => github_provider(profile).update(update),
        #[cfg(windows)]
        "wsl" => Wsl.update(update),
        #[cfg(windows)]
        "drivers" => Drivers.update(update),
        other => Err(ProviderError::Unavailable(format!(
            "unknown provider {other}"
        ))),
    }
}

/// Lower number wins when several providers offer an update for one app.
fn provider_priority(provider: &str) -> u8 {
    match provider {
        "brew" | "winget" => 0,
        "scoop" | "chocolatey" | "macports" | "msstore" | "appstore" => 1,
        "sparkle" => 2,
        "github" => 3,
        "wsl" => 4,
        "drivers" => 5,
        _ => 9,
    }
}

/// Builds the GitHub provider from the profile's rules and environment token.
pub fn github_provider(profile: &Profile) -> Github {
    let rules = profile
        .apps
        .iter()
        .filter(|rule| rule.provider == "github")
        .cloned()
        .collect();
    let token = std::env::var("GITHUB_TOKEN")
        .ok()
        .or_else(|| std::env::var("GH_TOKEN").ok());
    Github::new(rules, cache::cache_dir(), token)
}

#[cfg(test)]
mod tests {
    use super::CheckReport;
    use super::collect;
    use super::learn_github;
    use super::split_inventory;
    use super::unmanaged_apps;
    use crate::config::{AppRule, Profile};
    use crate::model::{
        AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };
    use crate::providers::{Provider, ProviderCheck, ProviderError};

    struct Partial;

    impl Provider for Partial {
        fn id(&self) -> &'static str {
            "partial"
        }

        fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
            ProviderCheck {
                updates: vec![AppUpdate {
                    app: InstalledApp {
                        entry_id: EntryId::new("test"),
                        name: "Test".to_owned(),
                        publisher: None,
                        version: None,
                        reported_versions: ReportedVersions::default(),
                        source: InstallSource::PackageManager,
                        install: InstallInfo::default(),
                        uninstall: None,

                        meta: crate::model::AppMeta::default(),
                    },
                    package: "test".to_owned(),
                    available: "2.0".to_owned(),
                    provider: "partial".to_owned(),
                    source: None,
                    current_released: None,
                    available_released: None,
                    release_notes: None,
                    release_url: None,
                    scope: crate::model::Scope::Host,
                }],
                errors: vec![ProviderError::Unavailable("one rule failed".to_owned())],
                leftovers: Vec::new(),
            }
        }
    }

    #[test]
    fn keeps_updates_when_a_provider_reports_partial_errors() {
        let mut report = CheckReport::default();
        collect(&Partial, &[], &mut report);
        assert_eq!(report.updates.len(), 1);
        assert_eq!(report.errors.len(), 1);
    }

    #[test]
    fn separates_orphans_from_live_inventory() {
        let live = InstalledApp {
            entry_id: EntryId::new("live"),
            name: "Krita".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: crate::model::AppMeta::default(),
        };
        let mut orphan = live.clone();
        orphan.entry_id = EntryId::new("orphan");
        orphan.name = "Gone App".to_owned();
        orphan.meta.orphaned = true;
        let mut stale_duplicate = orphan.clone();
        stale_duplicate.entry_id = EntryId::new("stale");
        stale_duplicate.name = "Krita".to_owned();
        let (apps, blocked) = split_inventory(vec![live, orphan, stale_duplicate]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].entry_id, EntryId::new("live"));
        assert!(blocked.contains("gone app"));
        assert!(!blocked.contains("krita"));
    }

    fn scanned(source: InstallSource, name: &str) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new(format!("id:{name}")),
            name: name.to_owned(),
            publisher: None,
            version: Some(crate::version::AppVersion::parse("1.0")),
            reported_versions: ReportedVersions::default(),
            source,
            install: InstallInfo::default(),
            uninstall: None,
            meta: crate::model::AppMeta::default(),
        }
    }

    #[test]
    fn reports_only_apps_no_provider_or_rule_covers() {
        let profile = Profile {
            apps: vec![AppRule {
                name: "Tracked".to_owned(),
                provider: "github".to_owned(),
                id: "owner/repo".to_owned(),
                pin: None,
                asset: None,
                silent_args: None,
                sha256: None,
                skip: Vec::new(),
                auto: false,
            }],
        };
        let apps = vec![
            scanned(InstallSource::WindowsRegistry, "Tracked"),
            scanned(InstallSource::WindowsRegistry, "Loose App"),
        ];
        let unmanaged = unmanaged_apps(&profile, &apps);
        assert_eq!(unmanaged.len(), 1);
        assert_eq!(unmanaged[0].name, "Loose App");
    }

    #[test]
    fn learn_with_explicit_repo_preserves_other_fields() {
        let mut profile = Profile {
            apps: vec![AppRule {
                name: "Krita".to_owned(),
                provider: "github".to_owned(),
                id: "old/repo".to_owned(),
                pin: Some("1.0".to_owned()),
                asset: Some("-setup.exe".to_owned()),
                silent_args: Some("/S".to_owned()),
                sha256: Some("abc".to_owned()),
                skip: vec!["2.0".to_owned()],
                auto: false,
            }],
        };
        let result = learn_github(
            &mut profile,
            &[],
            "Krita",
            Some("KDE/krita"),
            None,
            None,
        )
        .expect("explicit repo never searches");
        assert_eq!(result.repo, "KDE/krita");
        assert!(!result.matched);
        assert_eq!(profile.apps.len(), 1);
        assert_eq!(profile.apps[0].id, "KDE/krita");
        assert_eq!(profile.apps[0].pin.as_deref(), Some("1.0"));
        assert_eq!(profile.apps[0].skip, vec!["2.0".to_owned()]);
    }
}
