//! Provider check orchestration, split into host and WSL2 passes.

use std::collections::BTreeSet;

#[cfg(target_os = "macos")]
use crate::cache;
use crate::config::Profile;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::Provider;
#[cfg(target_os = "macos")]
use crate::providers::appstore::AppStore;
#[cfg(target_os = "macos")]
use crate::providers::brew::Brew;
#[cfg(windows)]
use crate::providers::chocolatey::Chocolatey;
#[cfg(windows)]
use crate::providers::drivers::Drivers;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use crate::providers::ecosystem::EcosystemProvider;
#[cfg(target_os = "linux")]
use crate::providers::flatpak::Flatpak;
use crate::providers::github::Github;
#[cfg(target_os = "linux")]
use crate::providers::linux_system::LinuxSystem;
#[cfg(target_os = "macos")]
use crate::providers::macports::MacPorts;
#[cfg(windows)]
use crate::providers::msstore::MsStore;
#[cfg(windows)]
use crate::providers::roblox::Roblox;
#[cfg(windows)]
use crate::providers::scoop::Scoop;
#[cfg(target_os = "linux")]
use crate::providers::snap::Snap;
#[cfg(target_os = "macos")]
use crate::providers::sparkle::Sparkle;
#[cfg(windows)]
use crate::providers::winget::Winget;
use crate::scan;
use crate::scan::normalize;
#[cfg(windows)]
use crate::wsl::Wsl;

use super::CheckReport;
use super::github_provider;
use super::remove::provider_priority;
use super::unmanaged_apps_with_updates;
use super::up_to_date::up_to_date_apps;

/// Splits scanned apps into live entries and orphan names that must not get updates.
pub(super) fn split_inventory(apps: Vec<InstalledApp>) -> (Vec<InstalledApp>, BTreeSet<String>) {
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
    progress("Listing installed system packages", 94);
    populate_system_packages(&mut report);
    progress("Combining results", 96);
    finalize_report(profile, &apps, &orphan_names, &mut report);
    enrich_osv(profile, &mut report);
    progress("Finishing up", 100);
    report
}

/// Fills the Linux system package inventory when running on a Linux host.
fn populate_system_packages(report: &mut CheckReport) {
    #[cfg(target_os = "linux")]
    {
        report.system_packages = crate::providers::linux_system::installed_packages();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = report;
    }
}

/// Checks every host provider, excluding WSL2 distributions and their rules.
///
/// Used by the GUI so installed host applications are shown before the slower
/// WSL2 background check finishes.
pub fn check_host_with_progress<F>(profile: &Profile, mut progress: F) -> CheckReport
where
    F: FnMut(&str, u8),
{
    let github = profile
        .apps
        .iter()
        .any(|rule| rule.provider == "github" && rule.distro.is_none());
    progress("Scanning installed applications", 4);
    let scanned = scan::installed_apps();
    progress("Looking for leftover files", 12);
    let leftovers = crate::leftovers::scan(&scanned);
    let (apps, orphan_names) = split_inventory(scanned);
    let mut report = CheckReport {
        leftovers,
        ..CheckReport::default()
    };
    run_host_provider_checks(profile, &apps, github, &mut report, &mut progress);
    populate_system_packages(&mut report);
    progress("Combining results", 96);
    finalize_report(profile, &apps, &orphan_names, &mut report);
    enrich_osv(profile, &mut report);
    progress("Finishing up", 100);
    report
}

/// Checks only WSL2 packages and WSL-scoped GitHub rules.
pub fn check_wsl(profile: &Profile) -> CheckReport {
    check_wsl_with_progress(profile, |_, _| {})
}

/// Checks only WSL2 packages and WSL-scoped GitHub rules, reporting progress.
pub fn check_wsl_with_progress<F>(profile: &Profile, mut progress: F) -> CheckReport
where
    F: FnMut(&str, u8),
{
    let mut report = CheckReport::default();
    #[cfg(windows)]
    {
        extend(
            &mut report,
            crate::wsl::check_with_progress(|label, percent| progress(label, percent)),
        );
        progress("Listing installed WSL2 packages", 92);
        report.wsl_packages = crate::wsl::installed_packages();
        if profile
            .apps
            .iter()
            .any(|rule| rule.provider == "github" && rule.distro.is_some())
        {
            progress("Checking WSL2 GitHub releases", 94);
            extend(&mut report, github_provider(profile).check_wsl());
        }
    }
    progress("Combining WSL2 results", 96);
    combine_report(profile, &BTreeSet::new(), &mut report);
    enrich_osv(profile, &mut report);
    progress("Finishing WSL2 check", 100);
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
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let ecosystem_count = crate::ecosystems::HOST_ECOSYSTEMS.len();
    #[cfg(windows)]
    let provider_count = 7 + ecosystem_count + usize::from(github);
    #[cfg(target_os = "macos")]
    let provider_count = 4 + ecosystem_count + usize::from(github);
    #[cfg(target_os = "linux")]
    let provider_count = 3 + ecosystem_count + usize::from(github);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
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
        runner.check("Checking Roblox updates", &Roblox::new(), apps, report);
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
    #[cfg(target_os = "linux")]
    {
        runner.check("Checking Linux system packages", &LinuxSystem, apps, report);
        runner.check("Checking Flatpak applications", &Flatpak, apps, report);
        runner.check("Checking Snap packages", &Snap, apps, report);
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
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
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

/// Runs every host provider stage, excluding WSL2.
fn run_host_provider_checks<F>(
    profile: &Profile,
    apps: &[InstalledApp],
    github: bool,
    report: &mut CheckReport,
    progress: &mut F,
) where
    F: FnMut(&str, u8),
{
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let ecosystem_count = crate::ecosystems::HOST_ECOSYSTEMS.len();
    #[cfg(windows)]
    let provider_count = 6 + ecosystem_count + usize::from(github);
    #[cfg(target_os = "macos")]
    let provider_count = 4 + ecosystem_count + usize::from(github);
    #[cfg(target_os = "linux")]
    let provider_count = 3 + ecosystem_count + usize::from(github);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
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
        runner.check("Checking Roblox updates", &Roblox::new(), apps, report);
        runner.check("Checking Scoop packages", &Scoop, apps, report);
        runner.check("Checking Chocolatey packages", &Chocolatey, apps, report);
        runner.check(
            "Checking Microsoft Store packages",
            &MsStore::new(profile),
            apps,
            report,
        );
        runner.check("Checking Windows Update drivers", &Drivers, apps, report);
    }
    #[cfg(target_os = "linux")]
    {
        runner.check("Checking Linux system packages", &LinuxSystem, apps, report);
        runner.check("Checking Flatpak applications", &Flatpak, apps, report);
        runner.check("Checking Snap packages", &Snap, apps, report);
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
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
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
            &GithubHost(github_provider(profile)),
            apps,
            report,
        );
    }
}

/// GitHub provider wrapper that runs only host rules.
struct GithubHost(Github);

impl Provider for GithubHost {
    fn id(&self) -> &'static str {
        "github"
    }

    fn check(&self, apps: &[InstalledApp]) -> crate::providers::ProviderCheck {
        self.0.check_host(apps)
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

/// Optionally enriches a report with OSV advisory comparisons.
fn enrich_osv(profile: &Profile, report: &mut CheckReport) {
    if profile.policy.security_advisories != Some(true) {
        return;
    }
    let warnings = crate::osv::enrich(&report.updates, &mut report.hints, None);
    report.warnings.extend(warnings);
}

/// Sorts results, splits skipped versions and records host coverage lists.
fn finalize_report(
    profile: &Profile,
    apps: &[InstalledApp],
    orphan_names: &BTreeSet<String>,
    report: &mut CheckReport,
) {
    combine_report(profile, orphan_names, report);
    report.unmanaged = unmanaged_apps_with_updates(profile, apps, &report.updates, &report.skipped);
    report.up_to_date = up_to_date_apps(
        profile,
        apps,
        &report.updates,
        &report.skipped,
        &report.unmanaged,
    );
}

/// Sorts leftovers and updates, then splits skipped versions from offered ones.
fn combine_report(profile: &Profile, orphan_names: &BTreeSet<String>, report: &mut CheckReport) {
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
    let (skipped, active) = split_skipped(profile, std::mem::take(&mut report.updates));
    report.updates = active;
    report.skipped = skipped;
}

/// Partitions offered updates into skipped and active lists, preserving order.
pub(super) fn split_skipped(
    profile: &Profile,
    updates: Vec<AppUpdate>,
) -> (Vec<AppUpdate>, Vec<AppUpdate>) {
    updates
        .into_iter()
        .partition(|update| profile.skips_update(update))
}

/// Adds one provider check result to the report.
fn extend(report: &mut CheckReport, found: crate::providers::ProviderCheck) {
    report.updates.extend(found.updates);
    report.errors.extend(found.errors);
    report.leftovers.extend(found.leftovers);
    report.hints.extend(found.hints);
}

/// Runs one provider check, recording both its updates and its partial errors.
pub(super) fn collect<P: Provider + ?Sized>(
    provider: &P,
    apps: &[InstalledApp],
    report: &mut CheckReport,
) {
    extend(report, provider.check(apps));
}
