//! Signed update manifest format and update selection.
//!
//! The manifest is JSON signed with Minisign (`minisign-verify`). The
//! repository's own signing key is embedded in the binary; the private key
//! lives only in GitHub Actions secrets.

use std::collections::BTreeMap;

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};

use crate::version::AppVersion;

/// Schema version understood by this binary.
pub const MANIFEST_SCHEMA: u32 = 1;

/// Maximum accepted size of one CLI release archive (256 MiB).
pub const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;

/// Maximum accepted manifest size.
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Maximum accepted signature size.
pub const MAX_SIGNATURE_BYTES: u64 = 16 * 1024;

/// Embedded Minisign public key (second line of the public key file).
pub const PUBLIC_KEY: &str = "RWS4Qzg9B+FI+o7AQdSJO/9qSkOFzlSXud4rx9EvxF68XS0SLrC/hd+8";

/// Default base URL for release metadata.
pub const RELEASE_BASE_URL: &str = "https://github.com/Xopoiii/chipacabra/releases/latest/download";

/// File name of the CLI update manifest in a release.
pub const MANIFEST_NAME: &str = "chipacabra-release.json";

/// URL prefix allowed for downloaded update assets.
pub(crate) const ALLOWED_ASSET_PREFIX: &str =
    "https://github.com/Xopoiii/chipacabra/releases/download/";

/// One platform asset inside a release manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestAsset {
    /// File name of the archive.
    pub name: String,
    /// HTTPS download URL.
    pub url: String,
    /// Expected lowercase hex SHA-256 of the archive.
    pub sha256: String,
    /// Expected archive size in bytes, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// Signed release manifest for the CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    /// Manifest schema version.
    pub schema: u32,
    /// Release version (for example `0.18.0`).
    pub version: String,
    /// Publication date, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    /// Assets keyed by Rust target triple.
    pub assets: BTreeMap<String, ManifestAsset>,
    /// Desktop application assets keyed by updater platform (for example
    /// `linux-x86_64`). Older manifests omit this field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gui_assets: BTreeMap<String, ManifestAsset>,
}

/// An update selected for the current platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    /// Parsed manifest that offered the update.
    pub manifest: ReleaseManifest,
    /// Asset for the current target triple.
    pub asset: ManifestAsset,
    /// Target triple key of the asset.
    pub target: String,
}

impl AvailableUpdate {
    /// Release version.
    pub fn version(&self) -> &str {
        &self.manifest.version
    }
}

/// Errors while parsing, verifying or selecting an update manifest.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// The manifest or signature exceeded its size limit.
    #[error("{0} is too large")]
    TooLarge(&'static str),
    /// The signature or public key could not be decoded.
    #[error("invalid update signature: {0}")]
    UnknownSignature(String),
    /// The signature did not verify for this manifest.
    #[error("update manifest signature verification failed: {0}")]
    InvalidSignature(String),
    /// The manifest JSON was malformed.
    #[error("invalid update manifest: {0}")]
    Parse(String),
    /// The schema is unsupported.
    #[error("unsupported update manifest schema {0}")]
    UnsupportedSchema(u32),
    /// The asset URL is outside the allowed release location.
    #[error("refusing update asset URL {0}")]
    UnsafeUrl(String),
    /// The manifest has no asset for this target.
    #[error("the release has no update asset for {0}")]
    MissingAsset(String),
    /// The asset checksum is malformed.
    #[error("invalid SHA-256 for update asset {0}")]
    InvalidChecksum(String),
    /// The release version is not newer than the running one.
    #[error("no newer release is available")]
    NoNewerVersion,
}

/// Verifies a Minisign signature over the manifest and parses it.
///
/// The signature file may be raw Minisign text or base64-encoded Minisign text
/// (as produced by `tauri signer sign`).
///
/// # Errors
/// Returns [`ManifestError`] when the signature fails, the manifest is too
/// large/malformed or its schema is unsupported.
pub fn verify_manifest(
    manifest_bytes: &[u8],
    signature: &str,
    public_key: &str,
) -> Result<ReleaseManifest, ManifestError> {
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(ManifestError::TooLarge("update manifest"));
    }
    if signature.len() as u64 > MAX_SIGNATURE_BYTES {
        return Err(ManifestError::TooLarge("update signature"));
    }
    let key = PublicKey::from_base64(public_key.trim())
        .map_err(|error| ManifestError::UnknownSignature(error.to_string()))?;
    let decoded = decode_signature(signature)?;
    let parsed = Signature::decode(&decoded)
        .map_err(|error| ManifestError::UnknownSignature(error.to_string()))?;
    key.verify(manifest_bytes, &parsed, true)
        .map_err(|error| ManifestError::InvalidSignature(error.to_string()))?;
    let manifest: ReleaseManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|error| ManifestError::Parse(error.to_string()))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

/// Decodes a base64-wrapped Minisign signature, falling back to raw text.
fn decode_signature(signature: &str) -> Result<String, ManifestError> {
    let trimmed = signature.trim();
    if trimmed.starts_with("untrusted comment:") {
        return Ok(trimmed.to_owned());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .map_err(|error| ManifestError::UnknownSignature(error.to_string()))?;
    String::from_utf8(bytes).map_err(|error| ManifestError::UnknownSignature(error.to_string()))
}

/// Validates schema, checksum format and asset URL policy.
fn validate_manifest(manifest: &ReleaseManifest) -> Result<(), ManifestError> {
    if manifest.schema != MANIFEST_SCHEMA {
        return Err(ManifestError::UnsupportedSchema(manifest.schema));
    }
    if AppVersion::parse(&manifest.version).as_str().is_empty() {
        return Err(ManifestError::Parse("empty version".to_owned()));
    }
    for (target, asset) in manifest.assets.iter().chain(&manifest.gui_assets) {
        validate_asset(target, asset)?;
    }
    Ok(())
}

/// Validates URL policy, checksum format and size of one manifest asset.
fn validate_asset(target: &str, asset: &ManifestAsset) -> Result<(), ManifestError> {
    if !asset.url.starts_with(ALLOWED_ASSET_PREFIX) {
        return Err(ManifestError::UnsafeUrl(asset.url.clone()));
    }
    if asset.sha256.len() != 64
        || !asset
            .sha256
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err(ManifestError::InvalidChecksum(target.to_owned()));
    }
    if asset.size.is_some_and(|size| size > MAX_ASSET_BYTES) {
        return Err(ManifestError::TooLarge("update asset"));
    }
    Ok(())
}

/// Selects the update for `target` when it is newer than `current_version`.
///
/// # Errors
/// Returns [`ManifestError::MissingAsset`] when the target has no asset,
/// [`ManifestError::UnsafeUrl`] / [`ManifestError::InvalidChecksum`] on bad
/// asset metadata, or [`ManifestError::NoNewerVersion`] when up to date.
pub fn select_update(
    manifest: ReleaseManifest,
    target: &str,
    current_version: &str,
) -> Result<AvailableUpdate, ManifestError> {
    validate_manifest(&manifest)?;
    let current = AppVersion::parse(current_version);
    let available = AppVersion::parse(&manifest.version);
    if available <= current {
        return Err(ManifestError::NoNewerVersion);
    }
    let asset = manifest
        .assets
        .get(target)
        .cloned()
        .ok_or_else(|| ManifestError::MissingAsset(target.to_owned()))?;
    Ok(AvailableUpdate {
        manifest,
        asset,
        target: target.to_owned(),
    })
}

/// Selects the desktop application update for `platform` when it is newer
/// than `current_version`.
///
/// # Errors
/// Returns [`ManifestError::MissingAsset`] when the platform has no GUI asset,
/// or [`ManifestError::NoNewerVersion`] when the running version is current.
pub fn select_gui_update(
    manifest: ReleaseManifest,
    platform: &str,
    current_version: &str,
) -> Result<AvailableUpdate, ManifestError> {
    validate_manifest(&manifest)?;
    let current = AppVersion::parse(current_version);
    let available = AppVersion::parse(&manifest.version);
    if available <= current {
        return Err(ManifestError::NoNewerVersion);
    }
    let asset = manifest
        .gui_assets
        .get(platform)
        .cloned()
        .ok_or_else(|| ManifestError::MissingAsset(platform.to_owned()))?;
    Ok(AvailableUpdate {
        manifest,
        asset,
        target: platform.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ManifestError, PUBLIC_KEY, ReleaseManifest, select_gui_update, select_update,
        verify_manifest,
    };

    const MANIFEST: &str = "{\"schema\":1,\"version\":\"9.9.9\",\"publishedAt\":\"2026-12-24\",\"assets\":{\"aarch64-apple-darwin\":{\"name\":\"cpc-aarch64-apple-darwin.tar.gz\",\"url\":\"https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/cpc-aarch64-apple-darwin.tar.gz\",\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"size\":123},\"x86_64-pc-windows-msvc\":{\"name\":\"cpc-x86_64-pc-windows-msvc.zip\",\"url\":\"https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/cpc-x86_64-pc-windows-msvc.zip\",\"sha256\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\",\"size\":456}}}
";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTNFF6ZzlCK0ZJK25SOTgyUU90UTQydTZmdU9SdDZrRys5T0k4cDZQTC9kdytsa2FwQXRHdWFNaC9iaVAyU0d5VWd4cndsWFZXcXBvektxRmF4NHVhUldHeFZ5ZmhoU0E0PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDM0ODgwCWZpbGU6bWFuaWZlc3QuanNvbgl2ZXJzaW9uOjkuOS45Cm9NZFR3SVVvdERWTHB2UVhkaEhGMlNtNnZ1UTVVa2tlWUdUMkRHNStpTXdjWkZNblZPQ0V5Q1FMUHhxN1JLZ2Zwelc3c1VQYnBIYy9HVzRkRis5R0NnPT0K";

    #[test]
    fn verifies_fixture_and_rejects_tampering() {
        let manifest = verify_manifest(MANIFEST.as_bytes(), SIGNATURE, PUBLIC_KEY)
            .expect("fixture signature verifies");
        assert_eq!(manifest.version, "9.9.9");
        let tampered = MANIFEST.replace("9.9.9", "9.9.8");
        assert!(verify_manifest(tampered.as_bytes(), SIGNATURE, PUBLIC_KEY).is_err());
        assert!(verify_manifest(MANIFEST.as_bytes(), "not-a-signature", PUBLIC_KEY).is_err());
    }

    #[test]
    fn rejects_unsafe_urls_and_invalid_checksums() {
        let mut manifest: ReleaseManifest = serde_json::from_str(MANIFEST).expect("fixture");
        manifest
            .assets
            .get_mut("x86_64-pc-windows-msvc")
            .expect("asset")
            .url = "https://evil.example/cpc.zip".to_owned();
        let asset_manifest = manifest.clone();
        let error = select_update(asset_manifest, "x86_64-pc-windows-msvc", "0.1.0")
            .expect_err("unsafe URL rejected");
        assert!(matches!(error, ManifestError::UnsafeUrl(_)));
        manifest
            .assets
            .get_mut("x86_64-pc-windows-msvc")
            .expect("asset")
            .url =
            "https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/cpc.zip".to_owned();
        manifest
            .assets
            .get_mut("x86_64-pc-windows-msvc")
            .expect("asset")
            .sha256 = "not-a-hash".to_owned();
        let error = select_update(manifest, "x86_64-pc-windows-msvc", "0.1.0")
            .expect_err("bad checksum rejected");
        assert!(matches!(error, ManifestError::InvalidChecksum(_)));
    }

    #[test]
    fn selects_only_newer_version_for_current_target() {
        let manifest: ReleaseManifest = serde_json::from_str(MANIFEST).expect("fixture");
        let update = select_update(manifest.clone(), "aarch64-apple-darwin", "0.17.3")
            .expect("newer update");
        assert_eq!(update.version(), "9.9.9");
        assert_eq!(update.asset.name, "cpc-aarch64-apple-darwin.tar.gz");
        assert!(matches!(
            select_update(manifest.clone(), "aarch64-apple-darwin", "9.9.9"),
            Err(ManifestError::NoNewerVersion)
        ));
        assert!(matches!(
            select_update(manifest, "x86_64-unknown-linux-gnu", "0.17.3"),
            Err(ManifestError::MissingAsset(_))
        ));
    }

    #[test]
    fn selects_gui_assets_and_validates_them() {
        let mut manifest: ReleaseManifest = serde_json::from_str(MANIFEST).expect("fixture");
        assert!(matches!(
            select_gui_update(manifest.clone(), "linux-x86_64", "0.17.3"),
            Err(ManifestError::MissingAsset(_))
        ));
        manifest.gui_assets.insert(
            "linux-x86_64".to_owned(),
            super::ManifestAsset {
                name: "chipacabra-gui-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
                url: "https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/chipacabra-gui-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
                sha256: "c".repeat(64),
                size: Some(789),
            },
        );
        let update = select_gui_update(manifest.clone(), "linux-x86_64", "0.17.3")
            .expect("linux gui update");
        assert_eq!(update.version(), "9.9.9");
        assert_eq!(update.asset.size, Some(789));
        assert!(matches!(
            select_gui_update(manifest.clone(), "linux-x86_64", "9.9.9"),
            Err(ManifestError::NoNewerVersion)
        ));
        manifest
            .gui_assets
            .get_mut("linux-x86_64")
            .expect("asset")
            .url = "https://evil.example/gui.tar.gz".to_owned();
        assert!(matches!(
            select_gui_update(manifest, "linux-x86_64", "0.17.3"),
            Err(ManifestError::UnsafeUrl(_))
        ));
    }
}
