//! Check, skip, learn and blocker use cases.

use std::path::{Path, PathBuf};

use chipacabra_core::blockers::Blocker;
use chipacabra_core::config::Profile;
use chipacabra_core::matching::RepoMatch;
use chipacabra_core::model::AppUpdate;
use chipacabra_core::ops;
use chipacabra_core::state::CheckSnapshot;

use crate::context::{EventSink, OperationContext};
use crate::error::{AppError, AppResult};
use crate::events::AppEvent;
use crate::profile;
use crate::types::CheckResults;

/// Which providers a check should query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CheckMode {
    /// All host providers and WSL2 distributions.
    #[default]
    All,
    /// Host providers only.
    Host,
    /// WSL2 distributions only.
    Wsl,
}

/// Request parameters for one provider check.
#[derive(Debug, Clone)]
pub struct CheckRequest {
    /// Profile path passed explicitly by the frontend.
    pub profile_path: PathBuf,
    /// Which providers to query.
    pub mode: CheckMode,
    /// Whether to run Gist auto-sync before checking.
    pub sync: bool,
}

impl CheckRequest {
    /// Builds a full check request with auto-sync enabled.
    pub fn all(profile_path: PathBuf) -> Self {
        Self {
            profile_path,
            mode: CheckMode::All,
            sync: true,
        }
    }
}

/// Runs a provider check and returns serializable results.
pub fn check(
    request: &CheckRequest,
    context: &OperationContext,
    events: EventSink<'_>,
) -> AppResult<CheckResults> {
    context.scope(|| check_scoped(request, context, events))
}

/// Runs a check inside an already active cancellation scope.
fn check_scoped(
    request: &CheckRequest,
    context: &OperationContext,
    events: EventSink<'_>,
) -> AppResult<CheckResults> {
    let sync_error = if request.sync {
        profile::auto_sync(&request.profile_path)
    } else {
        None
    };
    let profile = profile::load(&request.profile_path)?;
    let progress_sink = &mut |label: &str, percent: u8| {
        events(AppEvent::CheckProgress {
            label: label.to_owned(),
            percent,
        });
    };
    let report = match request.mode {
        CheckMode::All => ops::check_with_progress(&profile, progress_sink),
        CheckMode::Host => ops::check_host_with_progress(&profile, progress_sink),
        CheckMode::Wsl => ops::check_wsl_with_progress(&profile, progress_sink),
    };
    if context.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let _ = CheckSnapshot::from_report(&report).save();
    Ok(CheckResults::from_report(&report, sync_error))
}

/// Runs a check without progress events.
pub fn check_silent(
    profile_path: &Path,
    mode: CheckMode,
    context: &OperationContext,
) -> AppResult<CheckResults> {
    let request = CheckRequest {
        profile_path: profile_path.to_path_buf(),
        mode,
        sync: false,
    };
    check(&request, context, &mut crate::ignore_event)
}

/// Remembers the offered version of one update as skipped.
pub fn skip_update(profile_path: &Path, update: &AppUpdate) -> AppResult<()> {
    let mut profile = profile::load(profile_path)?;
    profile.skip_update(update);
    profile::save_and_sync(&profile, profile_path)
}

/// Clears every skipped version of a package id.
pub fn unskip_package(profile_path: &Path, package: &str) -> AppResult<usize> {
    let mut profile = profile::load(profile_path)?;
    let changed = profile.unskip_package(package);
    if changed > 0 {
        profile::save_and_sync(&profile, profile_path)?;
    }
    Ok(changed)
}

/// Restores one skipped offered version.
pub fn unskip_update(profile_path: &Path, update: &AppUpdate) -> AppResult<bool> {
    let mut profile = profile::load(profile_path)?;
    let changed = profile.unskip_update(update);
    if changed {
        profile::save_and_sync(&profile, profile_path)?;
    }
    Ok(changed)
}

/// Converts a learning/search error into the shared application error.
fn learn_error(error: ops::LearnError) -> AppError {
    match error {
        ops::LearnError::Provider(error) => AppError::from(error),
        other => AppError::message("learn.failed", other.to_string()),
    }
}

/// Searches GitHub repositories for an application name.
pub fn search_github(
    profile: &Profile,
    apps: &[chipacabra_core::model::InstalledApp],
    name: &str,
) -> AppResult<Vec<RepoMatch>> {
    ops::search_github(profile, apps, name).map_err(learn_error)
}

/// Searches package-manager candidates for an application name.
pub fn search_package_sources(name: &str) -> AppResult<Vec<ops::PackageCandidate>> {
    ops::search_winget(name).map_err(learn_error)
}

/// Validates a repository reference and previews its latest release.
pub fn preview_github(repo: &str) -> AppResult<chipacabra_core::providers::github::RepoPreview> {
    ops::preview_github(repo).map_err(learn_error)
}

/// Saves a GitHub rule for an installed application and optionally syncs it.
pub fn learn_github(
    profile_path: &Path,
    name: &str,
    repo: Option<&str>,
    asset: Option<&str>,
    silent_args: Option<&str>,
    sync_gist: bool,
) -> AppResult<ops::LearnResult> {
    let mut profile = profile::load(profile_path)?;
    let apps = chipacabra_core::scan::installed_apps();
    let result = ops::learn_github(&mut profile, &apps, name, repo, asset, silent_args).map_err(
        |error| match error {
            ops::LearnError::Ambiguous(matches) => {
                let names = matches
                    .iter()
                    .take(3)
                    .map(|matched| matched.candidate.full_name.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                AppError::message(
                    "learn.ambiguous",
                    format!("ambiguous GitHub match: {names}"),
                )
            }
            ops::LearnError::NoMatch => AppError::message(
                "learn.noMatch",
                format!("no GitHub repository matches \"{name}\""),
            ),
            ops::LearnError::InvalidRepo(raw) => AppError::message(
                "learn.invalidRepo",
                format!("invalid GitHub repository {raw:?}"),
            ),
            ops::LearnError::Provider(error) => AppError::from(error),
        },
    )?;
    if sync_gist {
        profile::save_and_sync(&profile, profile_path)?;
    } else {
        profile::save(&profile, profile_path)?;
    }
    Ok(result)
}

/// Saves a package-manager rule for an installed application.
pub fn learn_package(
    profile_path: &Path,
    name: &str,
    provider: &str,
    id: &str,
    sync_gist: bool,
) -> AppResult<String> {
    let mut profile = profile::load(profile_path)?;
    let saved = ops::learn_package(&mut profile, name, provider, id)
        .map_err(|error| AppError::message("learn.package", error.to_string()))?;
    if sync_gist {
        profile::save_and_sync(&profile, profile_path)?;
    } else {
        profile::save(&profile, profile_path)?;
    }
    Ok(saved)
}

/// Scans installed applications on this machine.
pub fn installed_apps() -> Vec<chipacabra_core::model::InstalledApp> {
    chipacabra_core::scan::installed_apps()
}

/// Filters the scanned inventory to applications without an update source.
pub fn unmanaged_apps(
    profile: &Profile,
    apps: &[chipacabra_core::model::InstalledApp],
) -> Vec<chipacabra_core::model::InstalledApp> {
    ops::unmanaged_apps(profile, apps)
}

/// Detects processes blocking one update.
pub fn detect_blockers(update: &AppUpdate) -> Vec<Blocker> {
    chipacabra_core::blockers::detect(update)
}

/// Closes blocking processes.
pub fn close_blockers(blockers: &[Blocker]) -> AppResult<()> {
    chipacabra_core::blockers::close(blockers).map_err(AppError::other)
}

/// Formats blockers for display.
pub fn describe_blockers(blockers: &[Blocker]) -> String {
    chipacabra_core::blockers::describe(blockers)
}

/// Checks only GitHub rules for one app after learning a source.
pub fn check_github_app(
    profile: &Profile,
    apps: &[chipacabra_core::model::InstalledApp],
    name: &str,
) -> chipacabra_core::providers::ProviderCheck {
    ops::check_github_app(profile, apps, name)
}

/// Checks package-manager rules for one app after learning a source.
pub fn check_package_app(
    profile: &Profile,
    apps: &[chipacabra_core::model::InstalledApp],
    name: &str,
) -> chipacabra_core::providers::ProviderCheck {
    ops::check_package_app(profile, apps, name)
}
