//! Updating the chipacabra CLI itself from a signed release manifest.
//!
//! The release manifest lives next to the release archives on GitHub
//! Releases. It is signed with the repository's Minisign key (embedded public
//! key), lists each target archive with its SHA-256 and size, and is only
//! accepted for URLs under the project's release download prefix.

mod archive;
mod install;
pub mod manifest;

use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::download::read_body_with_progress;
use crate::providers::ProviderError;

pub use archive::{extract_binary, extract_gui_binary};
pub use install::{
    download_update, download_update_with_progress, install_binary, install_binary_at,
    install_gui_binary,
};
pub use manifest::{
    AvailableUpdate, MANIFEST_NAME, ManifestAsset, ManifestError, PUBLIC_KEY, RELEASE_BASE_URL,
    ReleaseManifest, select_gui_update, select_update, verify_manifest,
};

/// Timeout for manifest requests.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors from the CLI self-update flow.
#[derive(Debug, thiserror::Error)]
pub enum SelfUpdateError {
    /// Manifest verification or selection failed.
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    /// This platform has no supported CLI update target.
    #[error("self-update is not supported on this platform")]
    UnsupportedPlatform,
    /// HTTP request or response failed.
    #[error("self-update request failed: {0}")]
    Http(String),
    /// Downloaded data was invalid.
    #[error("invalid update download: {0}")]
    InvalidDownload(String),
    /// Archive extraction failed.
    #[error("{0}")]
    Archive(String),
    /// The running binary is not a release installation.
    #[error("refusing to self-update a development build; run an installed cpc")]
    DevelopmentBuild,
    /// The extracted binary failed its smoke test.
    #[error("new cpc binary failed validation: {0}")]
    SmokeTest(String),
    /// Replacing the running binary failed.
    #[error("cannot replace cpc binary: {0}")]
    Replace(String),
    /// Size limit exceeded.
    #[error("{0} is too large")]
    TooLarge(&'static str),
    /// File system operation failed.
    #[error("self-update I/O error: {0}")]
    Io(String),
}

/// Current target triple used as the manifest asset key.
pub fn current_target() -> &'static str {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(not(any(
        all(windows, target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    {
        ""
    }
}

/// Desktop updater platform key used in the signed release manifest.
pub fn current_gui_platform() -> &'static str {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "darwin-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "darwin-x86_64"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x86_64"
    }
    #[cfg(not(any(
        all(windows, target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    {
        ""
    }
}

/// Checks a downloaded asset against its manifest size and SHA-256.
///
/// # Errors
/// Returns [`SelfUpdateError::InvalidDownload`] on a size or checksum mismatch.
pub fn validate_download(asset: &ManifestAsset, bytes: &[u8]) -> Result<(), SelfUpdateError> {
    if let Some(expected) = asset.size
        && expected != bytes.len() as u64
    {
        return Err(SelfUpdateError::InvalidDownload(format!(
            "size mismatch: expected {expected}, got {}",
            bytes.len()
        )));
    }
    let actual = Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        });
    if actual != asset.sha256.to_ascii_lowercase() {
        return Err(SelfUpdateError::InvalidDownload(format!(
            "SHA-256 mismatch: expected {}, got {actual}",
            asset.sha256
        )));
    }
    Ok(())
}

/// Whether `path` looks like a cargo dev/release build instead of an installed
/// CLI binary.
pub fn is_development_binary(path: &std::path::Path) -> bool {
    cfg!(debug_assertions) || path_is_cargo_target(path)
}

/// Whether `path` sits below a cargo `target/debug` or `target/release` tree.
fn path_is_cargo_target(path: &std::path::Path) -> bool {
    let components: Vec<_> = path
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .collect();
    components
        .windows(2)
        .any(|pair| pair[0] == "target" && matches!(pair[1], "debug" | "release"))
}

/// Downloads and verifies the signed manifest and selects an update newer
/// than `current_version`.
///
/// `base_url` defaults to [`RELEASE_BASE_URL`]; an alternate URL can be used
/// for local tests, but its manifest must still verify against `public_key`.
///
/// # Errors
/// Returns [`SelfUpdateError`] on network, signature, schema or selection
/// errors. `Ok(None)` means the running version is up to date.
pub fn fetch_update(
    current_version: &str,
    public_key: &str,
    base_url: &str,
) -> Result<Option<AvailableUpdate>, SelfUpdateError> {
    let target = current_target();
    if target.is_empty() {
        return Err(SelfUpdateError::UnsupportedPlatform);
    }
    let manifest = fetch_manifest(public_key, base_url)?;
    select_optional(select_update(manifest, target, current_version))
}

/// Downloads and verifies the signed manifest and selects the desktop update
/// for `platform` (see [`current_gui_platform`]).
///
/// # Errors
/// Returns [`SelfUpdateError`] on network, signature, schema or selection
/// errors. `Ok(None)` means the running version is up to date.
pub fn fetch_gui_update(
    current_version: &str,
    public_key: &str,
    base_url: &str,
) -> Result<Option<AvailableUpdate>, SelfUpdateError> {
    let platform = current_gui_platform();
    if platform.is_empty() {
        return Err(SelfUpdateError::UnsupportedPlatform);
    }
    let manifest = fetch_manifest(public_key, base_url)?;
    select_optional(select_gui_update(manifest, platform, current_version))
}

/// Fetches and verifies the signed release manifest from `base_url`.
fn fetch_manifest(public_key: &str, base_url: &str) -> Result<ReleaseManifest, SelfUpdateError> {
    let agent = metadata_agent();
    let base = base_url.trim_end_matches('/');
    let manifest_url = format!("{base}/{MANIFEST_NAME}");
    let signature_url = format!("{manifest_url}.sig");
    let manifest_bytes = fetch_bounded(
        &agent,
        &manifest_url,
        manifest::MAX_MANIFEST_BYTES,
        "update manifest",
    )?;
    let signature_bytes = fetch_bounded(
        &agent,
        &signature_url,
        manifest::MAX_SIGNATURE_BYTES,
        "update signature",
    )?;
    let signature = String::from_utf8(signature_bytes).map_err(|error| {
        SelfUpdateError::InvalidDownload(format!("signature is not UTF-8: {error}"))
    })?;
    Ok(verify_manifest(&manifest_bytes, &signature, public_key)?)
}

/// Maps "no newer version" to `Ok(None)` and keeps other selection errors.
fn select_optional(
    selection: Result<AvailableUpdate, ManifestError>,
) -> Result<Option<AvailableUpdate>, SelfUpdateError> {
    match selection {
        Ok(update) => Ok(Some(update)),
        Err(ManifestError::NoNewerVersion) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Fetches a small metadata file with a byte cap.
fn fetch_bounded(
    agent: &ureq::Agent,
    url: &str,
    limit: u64,
    label: &'static str,
) -> Result<Vec<u8>, SelfUpdateError> {
    let mut response = agent
        .get(url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| SelfUpdateError::Http(format!("{url}: {error}")))?;
    let bytes = read_body_with_progress(response.body_mut(), limit.saturating_add(1), &mut |_| {})
        .map_err(|error| SelfUpdateError::Http(format!("{url}: {error}")))?;
    if bytes.len() as u64 > limit {
        return Err(SelfUpdateError::TooLarge(label));
    }
    Ok(bytes)
}

/// Maps a self-update error into a provider error when callers need one.
impl From<SelfUpdateError> for ProviderError {
    fn from(error: SelfUpdateError) -> Self {
        ProviderError::Unavailable(error.to_string())
    }
}

/// Agent used for signed metadata requests.
fn metadata_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(METADATA_TIMEOUT))
        .build();
    ureq::Agent::new_with_config(config)
}

#[cfg(test)]
mod tests {
    use super::manifest::{ManifestAsset, select_update, verify_manifest};
    use super::{
        MANIFEST_NAME, PUBLIC_KEY, SelfUpdateError, current_target, extract_binary,
        is_development_binary, validate_download,
    };
    use crate::version::AppVersion;

    const MANIFEST: &str = "{\"schema\":1,\"version\":\"9.9.9\",\"publishedAt\":\"2026-12-24\",\"assets\":{\"aarch64-apple-darwin\":{\"name\":\"cpc-aarch64-apple-darwin.tar.gz\",\"url\":\"https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/cpc-aarch64-apple-darwin.tar.gz\",\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"size\":123},\"x86_64-pc-windows-msvc\":{\"name\":\"cpc-x86_64-pc-windows-msvc.zip\",\"url\":\"https://github.com/Xopoiii/chipacabra/releases/download/v9.9.9/cpc-x86_64-pc-windows-msvc.zip\",\"sha256\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\",\"size\":456}}}
";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTNFF6ZzlCK0ZJK25SOTgyUU90UTQydTZmdU9SdDZrRys5T0k4cDZQTC9kdytsa2FwQXRHdWFNaC9iaVAyU0d5VWd4cndsWFZXcXBvektxRmF4NHVhUldHeFZ5ZmhoU0E0PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDM0ODgwCWZpbGU6bWFuaWZlc3QuanNvbgl2ZXJzaW9uOjkuOS45Cm9NZFR3SVVvdERWTHB2UVhkaEhGMlNtNnZ1UTVVa2tlWUdUMkRHNStpTXdjWkZNblZPQ0V5Q1FMUHhxN1JLZ2Zwelc3c1VQYnBIYy9HVzRkRis5R0NnPT0K";

    #[test]
    fn verifies_valid_fixture_and_rejects_tampering() {
        let manifest = verify_manifest(MANIFEST.as_bytes(), SIGNATURE, PUBLIC_KEY)
            .expect("fixture signature verifies");
        assert_eq!(manifest.version, "9.9.9");
        let tampered = MANIFEST.replace("9.9.9", "9.9.8");
        assert!(verify_manifest(tampered.as_bytes(), SIGNATURE, PUBLIC_KEY).is_err());
    }

    #[test]
    fn selects_newer_platform_asset() {
        let manifest =
            verify_manifest(MANIFEST.as_bytes(), SIGNATURE, PUBLIC_KEY).expect("fixture verifies");
        let update = select_update(manifest.clone(), "aarch64-apple-darwin", "0.17.3")
            .expect("update selected");
        assert_eq!(update.asset.name, "cpc-aarch64-apple-darwin.tar.gz");
        assert!(select_update(manifest.clone(), "aarch64-apple-darwin", "9.9.9").is_err());
        assert!(select_update(manifest, "x86_64-unknown-linux-gnu", "0.17.3").is_err());
    }

    #[test]
    fn validates_download_size_and_hash() {
        let bytes = b"hello";
        let mut asset = ManifestAsset {
            name: "cpc.tar.gz".to_owned(),
            url: "https://github.com/Xopoiii/chipacabra/releases/download/v1/cpc.tar.gz".to_owned(),
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_owned(),
            size: Some(5),
        };
        validate_download(&asset, bytes).expect("valid download");
        asset.size = Some(6);
        assert!(matches!(
            validate_download(&asset, bytes),
            Err(SelfUpdateError::InvalidDownload(_))
        ));
        asset.size = Some(5);
        asset.sha256 = "0".repeat(64);
        assert!(matches!(
            validate_download(&asset, bytes),
            Err(SelfUpdateError::InvalidDownload(_))
        ));
    }

    #[test]
    fn development_binary_detection_and_platform_constants() {
        assert!(super::path_is_cargo_target(std::path::Path::new(
            "target/debug/cpc"
        )));
        assert!(super::path_is_cargo_target(std::path::Path::new(
            "target/release/cpc"
        )));
        assert!(!super::path_is_cargo_target(std::path::Path::new(
            "/Users/me/.local/bin/cpc"
        )));
        if cfg!(debug_assertions) {
            assert!(is_development_binary(std::path::Path::new(
                "/Users/me/.local/bin/cpc"
            )));
        }
        assert_eq!(MANIFEST_NAME, "chipacabra-release.json");
        if cfg!(any(windows, target_os = "macos")) {
            assert_ne!(current_target(), "");
        }
        let _ = AppVersion::parse("1.0.0");
        let _ = extract_binary;
    }
}
