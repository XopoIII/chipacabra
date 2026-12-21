//! Sparkle appcast provider.
//!
//! Reads `SUFeedURL`/`SUPublicEDKey` from the installed app's `Info.plist`,
//! fetches its appcast, picks the latest item compatible with this Mac and
//! installs the enclosure after verifying its `EdDSA` signature.

use std::path::PathBuf;
use std::time::Duration;

use crate::model::{AppUpdate, InstallSource, InstalledApp};
use crate::providers::{Provider, ProviderCheck, ProviderError, macos_version};
use crate::version::AppVersion;
use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};

/// Timeout for metadata requests.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for downloading an update enclosure.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// Upper bound for an archive kept in memory while verifying its signature.
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// The Sparkle provider.
#[derive(Debug)]
pub struct Sparkle {
    agent: ureq::Agent,
    cache_dir: PathBuf,
}

/// One appcast item reduced to what the updater needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppcastItem {
    /// Machine-readable build version (`sparkle:version`).
    version: String,
    /// Display version (`sparkle:shortVersionString`), when present.
    short_version: Option<String>,
    /// Minimum macOS version required.
    minimum_os: Option<String>,
    /// Maximum macOS version supported.
    maximum_os: Option<String>,
    /// Update channel; default channel is `None`/`None`.
    channel: Option<String>,
    /// Target operating system, when specified.
    os: Option<String>,
    /// Hardware requirement, when specified (`arm64`).
    hardware: Option<String>,
    /// Whether the item is only an informational link.
    informational: bool,
    /// Download URL.
    url: String,
    /// Expected archive length in bytes.
    length: Option<u64>,
    /// `base64` `EdDSA` signature over the archive.
    signature: Option<String>,
    /// Release notes text from the item's `<description>`.
    notes: Option<String>,
    /// Release page link from the item's `<link>`.
    link: Option<String>,
}

impl AppcastItem {
    /// Version string shown to the user and compared with the installed app.
    fn display_version(&self) -> &str {
        self.short_version.as_deref().unwrap_or(&self.version)
    }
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
            progress(crate::progress::ProgressEvent::downloading(sample))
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
            .find(|item| item.display_version() == update.available)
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
            let available = AppVersion::parse(item.display_version());
            let installed = app.version.clone();
            let newer = installed
                .as_ref()
                .is_none_or(|current| *current < available);
            if !newer {
                continue;
            }
            found.updates.push(AppUpdate {
                app: app.clone(),
                package: feed.to_owned(),
                available: item.display_version().to_owned(),
                provider: "sparkle".to_owned(),
                source: Some("sparkle".to_owned()),
                current_released: None,
                available_released: None,
                release_notes: item.notes.clone(),
                release_url: item.link.clone(),
                scope: crate::model::Scope::Host,
            });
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

/// Picks the newest appcast item applicable to this Mac.
fn latest_applicable<'a>(
    items: &'a [AppcastItem],
    current_os: Option<&AppVersion>,
) -> Option<&'a AppcastItem> {
    let mut compatible: Vec<&'a AppcastItem> = items
        .iter()
        .filter(|item| {
            !item.informational
                && item
                    .channel
                    .as_deref()
                    .is_none_or(|channel| channel.trim().is_empty())
                && item
                    .os
                    .as_deref()
                    .is_none_or(|os| os.eq_ignore_ascii_case("macos"))
                && item.hardware.as_deref().is_none_or(hardware_matches)
                && compatible_os(item, current_os)
        })
        .collect();
    compatible.sort_by(|left, right| {
        AppVersion::parse(left.display_version()).cmp(&AppVersion::parse(right.display_version()))
    });
    compatible.pop()
}

/// Whether the item's OS bounds accept the running macOS version.
fn compatible_os(item: &AppcastItem, current_os: Option<&AppVersion>) -> bool {
    let Some(current) = current_os else {
        return true;
    };
    if let Some(minimum) = item.minimum_os.as_deref()
        && current < &AppVersion::parse(minimum)
    {
        return false;
    }
    if let Some(maximum) = item.maximum_os.as_deref()
        && current > &AppVersion::parse(maximum)
    {
        return false;
    }
    true
}

/// Whether a Sparkle hardware requirement matches this CPU.
fn hardware_matches(requirement: &str) -> bool {
    let arch = std::env::consts::ARCH;
    let wanted = requirement.trim().to_ascii_lowercase();
    match wanted.as_str() {
        "arm64" | "aarch64" => arch == "aarch64",
        "x86_64" | "x64" | "intel" => arch == "x86_64",
        _ => true,
    }
}

/// Parses an appcast XML document.
fn parse_appcast(xml: &str) -> Result<Vec<AppcastItem>, String> {
    let document =
        roxmltree::Document::parse(xml).map_err(|error| format!("invalid appcast XML: {error}"))?;
    let mut items = Vec::new();
    for node in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "item")
    {
        let Some(enclosure) = node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "enclosure")
        else {
            continue;
        };
        let Some(url) = enclosure.attribute("url").map(str::trim) else {
            continue;
        };
        if url.is_empty() {
            continue;
        }
        // Both layouts are common: version/shortVersionString as item children
        // or as attributes directly on the enclosure.
        let version = sparkle_child(node, "version")
            .and_then(node_text)
            .or_else(|| sparkle_attr(enclosure, "version"));
        let Some(version) = version else {
            continue;
        };
        let min_os = sparkle_child(node, "minimumSystemVersion").and_then(node_text);
        let max_os = sparkle_child(node, "maximumSystemVersion").and_then(node_text);
        let short_version = sparkle_child(node, "shortVersionString")
            .and_then(node_text)
            .or_else(|| sparkle_attr(enclosure, "shortVersionString"));
        let channel = sparkle_child(node, "channel").and_then(node_text);
        let os = sparkle_attr(enclosure, "os");
        let hardware = sparkle_attr(enclosure, "hardwareRequirements")
            .or_else(|| sparkle_child(node, "hardwareRequirements").and_then(node_text));
        let informational = node.children().any(|child| {
            child.is_element()
                && child.tag_name().name() == "informationalUpdate"
                && is_sparkle_ns(child)
        });
        let signature = sparkle_attr(enclosure, "edSignature");
        let length = sparkle_attr(enclosure, "length")
            .or_else(|| enclosure.attribute("length").map(str::to_owned))
            .and_then(|value| value.trim().parse::<u64>().ok());
        let notes = sparkle_child(node, "description")
            .or_else(|| {
                node.children()
                    .find(|child| child.is_element() && child.tag_name().name() == "description")
            })
            .and_then(|description| description.text().map(str::trim))
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        let link = node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "link")
            .and_then(|link| link.text().map(str::trim))
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .or_else(|| sparkle_child(node, "fullReleaseNotesLink").and_then(node_text));
        items.push(AppcastItem {
            version,
            short_version,
            minimum_os: min_os,
            maximum_os: max_os,
            channel,
            os,
            hardware,
            informational,
            url: url.to_owned(),
            length,
            signature,
            notes,
            link,
        });
    }
    Ok(items)
}

/// Whether a node belongs to a Sparkle XML namespace.
fn is_sparkle_ns(node: roxmltree::Node<'_, '_>) -> bool {
    node.tag_name()
        .namespace()
        .is_some_and(|namespace| namespace.contains("sparkle"))
}

/// Finds a direct child element in the Sparkle namespace.
fn sparkle_child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children().find(|child| {
        child.is_element()
            && child.tag_name().name() == name
            && (is_sparkle_ns(*child) || child.tag_name().namespace().is_none())
    })
}

/// Trimmed text of a node.
fn node_text(node: roxmltree::Node<'_, '_>) -> Option<String> {
    let text = node.text()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Reads an attribute in the Sparkle namespace (or unqualified).
fn sparkle_attr(node: roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    node.attributes()
        .find(|attribute| {
            let local = attribute
                .name()
                .rsplit(':')
                .next()
                .unwrap_or(attribute.name());
            local == name
                && attribute
                    .namespace()
                    .is_none_or(|namespace| namespace.contains("sparkle"))
        })
        .map(|attribute| attribute.value().trim().to_owned())
        .filter(|value| !value.is_empty())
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
