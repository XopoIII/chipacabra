//! macOS installer verification through `codesign` and Gatekeeper.
//!
//! Flat `.pkg` installers are checked with `pkgutil` and `spctl --type install`;
//! bundles and executables with `codesign --verify --deep --strict` and
//! `spctl --type execute`. `codesign` alone accepts ad-hoc and self-signed
//! signatures, so Gatekeeper's assessment is required as well.
//!
//! After verification the signer identity (`TeamIdentifier`, or the
//! `Developer ID Installer` team for packages) and bundle identifier are
//! extracted for publisher continuity checks.

use std::path::Path;
use std::process::Command;

use super::Verification;
use crate::trust::{EvidenceSet, SignerIdentity};

/// Verifies that the installer is signed and accepted by Gatekeeper.
pub(super) fn verify(path: &Path) -> Result<Verification, String> {
    if is_package(path) {
        run("/usr/sbin/pkgutil", &["--check-signature"], path)?;
        run("/usr/sbin/spctl", &["--assess", "--type", "install"], path)?;
        Ok(Verification {
            signer: inspect_package(path),
            bundle_id: None,
            evidence: EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        })
    } else {
        run(
            "/usr/bin/codesign",
            &["--verify", "--deep", "--strict"],
            path,
        )?;
        run("/usr/sbin/spctl", &["--assess", "--type", "execute"], path)?;
        let (signer, bundle_id) = inspect_bundle(path);
        Ok(Verification {
            signer,
            bundle_id,
            evidence: EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        })
    }
}

/// Extracts signer identity and bundle id from an installed or staged bundle,
/// without re-verifying its signature.
pub(super) fn inspect_identity(path: &Path) -> (Option<SignerIdentity>, Option<String>) {
    if is_package(path) {
        (inspect_package(path), None)
    } else {
        inspect_bundle(path)
    }
}

/// Reads `codesign -dvvv` metadata for a bundle or executable.
fn inspect_bundle(path: &Path) -> (Option<SignerIdentity>, Option<String>) {
    let Some(output) = tool_output("/usr/bin/codesign", &["-dvvv"], path) else {
        return (None, None);
    };
    parse_codesign_output(&output)
}

/// Reads `pkgutil --check-signature` metadata for a flat package.
fn inspect_package(path: &Path) -> Option<SignerIdentity> {
    let output = tool_output("/usr/sbin/pkgutil", &["--check-signature"], path)?;
    parse_pkgutil_output(&output)
}

/// Runs a read-only inspection command and returns decoded stdout/stderr.
fn tool_output(program: &str, args: &[&str], path: &Path) -> Option<String> {
    let output = Command::new(program).args(args).arg(path).output().ok()?;
    let mut text = crate::text::decode_console(&output.stdout).into_owned();
    if !output.status.success() || text.trim().is_empty() {
        text.push('\n');
        text.push_str(&crate::text::decode_console(&output.stderr));
    }
    Some(text)
}

/// Parses `codesign -dvvv` output into identity and bundle identifier.
pub(super) fn parse_codesign_output(text: &str) -> (Option<SignerIdentity>, Option<String>) {
    let mut identifier = None;
    let mut team = None;
    let mut authority = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Identifier=") {
            let value = value.trim();
            if !value.is_empty() {
                identifier = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("TeamIdentifier=") {
            let value = value.trim();
            if !value.is_empty() && !value.eq_ignore_ascii_case("not set") {
                team = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("Authority=") {
            let value = value.trim();
            if authority.is_none() && !value.is_empty() {
                authority = Some(value.to_owned());
            }
        }
    }
    let signer = if let Some(team) = team {
        Some(SignerIdentity {
            kind: "apple-team".to_owned(),
            key: team.clone(),
            display: authority.unwrap_or_else(|| format!("Team {team}")),
            thumbprint: None,
        })
    } else {
        authority.map(|authority| SignerIdentity {
            kind: "apple-signature".to_owned(),
            key: authority.to_ascii_lowercase(),
            display: authority,
            thumbprint: None,
        })
    };
    (signer, identifier)
}

/// Parses `pkgutil --check-signature` output into an installer signer.
pub(super) fn parse_pkgutil_output(text: &str) -> Option<SignerIdentity> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.contains(':') || !trimmed.contains('(') || !trimmed.ends_with(')') {
            continue;
        }
        let Some(open) = trimmed.rfind('(') else {
            continue;
        };
        let team = &trimmed[open + 1..trimmed.len() - 1];
        let valid_team = team.len() == 10
            && team
                .chars()
                .all(|character| character.is_ascii_alphanumeric());
        let display = trimmed
            .split_once(". ")
            .map_or(trimmed, |(_, rest)| rest)
            .trim()
            .to_owned();
        if !display.starts_with("Developer ID")
            && !display.starts_with("Apple Distribution")
            && !display.starts_with("Mac Developer")
            && !display.starts_with("3rd Party Mac Developer")
        {
            continue;
        }
        return Some(SignerIdentity {
            kind: "apple-installer".to_owned(),
            key: if valid_team {
                team.to_owned()
            } else {
                display.to_ascii_lowercase()
            },
            display,
            thumbprint: None,
        });
    }
    None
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
    use super::{is_package, parse_codesign_output, parse_pkgutil_output};
    use std::path::Path;

    #[test]
    fn recognizes_flat_installer_packages() {
        assert!(is_package(Path::new("Example.pkg")));
        assert!(is_package(Path::new("Example.PKG")));
        assert!(!is_package(Path::new("Example.app")));
        assert!(!is_package(Path::new("Example.dmg")));
    }

    #[test]
    fn parses_team_identity_and_bundle_id() {
        let text = "\
Executable=/Applications/Example.app/Contents/MacOS/Example
Identifier=com.example.app
Authority=Developer ID Application: Example OU (TEAM123456)
Authority=Developer ID Certification Authority
TeamIdentifier=TEAM123456
";
        let (signer, bundle) = parse_codesign_output(text);
        assert_eq!(bundle.as_deref(), Some("com.example.app"));
        let signer = signer.expect("signer identity");
        assert_eq!(signer.kind, "apple-team");
        assert_eq!(signer.key, "TEAM123456");
        assert!(signer.display.contains("Example OU"));
    }

    #[test]
    fn falls_back_to_authority_without_team_id() {
        let (signer, bundle) = parse_codesign_output(
            "Identifier=com.example.adhoc\nAuthority=Example Authority\nTeamIdentifier=not set\n",
        );
        assert_eq!(bundle.as_deref(), Some("com.example.adhoc"));
        let signer = signer.expect("authority identity");
        assert_eq!(signer.kind, "apple-signature");
        assert!(signer.key.contains("example authority"));
    }

    #[test]
    fn parses_pkgutil_installer_identity() {
        let text = "\
Package \"Example.pkg\":
   Status: signed by a developer certificate issued by Apple for distribution
   Certificate Chain:
    1. Developer ID Installer: Example OU (TEAM123456)
    2. Developer ID Certification Authority
";
        let signer = parse_pkgutil_output(text).expect("installer signer");
        assert_eq!(signer.kind, "apple-installer");
        assert_eq!(signer.key, "TEAM123456");
        assert!(signer.display.starts_with("Developer ID Installer:"));
        assert!(parse_pkgutil_output("Status: unsigned\n").is_none());
    }
}
