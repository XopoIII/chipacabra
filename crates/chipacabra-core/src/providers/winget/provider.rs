//! Winget provider implementation and explicit profile rules.

use std::collections::BTreeSet;

use crate::config::{AppRule, Profile};
use crate::model::{AppUpdate, InstalledApp, Scope};
use crate::progress::{InstallStage, ProgressEvent, ProgressSink};
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::scan::normalize;
use crate::version::AppVersion;

use super::classify::{FailureKind, classify, failure_error, is_retryable};
use super::{
    CHECK_TIMEOUT, UPDATE_TIMEOUT, WingetRow, find_rule_app, match_inventory, parse_upgrade_table,
    release_dates, uninstall_args, winget_release_date, winget_show_version,
};

/// Number of attempts for a transient winget download failure.
const UPDATE_ATTEMPTS: u32 = 3;

/// The Windows Package Manager provider.
///
/// Profile rules with `provider = "winget"` apply their `pin` to discovered
/// rows and also map installed applications that winget's upgrade table does
/// not recognize by name to an explicit winget package id.
#[derive(Debug, Clone, Default)]
pub struct Winget {
    pinned: BTreeSet<String>,
    rules: Vec<AppRule>,
}

impl Winget {
    /// Creates the provider with the pinned package ids and explicit rules
    /// from the profile.
    pub fn new(profile: &Profile) -> Self {
        let pinned = profile
            .apps
            .iter()
            .filter(|rule| rule.provider == "winget" && rule.pin.is_some())
            .map(|rule| rule.id.to_lowercase())
            .collect();
        let rules = profile
            .apps
            .iter()
            .filter(|rule| rule.provider == "winget" && !rule.id.trim().is_empty())
            .cloned()
            .collect();
        Self { pinned, rules }
    }

    /// Whether a package may be offered; pinned packages are withheld.
    pub(super) fn allows(&self, id: &str) -> bool {
        !self.pinned.contains(&id.to_lowercase())
    }

    /// Whether a discovered row may be offered; pinned packages and Roblox
    /// bootstrapper packages (handled by the Roblox provider) are skipped.
    pub(super) fn offers(&self, id: &str) -> bool {
        self.allows(id) && !crate::providers::roblox::is_winget_package(id)
    }

    /// Checks only explicit profile rules for one application name.
    pub fn check_for_app(&self, apps: &[InstalledApp], name: &str) -> ProviderCheck {
        let key = normalize::coverage_key(name);
        let rules: Vec<AppRule> = self
            .rules
            .iter()
            .filter(|rule| normalize::coverage_key(&rule.name) == key)
            .cloned()
            .collect();
        let mut found = ProviderCheck::default();
        Self::append_rule_updates(apps, &rules, &mut found);
        found
    }

    /// Checks the `winget upgrade` table against the inventory.
    fn check_upgrades(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let output = match run_command(
            "winget",
            &["upgrade", "--include-unknown", "--disable-interactivity"],
            CHECK_TIMEOUT,
        ) {
            Ok(output) => output,
            Err(error) => return ProviderCheck::failed(error),
        };
        let text = crate::text::decode_console(&output.stdout);
        let rows: Vec<WingetRow> = parse_upgrade_table(&text)
            .into_iter()
            .filter(|row| self.offers(&row.id))
            .collect();
        let dates = release_dates(&rows);
        let updates = match_inventory(rows, apps)
            .into_iter()
            .zip(dates)
            .map(|(mut update, (current, available))| {
                update.current_released = current;
                update.available_released = available;
                update
            })
            .collect();
        ProviderCheck {
            updates,
            errors: Vec::new(),
            leftovers: Vec::new(),
            hints: std::collections::BTreeMap::new(),
        }
    }

    /// Adds updates for explicit profile rules that are not already covered by
    /// a discovered winget row.
    fn append_rule_updates(apps: &[InstalledApp], rules: &[AppRule], found: &mut ProviderCheck) {
        let existing: BTreeSet<String> = found
            .updates
            .iter()
            .map(|update| update.package.to_ascii_lowercase())
            .collect();
        for rule in rules {
            if rule.pin.is_some()
                || existing.contains(&rule.id.to_ascii_lowercase())
                || crate::providers::roblox::is_winget_package(&rule.id)
            {
                continue;
            }
            let Some(app) = find_rule_app(apps, &rule.name) else {
                continue;
            };
            let Some((version, released)) = winget_show_version(&rule.id, Some("winget")) else {
                continue;
            };
            let available = AppVersion::parse(&version);
            let newer = app
                .version
                .as_ref()
                .is_none_or(|installed| installed < &available);
            if !newer {
                continue;
            }
            let current_released = app
                .version
                .as_ref()
                .and_then(|installed| winget_release_date(&rule.id, installed.as_str()));
            found.updates.push(AppUpdate {
                app: app.clone(),
                package: rule.id.clone(),
                available: version,
                provider: "winget".to_owned(),
                source: Some("winget".to_owned()),
                current_released,
                available_released: released,
                release_notes: None,
                release_url: None,
                scope: Scope::Host,
            });
        }
    }
}

impl Provider for Winget {
    fn id(&self) -> &'static str {
        "winget"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut found = self.check_upgrades(apps);
        Self::append_rule_updates(apps, &self.rules, &mut found);
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let mut ignore = |_event: ProgressEvent| {};
        self.update_with_progress(update, &mut ignore)
    }

    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        let mut attempt = 1;
        loop {
            if attempt > 1 {
                progress(
                    ProgressEvent::stage(InstallStage::Downloading).with_detail(format!(
                        "Network timeout; retrying ({attempt}/{UPDATE_ATTEMPTS})"
                    )),
                );
                let delay = u64::from(attempt - 1) * 2;
                std::thread::sleep(std::time::Duration::from_secs(delay));
            }
            let output = super::progress::run_attempt(update, progress)?;
            if output.status.success() {
                return Ok(());
            }
            let kind = classify(&output);
            if is_retryable(kind) && attempt < UPDATE_ATTEMPTS {
                attempt += 1;
                continue;
            }
            match kind {
                FailureKind::DifferentTechnology => {
                    return switch_installer(update, progress);
                }
                FailureKind::NotInstalled => {
                    return install_directly(update, progress);
                }
                FailureKind::NoUpgrade => {
                    return repair_no_upgrade(update, progress);
                }
                FailureKind::Other => {
                    if let Some(result) = retry_after_closing_blockers(update, progress) {
                        return result;
                    }
                    return Err(failure_error(&output, kind));
                }
                _ => return Err(failure_error(&output, kind)),
            }
        }
    }
}

/// Removes the old package and installs the new one when winget refuses to
/// upgrade across installer technologies (for example MSI to MSIX).
fn switch_installer(update: &AppUpdate, progress: ProgressSink<'_>) -> Result<(), ProviderError> {
    progress(
        ProgressEvent::stage(InstallStage::Installing)
            .with_detail("Removing the old version first"),
    );
    let args = uninstall_args(update);
    let removed = run_command("winget", &args, UPDATE_TIMEOUT)?;
    if !removed.status.success() {
        return Err(failure_error(&removed, classify(&removed)));
    }
    progress(
        ProgressEvent::stage(InstallStage::Preparing).with_detail("Installing the new version"),
    );
    let installed = super::progress::run_install(update, true, progress)?;
    if installed.status.success() {
        Ok(())
    } else {
        Err(failure_error(&installed, classify(&installed)))
    }
}

/// Installs the package directly when winget cannot match an installed entry
/// for upgrade, such as a portable package registered under an ARP id.
fn install_directly(update: &AppUpdate, progress: ProgressSink<'_>) -> Result<(), ProviderError> {
    progress(
        ProgressEvent::stage(InstallStage::Preparing)
            .with_detail("Installing the package directly"),
    );
    let installed = super::progress::run_install(update, true, progress)?;
    if installed.status.success() {
        Ok(())
    } else {
        Err(failure_error(&installed, classify(&installed)))
    }
}

/// Handles winget reporting no available upgrade despite listing one.
///
/// Some packages (notably Visual C++ redistributables) have several installed
/// versions and refuse an in-place upgrade. A forced install is tried first;
/// when winget still refuses, every installed version is removed and the
/// offered version is installed fresh.
fn repair_no_upgrade(update: &AppUpdate, progress: ProgressSink<'_>) -> Result<(), ProviderError> {
    match install_directly(update, progress) {
        Ok(()) => return Ok(()),
        Err(error) if !is_no_upgrade_error(&error) => return Err(error),
        Err(_) => {}
    }
    if !has_multiple_installed_versions(update) {
        return Err(ProviderError::Unavailable(format!(
            "winget reports no available upgrade for {}; run a new check",
            update.package
        )));
    }
    progress(
        ProgressEvent::stage(InstallStage::Installing)
            .with_detail("Removing old installed versions first"),
    );
    let removed = run_command("winget", &super::uninstall_all_args(update), UPDATE_TIMEOUT)?;
    if !removed.status.success() {
        return Err(failure_error(&removed, classify(&removed)));
    }
    progress(
        ProgressEvent::stage(InstallStage::Preparing).with_detail("Installing the new version"),
    );
    let installed = super::progress::run_install(update, true, progress)?;
    if installed.status.success() {
        Ok(())
    } else {
        Err(failure_error(&installed, classify(&installed)))
    }
}

/// Whether an error says winget found no applicable upgrade.
fn is_no_upgrade_error(error: &ProviderError) -> bool {
    matches!(
        error,
        ProviderError::CommandFailed { stderr, .. }
            if stderr.contains("no newer version is offered")
                || stderr.contains("No available upgrade found")
                || stderr.contains("no available upgrade found")
    )
}

/// Whether winget lists more than one installed version for this package id.
fn has_multiple_installed_versions(update: &AppUpdate) -> bool {
    let Ok(output) = run_command(
        "winget",
        &[
            "list",
            "--id",
            update.package.as_str(),
            "--exact",
            "--disable-interactivity",
        ],
        CHECK_TIMEOUT,
    ) else {
        return false;
    };
    let needle = update.package.to_ascii_lowercase();
    crate::text::decode_console(&output.stdout)
        .lines()
        .filter(|line| line.to_ascii_lowercase().contains(&needle))
        .count()
        > 1
}

/// Closes running application processes blocking an installer and retries once.
fn retry_after_closing_blockers(
    update: &AppUpdate,
    progress: ProgressSink<'_>,
) -> Option<Result<(), ProviderError>> {
    let blockers = crate::blockers::detect(update);
    if blockers.is_empty() {
        return None;
    }
    let names = crate::blockers::describe(&blockers);
    if crate::blockers::close(&blockers).is_err() {
        return None;
    }
    progress(
        ProgressEvent::stage(InstallStage::Installing)
            .with_detail(format!("Closed {names}; retrying")),
    );
    let retry = match super::progress::run_attempt(update, progress) {
        Ok(output) => output,
        Err(error) => return Some(Err(error)),
    };
    if retry.status.success() {
        Some(Ok(()))
    } else {
        Some(Err(failure_error(&retry, classify(&retry))))
    }
}
