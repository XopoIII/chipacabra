//! Downloading, verifying and installing self-update archives.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::manifest::{self, AvailableUpdate, MAX_ASSET_BYTES, ManifestError};
use super::{SelfUpdateError, is_development_binary, validate_download};

/// Timeout for the archive download.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// Timeout for the post-extraction `--version` smoke test.
const SMOKE_TIMEOUT: Duration = Duration::from_secs(30);

/// Downloads and verifies the archive of a selected update, reporting bytes
/// downloaded so far and the total size when the server reports it.
///
/// # Errors
/// Returns [`SelfUpdateError`] when the asset URL is unsafe, the request
/// fails or the bytes do not match the manifest.
pub fn download_update_with_progress(
    update: &AvailableUpdate,
    on_progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, SelfUpdateError> {
    let asset = &update.asset;
    if !asset.url.starts_with(manifest::ALLOWED_ASSET_PREFIX) {
        return Err(ManifestError::UnsafeUrl(asset.url.clone()).into());
    }
    let limit = asset.size.unwrap_or(MAX_ASSET_BYTES).min(MAX_ASSET_BYTES);
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(&asset.url)
        .header("User-Agent", "chipacabra")
        .call()
        .map_err(|error| SelfUpdateError::Http(format!("{}: {error}", asset.url)))?;
    let bytes =
        crate::download::read_body_with_progress(response.body_mut(), limit, &mut |sample| {
            on_progress(sample.downloaded, sample.total);
        })
        .map_err(|error| SelfUpdateError::Http(format!("{}: {error}", asset.url)))?;
    validate_download(asset, &bytes)?;
    Ok(bytes)
}

/// Downloads and verifies the archive of a selected update.
///
/// # Errors
/// Returns [`SelfUpdateError`] when the asset URL is unsafe, the request
/// fails or the bytes do not match the manifest.
pub fn download_update(update: &AvailableUpdate) -> Result<Vec<u8>, SelfUpdateError> {
    download_update_with_progress(update, &mut |_, _| {})
}

/// Extracts, smoke-tests and installs the new CLI binary over the running one.
///
/// # Errors
/// Returns [`SelfUpdateError::DevelopmentBuild`] for debug/cargo builds,
/// [`SelfUpdateError::SmokeTest`] if `--version` does not succeed, or
/// [`SelfUpdateError::Replace`] if replacing the current executable fails.
pub fn install_binary(bytes: &[u8]) -> Result<(), SelfUpdateError> {
    let current = current_exe()?;
    if is_development_binary(&current) {
        return Err(SelfUpdateError::DevelopmentBuild);
    }
    let staged = stage_binary(&current, bytes)?;
    smoke_test(&staged, "cpc ")?;
    replace_running(&staged)
}

/// Installs a new CLI binary at `target`, replacing an existing installation.
///
/// Unlike [`install_binary`], this may replace a binary that is not the
/// running executable (used by the desktop app to update `cpc`).
///
/// # Errors
/// Returns [`SelfUpdateError`] when the binary fails its smoke test or the
/// target cannot be replaced.
pub fn install_binary_at(target: &Path, bytes: &[u8]) -> Result<(), SelfUpdateError> {
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(SelfUpdateError::TooLarge("update binary"));
    }
    let staged = stage_binary(target, bytes)?;
    smoke_test(&staged, "cpc ")?;
    std::fs::rename(&staged, target).map_err(|error| {
        let _ = std::fs::remove_file(&staged);
        SelfUpdateError::Replace(format!(
            "cannot replace {}: {error}; staged at {}",
            target.display(),
            staged.display()
        ))
    })
}

/// Replaces the running desktop binary after its signed asset was verified.
///
/// The desktop updater cannot run a headless `--version` smoke test, so it
/// relies on the manifest signature and SHA-256 check performed before this
/// call.
///
/// # Errors
/// Returns [`SelfUpdateError::DevelopmentBuild`] for debug/cargo builds or
/// [`SelfUpdateError::Replace`] when the binary cannot be replaced.
pub fn install_gui_binary(bytes: &[u8]) -> Result<(), SelfUpdateError> {
    let current = current_exe()?;
    if is_development_binary(&current) {
        return Err(SelfUpdateError::DevelopmentBuild);
    }
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(SelfUpdateError::TooLarge("update binary"));
    }
    let staged = stage_binary(&current, bytes)?;
    replace_running(&staged)
}

/// Returns the path of the running executable.
fn current_exe() -> Result<PathBuf, SelfUpdateError> {
    std::env::current_exe()
        .map_err(|error| SelfUpdateError::Io(format!("cannot locate current executable: {error}")))
}

/// Writes `bytes` next to `target` as an executable staging file.
fn stage_binary(target: &Path, bytes: &[u8]) -> Result<PathBuf, SelfUpdateError> {
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(SelfUpdateError::TooLarge("update binary"));
    }
    let Some(parent) = target.parent() else {
        return Err(SelfUpdateError::Replace(
            "target executable has no parent directory".to_owned(),
        ));
    };
    let name = target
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
        if let Err(error) =
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
        {
            let _ = std::fs::remove_file(&staged);
            return Err(SelfUpdateError::Io(format!(
                "cannot chmod staged binary: {error}"
            )));
        }
    }
    Ok(staged)
}

/// Runs `--version` on the staged binary and checks its output prefix.
fn smoke_test(staged: &Path, expected_prefix: &str) -> Result<(), SelfUpdateError> {
    let staged_text = staged.to_string_lossy().into_owned();
    let output =
        crate::providers::process::run_command(&staged_text, &["--version"], SMOKE_TIMEOUT);
    let result = match output {
        Ok(output) if output.status.success() => {
            let text = crate::text::decode_console(&output.stdout);
            if text.trim().starts_with(expected_prefix) {
                return Ok(());
            }
            Err(SelfUpdateError::SmokeTest(
                "new binary --version output did not look like cpc".to_owned(),
            ))
        }
        Ok(output) => Err(SelfUpdateError::SmokeTest(format!(
            "new binary exited with {}",
            output.status
        ))),
        Err(error) => Err(SelfUpdateError::SmokeTest(error.to_string())),
    };
    let _ = std::fs::remove_file(staged);
    result
}

/// Replaces the running executable with the staged file.
fn replace_running(staged: &Path) -> Result<(), SelfUpdateError> {
    self_replace::self_replace(staged).map_err(|error| {
        SelfUpdateError::Replace(format!("{error}; staged at {}", staged.display()))
    })
}
