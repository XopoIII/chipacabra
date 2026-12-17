//! Sparkle appcast provider.
//!
//! Reads `SUFeedURL`/`SUPublicEDKey` from the installed app's `Info.plist`,
//! fetches its appcast, picks the latest item compatible with this Mac and
//! installs the enclosure after verifying its `EdDSA` signature.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest as _, Sha256};

use crate::cache::{self, HttpCacheEntry};
use crate::model::{AppUpdate, InstallSource, InstalledApp};
use crate::providers::{Provider, ProviderCheck, ProviderError, macos_version};
use crate::version::AppVersion;

/// Timeout for metadata requests.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for downloading an update enclosure.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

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
        let body = self.fetch_feed(feed_url)?;
        parse_appcast(&body)
            .map_err(|error| ProviderError::Unavailable(format!("sparkle {feed_url}: {error}")))
    }

    /// Fetches an appcast, revalidating a cached copy with `ETag`.
    fn fetch_feed(&self, feed_url: &str) -> Result<String, ProviderError> {
        let digest = Sha256::digest(feed_url.as_bytes());
        let key: String = digest.iter().take(16).fold(String::new(), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        });
        let cache_path = self.cache_dir.join("sparkle").join(format!("{key}.xml"));
        let cached = cache::load(&cache_path);
        let mut request = self.agent.get(feed_url).header("User-Agent", "chipacabra");
        if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        match request.call() {
            Ok(response) => {
                if response.status() == ureq::http::StatusCode::NOT_MODIFIED {
                    return cached.map(|entry| entry.body).ok_or_else(|| {
                        ProviderError::Unavailable(format!(
                            "sparkle {feed_url}: 304 without a cached body"
                        ))
                    });
                }
                let mut response = response;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.body_mut().read_to_string().map_err(|error| {
                    ProviderError::Unavailable(format!("sparkle {feed_url}: {error}"))
                })?;
                let _ = cache::store(
                    &cache_path,
                    &HttpCacheEntry {
                        etag,
                        body: body.clone(),
                    },
                );
                Ok(body)
            }
            Err(error) => Err(ProviderError::Unavailable(format!(
                "sparkle {feed_url}: {error}"
            ))),
        }
    }

    /// Downloads an enclosure into memory.
    fn download(url: &str) -> Result<Vec<u8>, ProviderError> {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(DOWNLOAD_TIMEOUT))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut response = agent
            .get(url)
            .header("User-Agent", "chipacabra")
            .call()
            .map_err(|error| ProviderError::Unavailable(format!("sparkle download: {error}")))?;
        response
            .body_mut()
            .read_to_vec()
            .map_err(|error| ProviderError::Unavailable(format!("sparkle download: {error}")))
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
            });
        }
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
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
        let bytes = Self::download(&item.url)?;
        if let Some(expected) = item.length
            && expected != bytes.len() as u64
        {
            return Err(ProviderError::Unavailable(format!(
                "sparkle {}: download size {} does not match expected {expected}",
                update.app.name,
                bytes.len()
            )));
        }
        verify_signature(public_key, signature, &bytes)?;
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
