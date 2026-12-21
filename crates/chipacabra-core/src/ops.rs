//! Update operations shared by the CLI and the TUI.

use std::collections::BTreeSet;

use crate::cache;
use crate::config::Profile;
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
#[cfg(any(windows, target_os = "macos"))]
use crate::providers::ecosystem::EcosystemProvider;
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

mod learn;
mod remove;
mod up_to_date;

pub use learn::{
    LearnError, LearnResult, PackageCandidate, UnmanagedApp, learn_github, learn_package,
    parse_repo_ref, preview_github, search_github, search_winget, unmanaged_apps,
    unmanaged_apps_with_updates, unmanaged_details, unmanaged_reason,
};
use remove::provider_priority;
pub use remove::uninstall_update;
use up_to_date::up_to_date_apps;
pub use up_to_date::{UpToDateApp, managed_app_source};

/// Outcome of checking every configured provider.
#[derive(Debug, Default)]
pub struct CheckReport {
    /// Updates offered, sorted deterministically by name and package.
    pub updates: Vec<AppUpdate>,
    /// Updates withheld because their offered version is skipped in the profile.
    pub skipped: Vec<AppUpdate>,
    /// Managed applications with no active or skipped update.
    pub up_to_date: Vec<UpToDateApp>,
    /// Providers that failed while checking.
    pub errors: Vec<ProviderError>,
    /// Orphaned uninstall entries and broken shortcuts that can be cleaned up.
    pub leftovers: Vec<Leftover>,
    /// Installed applications no provider or rule knows how to update.
    pub unmanaged: Vec<InstalledApp>,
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
    progress("Scanning installed applications", 4);
    let scanned = scan::installed_apps();
    progress("Looking for leftover files", 12);
    let leftovers = crate::leftovers::scan(&scanned);
    let (apps, orphan_names) = split_inventory(scanned);
    let mut report = CheckReport {
        leftovers,
        ..CheckReport::default()
    };
    run_provider_checks(profile, &apps, github, &mut report, &mut progress);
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
    finish_skipped(profile, &apps, &mut report);
    progress("Finishing up", 100);
    report
}

/// Runs every provider stage, reporting progress through `progress`.
fn run_provider_checks<F>(
    profile: &Profile,
    apps: &[InstalledApp],
    github: bool,
    report: &mut CheckReport,
    progress: &mut F,
) where
    F: FnMut(&str, u8),
{
    #[cfg(any(windows, target_os = "macos"))]
    let ecosystem_count = crate::ecosystems::HOST_ECOSYSTEMS.len();
    #[cfg(windows)]
    let provider_count = 6 + ecosystem_count + usize::from(github);
    #[cfg(target_os = "macos")]
    let provider_count = 4 + ecosystem_count + usize::from(github);
    #[cfg(not(any(windows, target_os = "macos")))]
    let provider_count = usize::from(github);
    let mut runner = StageRunner {
        progress,
        step: 0,
        provider_count: provider_count.max(1),
    };
    #[cfg(windows)]
    {
        runner.check(
            "Checking winget packages",
            &Winget::new(profile),
            apps,
            report,
        );
        runner.check("Checking Scoop packages", &Scoop, apps, report);
        runner.check("Checking Chocolatey packages", &Chocolatey, apps, report);
        runner.check(
            "Checking Microsoft Store packages",
            &MsStore::new(profile),
            apps,
            report,
        );
        runner.check("Checking WSL2 packages", &Wsl, apps, report);
        runner.check("Checking Windows Update drivers", &Drivers, apps, report);
    }
    #[cfg(target_os = "macos")]
    {
        runner.check("Checking Homebrew packages", &Brew, apps, report);
        runner.check("Checking MacPorts packages", &MacPorts, apps, report);
        let cache_dir = cache::cache_dir();
        runner.check(
            "Checking the Mac App Store",
            &AppStore::new(cache_dir.clone()),
            apps,
            report,
        );
        runner.check(
            "Checking Sparkle updates",
            &Sparkle::new(cache_dir),
            apps,
            report,
        );
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        const ECOSYSTEM_STAGES: [(&str, &str); 7] = [
            ("npm", "Checking npm packages"),
            ("nvm", "Checking Node.js versions"),
            ("cargo", "Checking Cargo packages"),
            ("pip", "Checking Python packages"),
            ("pipx", "Checking pipx applications"),
            ("gem", "Checking Ruby gems"),
            ("go", "Checking Go tools"),
        ];
        for (ecosystem, label) in ECOSYSTEM_STAGES {
            runner.check(label, &EcosystemProvider::new(ecosystem), apps, report);
        }
    }
    if github {
        runner.check(
            "Checking GitHub releases",
            &github_provider(profile),
            apps,
            report,
        );
    }
}

/// Reports progress for each provider stage in sequence.
struct StageRunner<'a, F: FnMut(&str, u8)> {
    progress: &'a mut F,
    step: usize,
    provider_count: usize,
}

impl<F: FnMut(&str, u8)> StageRunner<'_, F> {
    /// Runs one provider stage with its label and approximate percentage.
    fn check<P: Provider + ?Sized>(
        &mut self,
        label: &str,
        provider: &P,
        apps: &[InstalledApp],
        report: &mut CheckReport,
    ) {
        let span = 74usize;
        let value = 18 + self.step * span / self.provider_count;
        let percent = u8::try_from(value.min(95)).unwrap_or(95);
        self.step += 1;
        (self.progress)(label, percent);
        collect(provider, apps, report);
    }
}

/// Splits skipped versions from offered updates and records coverage lists.
fn finish_skipped(profile: &Profile, apps: &[InstalledApp], report: &mut CheckReport) {
    let (skipped, active) = split_skipped(profile, std::mem::take(&mut report.updates));
    report.updates = active;
    report.skipped = skipped;
    report.unmanaged = unmanaged_apps_with_updates(profile, apps, &report.updates, &report.skipped);
    report.up_to_date = up_to_date_apps(
        profile,
        apps,
        &report.updates,
        &report.skipped,
        &report.unmanaged,
    );
}

/// Partitions offered updates into skipped and active lists, preserving order.
fn split_skipped(profile: &Profile, updates: Vec<AppUpdate>) -> (Vec<AppUpdate>, Vec<AppUpdate>) {
    updates
        .into_iter()
        .partition(|update| profile.skips_update(update))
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
        "msstore" => MsStore::default().update(update),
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
        "npm" | "nvm" | "cargo" | "pip" | "pipx" | "gem" | "go" => {
            crate::ecosystems::update_host(update)
        }
        other => Err(ProviderError::Unavailable(format!(
            "unknown provider {other}"
        ))),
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
    let token = crate::github_auth::resolve_token().map(|(token, _source)| token);
    Github::new(rules, cache::cache_dir(), token)
}

/// Command preview for uninstalling one language-ecosystem package.
pub fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    crate::ecosystems::uninstall_preview(update)
}

/// Checks only winget and Microsoft Store rules for one application against
/// an existing scan.
pub fn check_package_app(
    profile: &Profile,
    apps: &[InstalledApp],
    name: &str,
) -> crate::providers::ProviderCheck {
    #[cfg(windows)]
    {
        let mut found = Winget::new(profile).check_for_app(apps, name);
        let store = MsStore::new(profile).check_for_app(apps, name);
        found.updates.extend(store.updates);
        found.errors.extend(store.errors);
        found.leftovers.extend(store.leftovers);
        found
    }
    #[cfg(not(windows))]
    {
        let _ = (profile, apps, name);
        crate::providers::ProviderCheck::default()
    }
}

/// Checks only the GitHub rules for one application against an existing scan.
///
/// This is used after adding a source or restoring a skipped version so other
/// providers and applications do not have to be rescanned.
pub fn check_github_app(
    profile: &Profile,
    apps: &[InstalledApp],
    name: &str,
) -> crate::providers::ProviderCheck {
    let normalized = normalize::name(name);
    let rules = profile
        .apps
        .iter()
        .filter(|rule| {
            rule.provider == "github"
                && rule.distro.is_none()
                && normalize::name(&rule.name) == normalized
        })
        .cloned()
        .collect();
    let token = crate::github_auth::resolve_token().map(|(token, _source)| token);
    Github::new(rules, cache::cache_dir(), token).check(apps)
}

#[cfg(test)]
mod tests;
