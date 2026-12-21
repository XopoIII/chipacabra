//! macOS cleanup for orphaned `LaunchAgents` and `LaunchDaemons`.

use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::time::Duration;

use crate::leftovers::{LeftoverOutcome, quarantine_remove};
use crate::privilege::{run_admin_command, shell_quote};

use super::scan;

/// Removes one orphaned launchd plist, asking for administrator rights when needed.
pub(super) fn clean_macos(id: &str) -> Result<LeftoverOutcome, String> {
    let item = scan()
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    let Some(path) = item.path.clone() else {
        return Err("leftover has no path".to_owned());
    };
    remove_item(&item.name, &path)?;
    Ok(LeftoverOutcome {
        name: item.name,
        removed_paths: vec![path],
        removed_registry_keys: Vec::new(),
        removed_packages: Vec::new(),
        notes: Vec::new(),
        warnings: Vec::new(),
    })
}

/// Quarantines a user-owned file or removes a root-owned one with admin rights.
fn remove_item(name: &str, path: &Path) -> Result<(), String> {
    let root_owned = std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.uid() == 0);
    if root_owned {
        return remove_with_admin(path);
    }
    match quarantine_remove(name, path) {
        Ok(()) => Ok(()),
        Err(quarantine_error) => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                remove_with_admin(path).map_err(|admin_error| {
                    format!(
                        "{quarantine_error}; cannot remove {}: {error}; administrator cleanup failed: {admin_error}",
                        path.display()
                    )
                })
            }
            Err(error) => Err(format!(
                "{quarantine_error}; cannot remove {}: {error}",
                path.display()
            )),
        },
    }
}

/// Deletes a protected file through the elevated macOS runner.
fn remove_with_admin(path: &Path) -> Result<(), String> {
    let quoted = shell_quote(&path.to_string_lossy());
    let output = run_admin_command(&format!("/bin/rm -f -- {quoted}"), Duration::from_mins(2))
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("administrator command failed with {}", output.status)
        } else {
            stderr
        });
    }
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(format!(
            "administrator command did not remove {}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::clean_macos;

    #[test]
    fn reports_unknown_autostart_ids() {
        let error = clean_macos("autostart:/nonexistent/missing.plist")
            .expect_err("missing leftover is rejected");
        assert!(error.contains("leftover was not found"));
    }
}
