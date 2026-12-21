//! Temporary installer files and silent Windows installer execution.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::providers::ProviderError;
use crate::providers::process::{run, split_args};

/// Timeout for one installer, matching the winget provider.
pub(crate) const INSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// A downloaded installer in its own temporary directory, removed on drop.
pub(crate) struct TempInstaller {
    dir: PathBuf,
    path: PathBuf,
}

impl TempInstaller {
    /// Creates a unique temporary directory and writes the installer into it.
    pub(crate) fn create(name: &str, bytes: &[u8]) -> Result<Self, ProviderError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir = std::env::temp_dir().join(format!("chipacabra-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|error| {
            ProviderError::Unavailable(format!("cannot create temp dir: {error}"))
        })?;
        let file_name = Path::new(name)
            .file_name()
            .map_or_else(|| "installer.exe".into(), std::ffi::OsStr::to_os_string);
        let path = dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|error| {
            let _ = std::fs::remove_dir_all(&dir);
            ProviderError::Unavailable(format!("cannot write installer: {error}"))
        })?;
        Ok(Self { dir, path })
    }

    /// Path of the written installer.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempInstaller {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Runs the downloaded installer, silently.
pub(crate) fn run_installer(path: &Path, silent_args: Option<&str>) -> Result<(), ProviderError> {
    let is_msi = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("msi"));
    let command = if is_msi {
        let mut command = Command::new("msiexec");
        command.arg("/i").arg(path).arg("/qn");
        command
    } else {
        let mut command = Command::new(path);
        if let Some(args) = silent_args {
            command.args(split_args(args));
        }
        command
    };

    let output = run(command, INSTALL_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(ProviderError::CommandFailed {
            program: path.display().to_string(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        })
    }
}
