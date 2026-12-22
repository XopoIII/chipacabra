//! Classification of winget upgrade failures and retry policy.

use std::process::Output;

use crate::providers::ProviderError;
use crate::text::decode_console;

/// Broad cause of one failed `winget upgrade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FailureKind {
    /// Downloading the installer timed out or failed at the network layer.
    Network,
    /// The installer was cancelled, often by declining an elevation prompt.
    Cancelled,
    /// winget no longer matches the installed package id.
    NotInstalled,
    /// winget refuses to upgrade this package and points to the publisher.
    CannotUpgrade,
    /// No newer version is offered any more.
    NoUpgrade,
    /// The installed package uses a different installer technology.
    DifferentTechnology,
    /// User-scope packages cannot be changed from an administrator context.
    AdminContext,
    /// Anything else winget reported.
    Other,
}

/// Classifies a failed winget upgrade from its exit code and output.
pub(super) fn classify(output: &Output) -> FailureKind {
    let text = combined_output(output).to_ascii_lowercase();
    let code = output.status.code().map(|code| code as u32);
    if matches!(
        code,
        Some(0x8007_2ee2 | 0x8007_2efd | 0x8007_2ee7 | 0x8007_2f8f | 0x8007_2ee6)
    ) || text.contains("0x80072ee2")
        || text.contains("0x80072efd")
        || text.contains("0x80072ee7")
        || text.contains("internetopenurl() failed")
        || text.contains("internetreadfile() failed")
        || text.contains("deliveryoptimization error")
    {
        return FailureKind::Network;
    }
    if code == Some(0x8a15_010c)
        || text.contains("you cancelled the installation")
        || text.contains("shellexecute installer failed: 2")
        || text.contains("0x8a15010c")
    {
        return FailureKind::Cancelled;
    }
    if code == Some(0x8a15_0014)
        || text.contains("no installed package found matching input criteria")
        || text.contains("0x8a150014")
    {
        return FailureKind::NotInstalled;
    }
    if code == Some(0x8a15_0114)
        || text.contains("cannot be upgraded using winget")
        || text.contains("0x8a150114")
    {
        return FailureKind::CannotUpgrade;
    }
    if code == Some(0x8a15_002b)
        || text.contains("no available upgrade found")
        || text.contains("0x8a15002b")
    {
        return FailureKind::NoUpgrade;
    }
    if code == Some(0x8a15_008e)
        || text.contains("install technology is different")
        || text.contains("0x8a15008e")
    {
        return FailureKind::DifferentTechnology;
    }
    if code == Some(0x8a15_007d)
        || text.contains("administrator context on packages installed within the user scope")
        || text.contains("0x8a15007d")
    {
        return FailureKind::AdminContext;
    }
    FailureKind::Other
}

/// Whether another attempt after a short delay can reasonably succeed.
pub(super) fn is_retryable(kind: FailureKind) -> bool {
    kind == FailureKind::Network
}

/// Builds the user-facing provider error for a failed winget attempt.
pub(super) fn failure_error(output: &Output, kind: FailureKind) -> ProviderError {
    let reason = match kind {
        FailureKind::Network => {
            "winget could not download the installer: network timeout; update the network connection and retry"
        }
        FailureKind::Cancelled => {
            "the installer was cancelled; an administrator prompt may have been declined"
        }
        FailureKind::NotInstalled => {
            "winget no longer matches the installed package; run a new check to refresh the update list"
        }
        FailureKind::CannotUpgrade => {
            "winget cannot upgrade this package; update it with the publisher's own updater"
        }
        FailureKind::NoUpgrade => "no newer version is offered by winget any more",
        FailureKind::DifferentTechnology => {
            "the newer version uses a different installer technology; uninstall the old version and run a new check"
        }
        FailureKind::AdminContext => {
            "winget refused this operation from an administrator context; user-scope packages must be updated without elevation"
        }
        FailureKind::Other => "winget reported an error",
    };
    let raw = raw_output(output);
    let stderr = if raw.is_empty() {
        reason.to_owned()
    } else {
        format!("{reason}\n{raw}")
    };
    ProviderError::CommandFailed {
        program: "winget".to_owned(),
        status: output.status.to_string(),
        stderr,
    }
}

/// Extracts the most useful raw output text from one winget run.
pub(super) fn raw_output(output: &Output) -> String {
    let stderr = decode_console(&output.stderr);
    let stderr = stderr.trim();
    if stderr.is_empty() {
        decode_console(&output.stdout).trim().to_owned()
    } else {
        stderr.to_owned()
    }
}

/// Combines stdout and stderr for failure matching.
fn combined_output(output: &Output) -> String {
    format!(
        "{}\n{}",
        decode_console(&output.stdout),
        decode_console(&output.stderr)
    )
}

#[cfg(test)]
mod tests {
    use super::{FailureKind, classify, is_retryable};
    use std::process::{Command, Output};

    fn output(code: Option<i32>, stdout: &str) -> Output {
        let status = match code {
            Some(_) => {
                #[cfg(windows)]
                {
                    let mut command = Command::new("cmd");
                    command.args(["/C", &format!("exit {}", code.unwrap_or(1))]);
                    command.output().expect("exit command").status
                }
                #[cfg(not(windows))]
                {
                    let mut command = Command::new("sh");
                    command.args(["-c", &format!("exit {}", code.unwrap_or(1))]);
                    command.output().expect("exit command").status
                }
            }
            None => Command::new("true").status().expect("status"),
        };
        Output {
            status,
            stdout: stdout.as_bytes().to_vec(),
            stderr: Vec::new(),
        }
    }

    #[test]
    fn classifies_network_and_cancelled_failures() {
        let network = output(
            Some(0),
            "Downloading https://example.invalid\nInternetOpenUrl() failed.\n0x80072ee2 : timeout",
        );
        assert_eq!(classify(&network), FailureKind::Network);
        assert!(is_retryable(classify(&network)));

        let cancelled = output(
            Some(0),
            "You cancelled the installation.\nInstaller failed with exit code: 2",
        );
        assert_eq!(classify(&cancelled), FailureKind::Cancelled);
        assert!(!is_retryable(classify(&cancelled)));
    }

    #[test]
    fn classifies_winget_known_limitations() {
        let not_installed = output(
            Some(0),
            "No installed package found matching input criteria.",
        );
        assert_eq!(classify(&not_installed), FailureKind::NotInstalled);
        let cannot = output(
            Some(0),
            "The package cannot be upgraded using WinGet. Please use the method provided by the publisher",
        );
        assert_eq!(classify(&cannot), FailureKind::CannotUpgrade);
        let no_upgrade = output(Some(0), "No available upgrade found.");
        assert_eq!(classify(&no_upgrade), FailureKind::NoUpgrade);
        let different = output(
            Some(0),
            "A newer version was found, but the install technology is different",
        );
        assert_eq!(classify(&different), FailureKind::DifferentTechnology);
        let admin = output(
            Some(0),
            "The requested operation is not permitted from an administrator context on packages installed within the user scope.",
        );
        assert_eq!(classify(&admin), FailureKind::AdminContext);
        let other = output(Some(0), "some unknown error");
        assert_eq!(classify(&other), FailureKind::Other);
    }
}
