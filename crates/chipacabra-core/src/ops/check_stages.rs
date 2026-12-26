//! Provider stage runner and result collection for check orchestration.

use crate::model::InstalledApp;
use crate::providers::{Provider, ProviderCheck};

use super::CheckReport;

/// Reports progress for each provider stage in sequence.
pub(super) struct StageRunner<'a, F: FnMut(&str, u8)> {
    pub(super) progress: &'a mut F,
    pub(super) step: usize,
    pub(super) provider_count: usize,
}

impl<F: FnMut(&str, u8)> StageRunner<'_, F> {
    /// Runs one provider stage with its label and approximate percentage.
    pub(super) fn check<P: Provider + ?Sized>(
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

/// GitHub provider wrapper that runs only host rules.
pub(super) struct GithubHost(pub(super) crate::providers::github::Github);

impl Provider for GithubHost {
    fn id(&self) -> &'static str {
        "github"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        self.0.check_host(apps)
    }
}

/// Adds one provider check result to the report.
pub(super) fn extend(report: &mut CheckReport, found: ProviderCheck) {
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
