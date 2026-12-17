//! Update operations shared by the CLI and the TUI.

use crate::cache;
use crate::config::Profile;
use crate::model::{AppUpdate, InstalledApp};
use crate::providers::Provider;
use crate::providers::ProviderError;
#[cfg(target_os = "macos")]
use crate::providers::appstore::AppStore;
#[cfg(target_os = "macos")]
use crate::providers::brew::Brew;
use crate::providers::github::Github;
#[cfg(target_os = "macos")]
use crate::providers::sparkle::Sparkle;
#[cfg(windows)]
use crate::providers::winget::Winget;
use crate::scan;
use crate::scan::normalize;

/// Outcome of checking every configured provider.
#[derive(Debug, Default)]
pub struct CheckReport {
    /// Updates offered, sorted deterministically by name and package.
    pub updates: Vec<AppUpdate>,
    /// Providers that failed while checking.
    pub errors: Vec<ProviderError>,
}

/// Checks every configured provider against the scanned inventory.
pub fn check(profile: &Profile) -> CheckReport {
    let apps = scan::installed_apps();
    let mut report = CheckReport::default();
    #[cfg(windows)]
    collect(&Winget::new(profile), &apps, &mut report);
    #[cfg(target_os = "macos")]
    {
        let cache_dir = cache::cache_dir();
        collect(&Brew, &apps, &mut report);
        collect(&AppStore::new(cache_dir.clone()), &apps, &mut report);
        collect(&Sparkle::new(cache_dir), &apps, &mut report);
    }
    if profile.apps.iter().any(|rule| rule.provider == "github") {
        collect(&github_provider(profile), &apps, &mut report);
    }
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
    report
}

/// Runs one provider check, recording both its updates and its partial errors.
fn collect<P: Provider + ?Sized>(provider: &P, apps: &[InstalledApp], report: &mut CheckReport) {
    let found = provider.check(apps);
    report.updates.extend(found.updates);
    report.errors.extend(found.errors);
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
        #[cfg(target_os = "macos")]
        "brew" => Brew.update(update),
        #[cfg(target_os = "macos")]
        "appstore" => AppStore::new(cache::cache_dir()).update(update),
        #[cfg(target_os = "macos")]
        "sparkle" => Sparkle::new(cache::cache_dir()).update(update),
        "github" => github_provider(profile).update(update),
        other => Err(ProviderError::Unavailable(format!(
            "unknown provider {other}"
        ))),
    }
}

/// Lower number wins when several providers offer an update for one app.
fn provider_priority(provider: &str) -> u8 {
    match provider {
        "brew" | "winget" => 0,
        "appstore" => 1,
        "sparkle" => 2,
        "github" => 3,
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
                }],
                errors: vec![ProviderError::Unavailable("one rule failed".to_owned())],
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
}
