//! Installing macOS application archives (`.zip`, `.dmg`, `.pkg`).
//!
//! Every downloaded bundle is checked with `codesign` and Gatekeeper before it
//! replaces an installed application. The old bundle is kept until the copy
//! succeeds and restored if anything fails.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::providers::ProviderError;
use crate::providers::process::run;

/// Timeout for extracting/copying archives.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(5);

/// Timeout for mounting a disk image.
const MOUNT_TIMEOUT: Duration = Duration::from_secs(60);

/// Installs an application archive downloaded from a provider.
///
/// `destination` is the existing `.app` path to replace when known; otherwise
/// the bundle is copied to `/Applications`.
///
/// # Errors
/// Returns [`ProviderError`] when the archive format is unsupported, the
/// extracted app fails signature verification, or copying fails.
pub fn install_archive(
    name: &str,
    bytes: &[u8],
    destination: Option<&Path>,
    bundle_id: Option<&str>,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let work =
        std::env::temp_dir().join(format!("chipacabra-install-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|error| {
        ProviderError::Unavailable(format!("cannot create install directory: {error}"))
    })?;
    let file_name = Path::new(name)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("update.bin");
    let archive = work.join(file_name);
    let result = std::fs::write(&archive, bytes)
        .map_err(|error| {
            ProviderError::Unavailable(format!("cannot write downloaded archive: {error}"))
        })
        .and_then(|()| {
            if let Some(bundle_id) = bundle_id {
                quit_app(bundle_id);
            }
            let extension = Path::new(name)
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            match extension.as_str() {
                "zip" => install_zip(&archive, &work, destination, trust),
                "dmg" => install_dmg(&archive, &work, destination, trust),
                "pkg" => install_pkg(&archive, trust),
                other => Err(ProviderError::Unavailable(format!(
                    "unsupported macOS update archive: .{other}"
                ))),
            }
        });
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Extracts a `.zip` archive and installs the app bundle inside.
fn install_zip(
    archive: &Path,
    work: &Path,
    destination: Option<&Path>,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    let extract = work.join("extract");
    std::fs::create_dir_all(&extract).map_err(|error| {
        ProviderError::Unavailable(format!("cannot create extract directory: {error}"))
    })?;
    let mut command = tool("/usr/bin/ditto", &["-x", "-k"]);
    command.arg(archive).arg(&extract);
    let output = run(command, INSTALL_TIMEOUT)?;
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: "ditto -x -k".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        });
    }
    let bundle = find_app(&extract, destination)?;
    install_bundle(&bundle, destination, trust)
}

/// Mounts a `.dmg`, installs the app bundle and detaches it again.
fn install_dmg(
    archive: &Path,
    work: &Path,
    destination: Option<&Path>,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    let mount = work.join("mnt");
    std::fs::create_dir_all(&mount).map_err(|error| {
        ProviderError::Unavailable(format!("cannot create mount directory: {error}"))
    })?;
    let mut attach = tool(
        "/usr/bin/hdiutil",
        &["attach", "-nobrowse", "-readonly", "-noautoopen"],
    );
    attach.arg("-mountpoint").arg(&mount).arg(archive);
    let output = run(attach, MOUNT_TIMEOUT)?;
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: "hdiutil attach".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        });
    }
    let result = find_app(&mount, destination)
        .and_then(|bundle| install_bundle(&bundle, destination, trust));
    let mut detach = tool("/usr/bin/hdiutil", &["detach", "-force"]);
    detach.arg(&mount);
    let _ = run(detach, MOUNT_TIMEOUT);
    result
}

/// Verifies a staged package or bundle with update-level trust checks when a
/// request is supplied, otherwise with the standalone installer check.
fn verify_mac(
    path: &Path,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    if let Some((update, evidence)) = trust {
        crate::verify::verify_for_update(update, path, evidence)?;
        Ok(())
    } else {
        crate::verify::verify_installer(path)
    }
}

/// Verifies and runs a `.pkg` installer with administrator rights.
fn install_pkg(
    archive: &Path,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    verify_mac(archive, trust)?;
    let path = archive.to_string_lossy().replace('\'', "'\\''");
    let script = format!("/usr/sbin/installer -pkg '{path}' -target /");
    let escaped = script.replace('\\', "\\\\").replace('"', "\\\"");
    let apple_script = format!("do shell script \"{escaped}\" with administrator privileges");
    let mut osascript = tool("/usr/bin/osascript", &["-e"]);
    osascript.arg(&apple_script);
    let output = run(osascript, INSTALL_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(ProviderError::CommandFailed {
            program: "installer -pkg".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        })
    }
}

/// Prepares a command with separate arguments.
fn tool(program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// Finds the application bundle in an extracted/mounted directory.
fn find_app(root: &Path, destination: Option<&Path>) -> Result<PathBuf, ProviderError> {
    let wanted = destination.and_then(|path| path.file_name());
    let mut candidates = Vec::new();
    collect_apps(root, 2, &mut candidates);
    if let Some(wanted) = wanted
        && let Some(found) = candidates
            .iter()
            .find(|path| path.file_name() == Some(wanted))
    {
        return Ok(found.clone());
    }
    candidates
        .into_iter()
        .min_by_key(|path| path.components().count())
        .ok_or_else(|| {
            ProviderError::Unavailable("the downloaded archive contains no .app bundle".to_owned())
        })
}

/// Collects `.app` bundles below `dir` up to a small depth.
fn collect_apps(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !path.is_dir() || name.starts_with('.') {
            continue;
        }
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        {
            out.push(path);
        } else if depth > 0 && name != "__MACOSX" {
            collect_apps(&path, depth - 1, out);
        }
    }
}

/// Verifies and copies one app bundle over the destination, keeping a backup.
fn install_bundle(
    bundle: &Path,
    destination: Option<&Path>,
    trust: Option<(&crate::model::AppUpdate, crate::trust::EvidenceSet)>,
) -> Result<(), ProviderError> {
    verify_mac(bundle, trust)?;
    let destination = destination.map_or_else(
        || PathBuf::from("/Applications").join(bundle_file_name(bundle)),
        Path::to_path_buf,
    );
    let Some(parent) = destination.parent() else {
        return Err(ProviderError::Unavailable(format!(
            "invalid destination {}",
            destination.display()
        )));
    };
    if !parent.is_dir() {
        std::fs::create_dir_all(parent).map_err(|error| {
            ProviderError::Unavailable(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    let backup = parent.join(format!(
        ".{}.chipacabra-old-{}",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("app"),
        std::process::id()
    ));
    let had_old = destination.exists();
    if had_old {
        let _ = std::fs::remove_dir_all(&backup);
        std::fs::rename(&destination, &backup).map_err(|error| {
            ProviderError::Unavailable(format!(
                "cannot move old app aside ({}): {error}",
                destination.display()
            ))
        })?;
    }
    let mut ditto = tool("/usr/bin/ditto", &[]);
    ditto.arg(bundle).arg(&destination);
    let copied = run(ditto, INSTALL_TIMEOUT);
    let outcome = match copied {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(ProviderError::CommandFailed {
            program: "ditto".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        }),
        Err(error) => Err(error),
    };
    match outcome {
        Ok(()) => {
            if had_old {
                let _ = std::fs::remove_dir_all(&backup);
            }
            Ok(())
        }
        Err(error) => {
            let _ = std::fs::remove_dir_all(&destination);
            if had_old {
                let _ = std::fs::rename(&backup, &destination);
            }
            Err(error)
        }
    }
}

/// File name of an app bundle for default destinations.
fn bundle_file_name(bundle: &Path) -> String {
    bundle
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Application.app")
        .to_owned()
}

/// Asks a running application to quit before its bundle is replaced.
fn quit_app(bundle_id: &str) {
    let script = format!(
        "tell application id \"{}\" to quit",
        bundle_id.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let mut osascript = tool("/usr/bin/osascript", &["-e"]);
    osascript.arg(script);
    let _ = osascript.status();
    std::thread::sleep(Duration::from_millis(800));
}

#[cfg(test)]
mod tests {
    use super::collect_apps;
    use std::path::Path;

    #[test]
    fn finds_nested_app_bundles_but_skips_hidden_ones() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-macinstall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("Nested/Tool.app");
        std::fs::create_dir_all(&app).expect("app dir creates");
        std::fs::create_dir_all(root.join(".hidden/Hidden.app")).expect("hidden creates");
        let mut found = Vec::new();
        collect_apps(Path::new(&root), 2, &mut found);
        assert_eq!(found, [app]);
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }
}
