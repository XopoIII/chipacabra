//! Updating the chipacabra CLI itself from a signed release manifest.
//!
//! The release manifest lives next to the release archives on GitHub
//! Releases. It is signed with the repository's Minisign key (embedded public
//! key), lists each target archive with its SHA-256 and size, and is only
//! accepted for URLs under the project's release download prefix.

mod archive;
pub mod manifest;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::download::read_body_with_progress;
use crate::providers::ProviderError;

pub use archive::extract_binary;
pub use manifest::{
    AvailableUpdate, MANIFEST_NAME, ManifestAsset, ManifestError, PUBLIC_KEY, RELEASE_BASE_URL,
    ReleaseManifest, select_update, verify_manifest,
};

/// Timeout for manifest requests.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for the archive download.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// Timeout for the post-extraction `--version` smoke test.
const SMOKE_TIMEOUT: Duration = Duration::from_secs(30);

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
    #[cfg(not(any(
        all(windows, target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64")
    )))]
    {
        ""
    }
}

/// Whether `path` looks like a cargo dev/release build instead of an installed
/// CLI binary.
pub fn is_development_binary(path: &Path) -> bool {
    cfg!(debug_assertions) || path_is_cargo_target(path)
}

/// Whether `path` sits below a cargo `target/debug` or `target/release` tree.
fn path_is_cargo_target(path: &Path) -> bool {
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
    let parsed = verify_manifest(&manifest_bytes, &signature, public_key)?;
    match select_update(parsed, target, current_version) {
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

/// Downloads and verifies the archive of a selected update.
///
/// # Errors
/// Returns [`SelfUpdateError`] when the asset URL is unsafe, the request
/// fails or the bytes do not match the manifest.
pub fn download_update(update: &AvailableUpdate) -> Result<Vec<u8>, SelfUpdateError> {
    let asset = &update.asset;
    if !asset.url.starts_with(manifest::ALLOWED_ASSET_PREFIX) {
        return Err(ManifestError::UnsafeUrl(asset.url.clone()).into());
    }
    let limit = asset
        .size
        .unwrap_or(manifest::MAX_ASSET_BYTES)
        .min(manifest::MAX_ASSET_BYTES);
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(&asset.url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| SelfUpdateError::Http(format!("{}: {error}", asset.url)))?;
    let bytes = read_body_with_progress(response.body_mut(), limit, &mut |_| {})
        .map_err(|error| SelfUpdateError::Http(format!("{}: {error}", asset.url)))?;
    validate_download(asset, &bytes)?;
    Ok(bytes)
}

/// Extracts, smoke-tests and installs the new CLI binary over the running one.
///
/// # Errors
/// Returns [`SelfUpdateError::DevelopmentBuild`] for debug/cargo builds,
/// [`SelfUpdateError::SmokeTest`] if `--version` does not succeed, or
/// [`SelfUpdateError::Replace`] if replacing the current executable fails.
pub fn install_binary(bytes: &[u8]) -> Result<(), SelfUpdateError> {
    let current = std::env::current_exe().map_err(|error| {
        SelfUpdateError::Io(format!("cannot locate current executable: {error}"))
    })?;
    if is_development_binary(&current) {
        return Err(SelfUpdateError::DevelopmentBuild);
    }
    if bytes.len() as u64 > manifest::MAX_ASSET_BYTES {
        return Err(SelfUpdateError::TooLarge("update binary"));
    }
    let Some(parent) = current.parent() else {
        return Err(SelfUpdateError::Replace(
            "current executable has no parent directory".to_owned(),
        ));
    };
    let name = current
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("cpc");
    let staged: PathBuf = parent.join(format!(".{name}.update-{}", std::process::id()));
    std::fs::write(&staged, bytes).map_err(|error| {
        SelfUpdateError::Io(format!("cannot stage {}: {error}", staged.display()))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| SelfUpdateError::Io(format!("cannot chmod staged binary: {error}")))?;
    }
    let staged_text = staged.to_string_lossy().into_owned();
    let output =
        crate::providers::process::run_command(&staged_text, &["--version"], SMOKE_TIMEOUT);
    let smoke_ok = match output {
        Ok(output) if output.status.success() => {
            let text = crate::text::decode_console(&output.stdout);
            text.trim().starts_with("cpc ")
        }
        Ok(output) => {
            let _ = std::fs::remove_file(&staged);
            return Err(SelfUpdateError::SmokeTest(format!(
                "new binary exited with {}",
                output.status
            )));
        }
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            return Err(SelfUpdateError::SmokeTest(error.to_string()));
        }
    };
    if !smoke_ok {
        let _ = std::fs::remove_file(&staged);
        return Err(SelfUpdateError::SmokeTest(
            "new binary --version output did not look like cpc".to_owned(),
        ));
    }
    self_replace::self_replace(&staged).map_err(|error| {
        SelfUpdateError::Replace(format!("{error}; staged at {}", staged.display()))
    })?;
    Ok(())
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
