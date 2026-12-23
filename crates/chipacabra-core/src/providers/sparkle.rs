//! Sparkle appcast provider.
//!
//! Reads `SUFeedURL`/`SUPublicEDKey` from the installed app's `Info.plist`,
//! fetches its appcast, picks the latest item compatible with this Mac and
//! installs the enclosure after verifying its `EdDSA` signature.

use std::path::PathBuf;
use std::time::Duration;

use crate::model::{AppUpdate, InstallSource, InstalledApp};
use crate::providers::{Provider, ProviderCheck, ProviderError, macos_version};
use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};

/// Timeout for metadata requests.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for downloading an update enclosure.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// Upper bound for an archive kept in memory while verifying its signature.
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

mod appcast;

use appcast::{AppcastItem, compare_items, is_newer, latest_applicable, parse_appcast};

/// The Sparkle provider.
#[derive(Debug)]
pub struct Sparkle {
    agent: ureq::Agent,
    cache_dir: PathBuf,
}

impl Sparkle {
    /// Creates a provider caching appcasts under `cache_dir`.
    pub fn new(cache_dir: PathBuf) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            cache_dir,
        }
    }

    /// Downloads and parses the appcast for one app.
    fn load_items(&self, feed_url: &str) -> Result<Vec<AppcastItem>, ProviderError> {
        let body = super::sparkle_feed::fetch_feed(&self.agent, &self.cache_dir, feed_url)?;
        parse_appcast(&body)
            .map_err(|error| ProviderError::Unavailable(format!("sparkle {feed_url}: {error}")))
    }

    /// Downloads an enclosure into memory, bounded by its expected size,
    /// reporting transfer progress.
    fn download(
        url: &str,
        expected: Option<u64>,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<Vec<u8>, ProviderError> {
        if expected.is_some_and(|length| length > MAX_DOWNLOAD_BYTES) {
            return Err(ProviderError::Unavailable(format!(
                "sparkle download: archive is larger than the {} MiB limit",
                MAX_DOWNLOAD_BYTES / (1024 * 1024)
            )));
        }
        let limit = expected.map_or(MAX_DOWNLOAD_BYTES, |length| length.min(MAX_DOWNLOAD_BYTES));
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(DOWNLOAD_TIMEOUT))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut response = agent
            .get(url)
            .header("User-Agent", "chipacabra")
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("sparkle download: {error}")))?;
        crate::download::read_body_with_progress(response.body_mut(), limit, &mut |sample| {
            progress(crate::progress::ProgressEvent::downloading(sample));
        })
        .map_err(|error| ProviderError::Unavailable(format!("sparkle download: {error}")))
    }

    /// Installs one Sparkle update with stage reporting.
    fn install_update(
        &self,
        update: &AppUpdate,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        let feed =
            update.app.meta.sparkle_feed.as_deref().ok_or_else(|| {
                ProviderError::Unavailable("sparkle: missing feed URL".to_owned())
            })?;
        let public_key = update
            .app
            .meta
            .sparkle_public_key
            .as_deref()
            .ok_or_else(|| ProviderError::Unavailable("sparkle: missing public key".to_owned()))?;
        let items = self.load_items(feed)?;
        let item = items
            .iter()
            .filter(|item| item.display_version() == update.available)
            .max_by(|left, right| compare_items(left, right))
            .or_else(|| latest_applicable(&items, macos_version().as_ref()))
            .ok_or_else(|| {
                ProviderError::Unavailable(format!(
                    "sparkle {}: update {} not found in feed",
                    update.app.name, update.available
                ))
            })?;
        let signature = item.signature.as_deref().ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "sparkle {}: enclosure has no EdDSA signature",
                update.app.name
            ))
        })?;
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Downloading,
        ));
        let bytes = Self::download(&item.url, item.length, &mut *progress)?;
        if let Some(expected) = item.length
            && expected != bytes.len() as u64
        {
            return Err(ProviderError::Unavailable(format!(
                "sparkle {}: download size {} does not match expected {expected}",
                update.app.name,
                bytes.len()
            )));
        }
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Verifying,
        ));
        verify_signature(public_key, signature, &bytes)?;
        progress(crate::progress::ProgressEvent::stage(
            crate::progress::InstallStage::Installing,
        ));
        let destination = update.app.meta.bundle_path.as_deref().or(update
            .app
            .install
            .location
            .as_deref());
        let file_name = item
            .url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("update.zip");
        crate::providers::mac_install::install_archive(
            file_name,
            &bytes,
            destination,
            update.app.meta.bundle_id.as_deref(),
            Some((
                update,
                crate::trust::EvidenceSet {
                    sparkle_eddsa: true,
                    ..crate::trust::EvidenceSet::default()
                },
            )),
        )
    }
}

impl Provider for Sparkle {
    fn id(&self) -> &'static str {
        "sparkle"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut found = ProviderCheck::default();
        let current_os = macos_version();
        for app in apps {
            if app.meta.cask_token.is_some()
                || app.source == InstallSource::MacAppStore
                || app.source == InstallSource::HomebrewCask
            {
                continue;
            }
            let Some(feed) = app.meta.sparkle_feed.as_deref() else {
                continue;
            };
            // Without a public key the enclosure signature cannot be
            // verified, so such feeds are left to the app's own updater.
            let Some(public_key) = app.meta.sparkle_public_key.as_deref() else {
                continue;
            };
            if verify_key(public_key).is_err() {
                found.errors.push(ProviderError::Unavailable(format!(
                    "sparkle {}: invalid SUPublicEDKey",
                    app.name
                )));
                continue;
            }
            let items = match self.load_items(feed) {
                Ok(items) => items,
                Err(error) => {
                    found.errors.push(error);
                    continue;
                }
            };
            let Some(item) = latest_applicable(&items, current_os.as_ref()) else {
                continue;
            };
            if item.signature.is_none() {
                continue;
            }
            if !is_newer(
                app.version.as_ref(),
                app.meta.bundle_version.as_deref(),
                item,
            ) {
                continue;
            }
            let update = AppUpdate {
                app: app.clone(),
                package: feed.to_owned(),
                available: item.display_version().to_owned(),
                provider: "sparkle".to_owned(),
                source: Some("sparkle".to_owned()),
                current_released: None,
                available_released: item.pub_date.clone(),
                release_notes: item.notes.clone(),
                release_url: item.link.clone(),
                scope: crate::model::Scope::Host,
            };
            let hints = crate::policy::UpdateHints {
                critical: item.critical_update,
                critical_below: item.critical_below.clone(),
                minimum_auto_version: item.minimum_autoupdate_version.clone(),
                phased_rollout_interval_secs: item.phased_rollout_interval_secs,
                ..crate::policy::UpdateHints::default()
            };
            let key = crate::model::update_key(&update);
            found.updates.push(update);
            if !hints.is_empty() {
                found.hints.insert(key, hints);
            }
        }
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let mut ignore = |_event: crate::progress::ProgressEvent| {};
        self.install_update(update, &mut ignore)
    }

    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: crate::progress::ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        self.install_update(update, progress)
    }
}

/// Decodes and validates a base64 Ed25519 public key.
fn verify_key(encoded: &str) -> Result<VerifyingKey, ()> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| ())?;
    let array: [u8; 32] = bytes.try_into().map_err(|_| ())?;
    VerifyingKey::from_bytes(&array).map_err(|_| ())
}

/// Verifies a base64 Ed25519 signature over an archive.
fn verify_signature(
    public_key: &str,
    signature: &str,
    archive: &[u8],
) -> Result<(), ProviderError> {
    let key = verify_key(public_key).map_err(|()| ProviderError::Unverified {
        file: "sparkle update".to_owned(),
        reason: "invalid SUPublicEDKey".to_owned(),
    })?;
    let signature_bytes = base64::engine::general_purpose::STANDARD
        .decode(signature.trim())
        .map_err(|error| ProviderError::Unverified {
            file: "sparkle update".to_owned(),
            reason: format!("invalid EdDSA signature encoding: {error}"),
        })?;
    let signature =
        Signature::from_slice(&signature_bytes).map_err(|error| ProviderError::Unverified {
            file: "sparkle update".to_owned(),
            reason: format!("invalid EdDSA signature: {error}"),
        })?;
    key.verify_strict(archive, &signature)
        .map_err(|_| ProviderError::Unverified {
            file: "sparkle update".to_owned(),
            reason: "EdDSA signature does not match SUPublicEDKey".to_owned(),
        })
}

#[cfg(test)]
#[path = "sparkle_tests.rs"]
mod tests;
