//! Structured messages for localized GUI views.
//!
//! The core keeps emitting plain English text for the CLI and TUI. GUI view
//! models carry a [`TextMessage`] alongside each string so the `SolidJS` UI can
//! translate already-loaded data immediately when the language changes.

use chipacabra_core::doctor::Check;
use chipacabra_core::gist_sync::GistSyncError;
use chipacabra_core::i18n::TextMessage;
use chipacabra_core::providers::ProviderError;
use serde::Serialize;

/// Converts a Gist sync failure into a keyed banner message.
pub(crate) fn gist_sync_error_message(error: &GistSyncError) -> TextMessage {
    let fallback = error.to_string();
    match error {
        GistSyncError::NotAuthenticated => {
            TextMessage::new("sync.error.notAuthenticated", fallback)
        }
        GistSyncError::NotConfigured => TextMessage::new("sync.error.notConfigured", fallback),
        GistSyncError::Provider(detail) => {
            TextMessage::new("sync.error.provider", fallback).with_param("detail", detail)
        }
        GistSyncError::Conflicts { conflicts, .. } => {
            TextMessage::new("sync.error.conflicts", fallback)
                .with_param("detail", chipacabra_core::sync::format_conflicts(conflicts))
        }
        GistSyncError::Profile(_) | GistSyncError::Io(_) => TextMessage::new("", fallback),
    }
}

/// Converts a provider error into a keyed message while keeping the raw text.
pub(crate) fn provider_error_message(error: &ProviderError) -> TextMessage {
    let fallback = error.to_string();
    match error {
        ProviderError::Unavailable(detail) => {
            TextMessage::new("provider.error.unavailable", fallback).with_param("detail", detail)
        }
        ProviderError::Timeout => TextMessage::new("provider.error.timeout", fallback),
        ProviderError::Cancelled => TextMessage::new("provider.error.cancelled", fallback),
        ProviderError::CommandFailed {
            program,
            status,
            stderr,
        } => TextMessage::new("provider.error.commandFailed", fallback)
            .with_param("program", program)
            .with_param("status", status)
            .with_param("stderr", stderr),
        ProviderError::ChecksumMismatch { expected, actual } => {
            TextMessage::new("provider.error.checksumMismatch", fallback)
                .with_param("expected", expected)
                .with_param("actual", actual)
        }
        ProviderError::Unverified { file, reason } => {
            TextMessage::new("provider.error.unverified", fallback)
                .with_param("file", file)
                .with_param("reason", reason)
        }
        ProviderError::Unsupported => TextMessage::new("provider.error.unsupported", fallback),
        ProviderError::Unauthorized(detail) => {
            TextMessage::new("provider.error.unauthorized", fallback).with_param("detail", detail)
        }
        ProviderError::RateLimited(detail) => {
            TextMessage::new("provider.error.rateLimited", fallback).with_param("detail", detail)
        }
        ProviderError::NotFound(item) => {
            TextMessage::new("provider.error.notFound", fallback).with_param("item", item)
        }
        ProviderError::NoRelease(_) => TextMessage::new("", fallback),
        ProviderError::PublisherChanged { package, old, new } => {
            TextMessage::new("provider.error.publisherChanged", fallback)
                .with_param("package", package)
                .with_param("old", old)
                .with_param("new", new)
        }
        ProviderError::WeakerEvidence { package, missing } => {
            TextMessage::new("provider.error.weakerEvidence", fallback)
                .with_param("package", package)
                .with_param("missing", missing)
        }
    }
}

/// Maps a check-progress label from core to a translatable message.
pub(crate) fn progress_message(label: &str) -> TextMessage {
    let fallback = label.to_owned();
    let static_key = match label {
        "Scanning installed applications" => Some("progress.stage.scanInstalled"),
        "Looking for leftover files" => Some("progress.stage.lookingLeftovers"),
        "Combining results" => Some("progress.stage.combining"),
        "Finishing up" => Some("progress.stage.finishing"),
        "Checking winget packages" => Some("progress.stage.checkingWinget"),
        "Checking Roblox updates" => Some("progress.stage.checkingRoblox"),
        "Checking Scoop packages" => Some("progress.stage.checkingScoop"),
        "Checking Chocolatey packages" => Some("progress.stage.checkingChocolatey"),
        "Checking Microsoft Store packages" => Some("progress.stage.checkingMsStore"),
        "Checking WSL2 packages" => Some("progress.stage.checkingWsl"),
        "Checking Windows Update drivers" => Some("progress.stage.checkingDrivers"),
        "Checking Homebrew packages" => Some("progress.stage.checkingBrew"),
        "Checking MacPorts packages" => Some("progress.stage.checkingMacPorts"),
        "Checking the Mac App Store" => Some("progress.stage.checkingAppStore"),
        "Checking Sparkle updates" => Some("progress.stage.checkingSparkle"),
        "Checking npm packages" => Some("progress.stage.checkingNpm"),
        "Checking Node.js versions" => Some("progress.stage.checkingNvm"),
        "Checking Cargo packages" => Some("progress.stage.checkingCargo"),
        "Checking Python packages" => Some("progress.stage.checkingPip"),
        "Checking pipx applications" => Some("progress.stage.checkingPipx"),
        "Checking Ruby gems" => Some("progress.stage.checkingGem"),
        "Checking Go tools" => Some("progress.stage.checkingGo"),
        "Checking GitHub releases" => Some("progress.stage.checkingGithub"),
        "Checking WSL2 GitHub releases" => Some("progress.stage.checkingWslGithub"),
        "Combining WSL2 results" => Some("progress.stage.combiningWsl"),
        "Finishing WSL2 check" => Some("progress.stage.finishingWsl"),
        "Looking for WSL2 distributions" => Some("progress.stage.lookingWslDistros"),
        "No WSL2 distributions found" => Some("progress.stage.noWslDistros"),
        "Checking WSL2 leftovers" => Some("progress.stage.checkingWslLeftovers"),
        "Sorting WSL2 results" => Some("progress.stage.sortingWsl"),
        "Listing installed WSL2 packages" => Some("progress.stage.listingWslPackages"),
        _ => None,
    };
    if let Some(key) = static_key {
        return TextMessage::new(key, fallback);
    }
    if let Some(distro) = label.strip_prefix("Inspecting WSL2 distribution ") {
        return TextMessage::new("progress.stage.inspectingWslDistro", fallback)
            .with_param("distro", distro);
    }
    if let Some(rest) = label.strip_prefix("Checking ")
        && let Some(detail) = rest.strip_suffix(" packages")
        && let Some((distro, manager)) = detail.split_once(": ")
    {
        return TextMessage::new("progress.stage.checkingWslDistro", fallback)
            .with_param("distro", distro)
            .with_param("manager", manager);
    }
    TextMessage::new("", fallback)
}

/// One environment diagnostic row sent to the webview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DoctorCheckView {
    /// Stable identifier.
    pub(crate) id: String,
    /// English label kept for compatibility.
    pub(crate) label: String,
    /// Keyed label translation.
    pub(crate) label_message: TextMessage,
    /// `ok`, `warn` or `fail`.
    pub(crate) status: String,
    /// English detail kept as fallback.
    pub(crate) detail: String,
    /// Keyed detail translation when the detail is an authored message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) detail_message: Option<TextMessage>,
}

/// Builds a localizable GUI row from one core doctor check.
pub(crate) fn doctor_check_view(check: &Check) -> DoctorCheckView {
    let label_message = TextMessage::new(&format!("doctor.check.{}", check.id), &check.label);
    let detail_message = doctor_detail_message(&check.id, &check.detail);
    DoctorCheckView {
        id: check.id.clone(),
        label: check.label.clone(),
        label_message,
        status: check.status.clone(),
        detail: check.detail.clone(),
        detail_message,
    }
}

/// Builds a keyed detail message for authored doctor details, leaving raw
/// command output as an untranslated fallback.
fn doctor_detail_message(id: &str, detail: &str) -> Option<TextMessage> {
    let fallback = detail.to_owned();
    if id == "github-token" {
        if detail.starts_with("not signed in;") {
            return Some(TextMessage::new("doctor.detail.notSignedIn", fallback));
        }
        if let Some(rest) = detail.strip_prefix("signed in as @")
            && let Some((login, tail)) = rest.split_once(" (")
            && let Some((source, quota)) = tail.split_once(')')
        {
            return Some(
                TextMessage::new("doctor.detail.signedIn", fallback)
                    .with_param("login", login)
                    .with_param("source", source)
                    .with_param("quota", quota),
            );
        }
        if let Some(rest) = detail.strip_prefix("token from ")
            && let Some((source, error)) = rest.split_once(" rejected: ")
        {
            return Some(
                TextMessage::new("doctor.detail.tokenRejected", fallback)
                    .with_param("source", source)
                    .with_param("error", error),
            );
        }
    }
    if detail == "command failed" {
        return Some(TextMessage::new("doctor.detail.commandFailed", fallback));
    }
    if id == "last-check" {
        if detail.starts_with("no check result has been recorded yet") {
            return Some(TextMessage::new("doctor.detail.noCheck", fallback));
        }
        if let Some(message) = last_check_message(detail) {
            return Some(message);
        }
    }
    if id == "scheduler" {
        if detail == "scheduler is not supported on this platform" {
            return Some(TextMessage::new(
                "doctor.detail.schedulerUnsupported",
                fallback,
            ));
        }
        if detail == "HOME is not set" {
            return Some(TextMessage::new(
                "doctor.detail.schedulerHomeUnset",
                fallback,
            ));
        }
        if let Some(task) = detail.strip_prefix("Task Scheduler: ") {
            return Some(
                TextMessage::new("doctor.detail.schedulerTask", fallback).with_param("task", task),
            );
        }
    }
    None
}

/// Parses the core last-check detail into a keyed message.
fn last_check_message(detail: &str) -> Option<TextMessage> {
    let rest = detail.strip_prefix("checked at ")?;
    let (at, tail) = rest.split_once(" (")?;
    let (counts, error) = if let Some((counts, error)) = tail.split_once(")); last error: ") {
        (counts, Some(error))
    } else {
        (tail.strip_suffix("))")?, None)
    };
    let mut parts = counts.split(", ");
    let updates = parts.next()?.split_whitespace().next()?;
    let leftovers = parts.next()?.split_whitespace().next()?;
    let errors = parts.next()?.split_whitespace().next()?;
    let fallback = detail.to_owned();
    if let Some(error) = error {
        return Some(
            TextMessage::new("doctor.detail.lastCheckWithError", fallback)
                .with_param("at", at)
                .with_param("updates", updates)
                .with_param("leftovers", leftovers)
                .with_param("errors", errors)
                .with_param("error", error),
        );
    }
    Some(
        TextMessage::new("doctor.detail.lastCheck", fallback)
            .with_param("at", at)
            .with_param("updates", updates)
            .with_param("leftovers", leftovers)
            .with_param("errors", errors),
    )
}

#[cfg(test)]
mod tests {
    use super::{doctor_detail_message, progress_message};

    #[test]
    fn maps_static_and_dynamic_progress_labels() {
        let scanning = progress_message("Scanning installed applications");
        assert_eq!(scanning.key, "progress.stage.scanInstalled");
        let dynamic = progress_message("Checking Ubuntu: apt packages");
        assert_eq!(dynamic.key, "progress.stage.checkingWslDistro");
        assert_eq!(
            dynamic.params.get("distro").map(String::as_str),
            Some("Ubuntu")
        );
        assert_eq!(
            dynamic.params.get("manager").map(String::as_str),
            Some("apt")
        );
        let distro = progress_message("Inspecting WSL2 distribution Arch");
        assert_eq!(
            distro.params.get("distro").map(String::as_str),
            Some("Arch")
        );
        let unknown = progress_message("Custom stage");
        assert_eq!(unknown.key, "");
        assert_eq!(unknown.fallback, "Custom stage");
    }

    #[test]
    fn parses_doctor_details() {
        let signed = doctor_detail_message(
            "github-token",
            "signed in as @octo (token); 4/5 API requests left",
        )
        .expect("message");
        assert_eq!(signed.key, "doctor.detail.signedIn");
        assert_eq!(signed.params.get("login").map(String::as_str), Some("octo"));

        let last = doctor_detail_message(
            "last-check",
            "checked at 1700 (2 update(s), 1 leftover(s), 0 error(s)); last error: boom",
        )
        .expect("message");
        assert_eq!(last.key, "doctor.detail.lastCheckWithError");
        assert_eq!(last.params.get("updates").map(String::as_str), Some("2"));
        assert_eq!(last.params.get("error").map(String::as_str), Some("boom"));

        let plain = doctor_detail_message(
            "last-check",
            "checked at 1700 (0 update(s), 0 leftover(s), 0 error(s))",
        )
        .expect("message");
        assert_eq!(plain.key, "doctor.detail.lastCheck");
        assert!(
            doctor_detail_message("cache", "/tmp/cache").is_none(),
            "raw paths stay untranslated"
        );
    }
}
