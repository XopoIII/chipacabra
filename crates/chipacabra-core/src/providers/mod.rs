//! Sources of updates.

#[cfg(target_os = "macos")]
pub mod appstore;
pub mod brew;
pub mod chocolatey;
#[cfg(windows)]
pub mod drivers;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub(crate) mod ecosystem;
pub mod firmware;
#[cfg(target_os = "linux")]
pub mod flatpak;
pub mod flatpak_runtime;
pub mod github;
#[cfg(windows)]
pub(crate) mod install;
#[cfg(target_os = "linux")]
pub mod linux_system;
#[cfg(target_os = "macos")]
pub mod mac_install;
pub mod macos_update;
pub mod macports;
pub mod msstore;
pub(crate) mod parallel;
pub(crate) mod process;
pub mod roblox;
pub mod scoop;
#[cfg(target_os = "linux")]
pub mod snap;
#[cfg(target_os = "macos")]
pub mod sparkle;
#[cfg(target_os = "macos")]
mod sparkle_feed;
#[cfg(windows)]
pub mod windows_update;
pub mod winget;

use std::collections::BTreeMap;

use crate::leftovers::Leftover;
#[cfg(any(windows, target_os = "macos"))]
use crate::model::{AppMeta, EntryId, InstallInfo, InstallSource, ReportedVersions, Scope};
use crate::model::{AppUpdate, InstalledApp};
use crate::policy::UpdateHints;
#[cfg(any(windows, target_os = "macos"))]
use crate::scan::normalize;
#[cfg(any(windows, target_os = "macos"))]
use crate::version::AppVersion;

/// Finds the scanned application matching `name`, or synthesizes one for a
/// package-manager-only entry.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn app_for_update(
    provider: &str,
    name: &str,
    installed: Option<&str>,
    apps: &[InstalledApp],
) -> InstalledApp {
    let wanted = normalize::name(name);
    if let Some(app) = apps.iter().find(|app| normalize::name(&app.name) == wanted) {
        return app.clone();
    }
    InstalledApp {
        entry_id: EntryId::new(format!("{provider}:{}", name.to_lowercase())),
        name: name.to_owned(),
        publisher: None,
        version: installed.map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: installed.map(str::to_owned),
            executable: None,
        },
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    }
}

/// Builds one provider update for a package-manager entry.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn update_for_package(
    provider: &str,
    name: &str,
    installed: Option<&str>,
    package: &str,
    available: &str,
    apps: &[InstalledApp],
) -> AppUpdate {
    AppUpdate {
        app: app_for_update(provider, name, installed, apps),
        package: package.to_owned(),
        available: available.to_owned(),
        provider: provider.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// A source that can check for and install updates.
pub trait Provider {
    /// Stable identifier used in profiles, for example `winget`.
    fn id(&self) -> &'static str;

    /// Finds updates for the given applications.
    ///
    /// Partial failures are reported in [`ProviderCheck::errors`]; only a
    /// complete inability to check produces no updates and one error.
    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck;

    /// Installs one update.
    ///
    /// # Errors
    /// Returns [`ProviderError`] when the provider cannot install updates or
    /// the installation command fails.
    fn update(&self, _update: &AppUpdate) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// Installs one update while reporting download/install progress.
    ///
    /// Providers that do not stream a download simply announce that the
    /// installation phase started.
    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Installing,
        ));
        self.update(update)
    }
}

/// Result of one provider check: what it found and what failed on the way.
///
/// A provider that can continue after a partial failure reports the failed
/// items in `errors` instead of discarding the updates it did find.
#[derive(Debug, Default)]
pub struct ProviderCheck {
    /// Updates found by the provider.
    pub updates: Vec<AppUpdate>,
    /// Failures that did not stop the rest of the check.
    pub errors: Vec<ProviderError>,
    /// Cleanup leftovers discovered while checking (for example inside WSL).
    pub leftovers: Vec<Leftover>,
    /// Policy hints keyed by [`crate::model::update_key`].
    pub hints: BTreeMap<String, UpdateHints>,
}

impl ProviderCheck {
    /// A failed check with no updates.
    pub fn failed(error: ProviderError) -> Self {
        Self {
            updates: Vec::new(),
            errors: vec![error],
            leftovers: Vec::new(),
            hints: BTreeMap::new(),
        }
    }
}

/// Error returned by an update provider.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The provider backend is not available on this machine.
    #[error("provider backend is not available: {0}")]
    Unavailable(String),
    /// The provider command did not finish in time and was killed.
    #[error("provider command timed out")]
    Timeout,
    /// The user stopped the operation and the provider command was killed.
    #[error("cancelled")]
    Cancelled,
    /// The provider command failed.
    #[error("provider command failed: {program} {status}: {stderr}")]
    CommandFailed {
        /// Program that was run.
        program: String,
        /// Exit status as reported by the OS.
        status: String,
        /// Captured standard error, trimmed.
        stderr: String,
    },
    /// A downloaded file does not match its expected hash.
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch {
        /// Hash the file should have had.
        expected: String,
        /// Hash the file actually has.
        actual: String,
    },
    /// An installer could not be verified before execution.
    #[error("refusing to run unverified installer {file}: {reason}")]
    Unverified {
        /// Installer that failed verification.
        file: String,
        /// Why it was not trusted.
        reason: String,
    },
    /// The provider does not know how to install updates.
    #[error("the provider cannot install updates")]
    Unsupported,
    /// The remote service rejected the configured credentials.
    #[error("authentication failed: {0}")]
    Unauthorized(String),
    /// The remote service rate limit was exhausted.
    #[error("rate limit exceeded: {0}")]
    RateLimited(String),
    /// A requested remote resource does not exist.
    #[error("{0} was not found")]
    NotFound(String),
    /// The repository has no published release to update from.
    #[error("{0}")]
    NoRelease(String),
    /// The new artifact is signed by a different publisher than before.
    #[error(
        "publisher changed for {package}: {old} -> {new}; pass --allow-publisher-change to confirm"
    )]
    PublisherChanged {
        /// Package or repository identifier.
        package: String,
        /// Previously trusted publisher description.
        old: String,
        /// Publisher of the new artifact.
        new: String,
    },
    /// The new artifact carries weaker cryptographic evidence than before.
    #[error(
        "update evidence for {package} is weaker than the previously verified release: missing {missing}; pass --allow-weaker-evidence to confirm"
    )]
    WeakerEvidence {
        /// Package or repository identifier.
        package: String,
        /// Evidence dimensions that disappeared.
        missing: String,
    },
}

/// Version of the running macOS, used to filter updates by minimum OS.
#[cfg(target_os = "macos")]
pub(crate) fn macos_version() -> Option<AppVersion> {
    let output = process::run_command(
        "/usr/bin/sw_vers",
        &["-productVersion"],
        std::time::Duration::from_secs(5),
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    (!text.is_empty()).then(|| AppVersion::parse(&text))
}
