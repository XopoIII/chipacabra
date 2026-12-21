//! macOS installer verification through `codesign` and Gatekeeper.
//!
//! Flat `.pkg` installers are checked with `pkgutil` and `spctl --type install`;
//! bundles and executables with `codesign --verify --deep --strict` and
//! `spctl --type execute`. `codesign` alone accepts ad-hoc and self-signed
//! signatures, so Gatekeeper's assessment is required as well.

use std::path::Path;
use std::process::Command;

/// Verifies that the installer is signed and accepted by Gatekeeper.
pub(super) fn verify(path: &Path) -> Result<(), String> {
    if is_package(path) {
        run("/usr/sbin/pkgutil", &["--check-signature"], path)?;
        run("/usr/sbin/spctl", &["--assess", "--type", "install"], path)
    } else {
        run(
            "/usr/bin/codesign",
            &["--verify", "--deep", "--strict"],
            path,
        )?;
        run("/usr/sbin/spctl", &["--assess", "--type", "execute"], path)
    }
}

/// Whether the file is a flat installer package.
fn is_package(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pkg"))
}

/// Runs one verification tool and reports its refusal with its output.
fn run(program: &str, args: &[&str], path: &Path) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .arg(path)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = crate::text::decode_console(&output.stderr)
        .trim()
        .to_owned();
    let stdout = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    let detail = if stderr.is_empty() { stdout } else { stderr };
    let name = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    if detail.is_empty() {
        Err(format!("{name} rejected the file ({})", output.status))
    } else {
        Err(format!("{name}: {detail}"))
    }
}

#[cfg(test)]
mod tests {
    use super::is_package;
    use std::path::Path;

    #[test]
    fn recognizes_flat_installer_packages() {
        assert!(is_package(Path::new("Example.pkg")));
        assert!(is_package(Path::new("Example.PKG")));
        assert!(!is_package(Path::new("Example.app")));
        assert!(!is_package(Path::new("Example.dmg")));
    }
}
