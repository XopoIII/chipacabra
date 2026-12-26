//! Pure formatting and metadata helpers for the TUI.

use std::io::Write as _;

use chipacabra_core::model::AppUpdate;

use super::i18n::{Locale, t};

/// Semantic version bump severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VersionBump {
    /// Major version increment (`1.x` -> `2.x`).
    Major,
    /// Minor version increment (`1.2` -> `1.3`).
    Minor,
    /// Patch version increment (`1.2.3` -> `1.2.4`).
    Patch,
}

/// Terminal cell width of `text`, accounting for wide Unicode characters.
pub(super) fn display_width(text: &str) -> u16 {
    u16::try_from(ratatui::text::Span::raw(text).width()).unwrap_or(u16::MAX)
}

/// Strips build metadata after `+` for compact display in rows.
pub(super) fn display_version(raw: Option<&str>) -> String {
    let Some(raw) = raw.filter(|value| !value.trim().is_empty()) else {
        return "?".to_owned();
    };
    raw.split('+').next().unwrap_or(raw).trim().to_owned()
}

/// Parses leading numeric components (`major.minor.patch`) of a version string.
fn parse_numeric_parts(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

/// Detects whether an update is a major, minor or patch bump.
pub(super) fn version_bump(installed: Option<&str>, available: &str) -> Option<VersionBump> {
    let (old_maj, old_min, old_pat) = parse_numeric_parts(installed?)?;
    let (new_maj, new_min, new_pat) = parse_numeric_parts(available)?;
    if new_maj > old_maj {
        Some(VersionBump::Major)
    } else if new_maj == old_maj && new_min > old_min {
        Some(VersionBump::Minor)
    } else if new_maj == old_maj && new_min == old_min && new_pat > old_pat {
        Some(VersionBump::Patch)
    } else {
        None
    }
}

/// Builds a copyable CLI upgrade command for an update.
pub(super) fn cli_command_for_update(update: &AppUpdate) -> String {
    let pkg = &update.package;
    if pkg.contains(' ') {
        format!("cpc upgrade --id \"{pkg}\"")
    } else {
        format!("cpc upgrade --id {pkg}")
    }
}

/// Localization key for a provider display label, when it has a friendly name.
fn provider_label_key(provider: &str) -> Option<&'static str> {
    match provider {
        "windows-update" => Some("provider.windowsUpdate"),
        "macos-update" => Some("provider.macosUpdate"),
        "firmware" => Some("provider.firmware"),
        "flatpak-runtime" => Some("provider.flatpakRuntime"),
        _ => None,
    }
}

/// Formats an English provider display label including WSL distribution if present.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "English shorthand for callers without a locale")
)]
pub(super) fn provider_label(update: &AppUpdate) -> String {
    provider_label_localized(Locale::En, update)
}

/// Formats a localized provider display label including WSL distribution if present.
pub(super) fn provider_label_localized(locale: Locale, update: &AppUpdate) -> String {
    if let Some(distro) = update.scope.wsl_distro() {
        let manager = update.source.as_deref().unwrap_or(&update.provider);
        format!("wsl:{distro}/{manager}")
    } else {
        provider_label_key(&update.provider)
            .map_or_else(|| update.provider.clone(), |key| t(locale, key).to_owned())
    }
}

/// Builds a fixed-width text progress bar for downloaded bytes.
pub(super) fn progress_bar(downloaded: u64, total: Option<u64>) -> String {
    const WIDTH: usize = 30;
    let Some(total) = total.filter(|total| *total > 0) else {
        return String::new();
    };
    let scaled = downloaded.min(total).saturating_mul(WIDTH as u64) / total;
    let filled = usize::try_from(scaled).unwrap_or(WIDTH).min(WIDTH);
    format!("[{}{}]", "█".repeat(filled), "░".repeat(WIDTH - filled))
}

/// Formats a Unix timestamp (seconds) as `YYYY-MM-DD HH:MM` (UTC) without external crates.
pub(super) fn format_timestamp(unix_secs: u64) -> String {
    if unix_secs == 0 {
        return "-".to_owned();
    }
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// Converts days since 1970-01-01 to proleptic Gregorian `(year, month, day)`.
///
/// Algorithm by Howard Hinnant.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

/// Truncates a string to at most `max_chars` characters, adding an ellipsis when trimmed.
pub(super) fn truncate(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars == 1 {
        return "…".to_owned();
    }
    let prefix: String = text.chars().take(max_chars - 1).collect();
    format!("{prefix}…")
}

/// Formats elapsed seconds as `m:ss`.
pub(super) fn format_elapsed(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Copies text to the terminal clipboard using OSC 52 (works locally and over SSH).
pub(super) fn copy_osc52(text: &str) {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let mut stdout = std::io::stdout();
    let _ = write!(stdout, "\x1b]52;c;{encoded}\x07");
    let _ = stdout.flush();
}

/// Reveals a local file or directory in the OS file manager (best effort).
pub(super) fn reveal_path(path: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("empty path".to_owned());
    }
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .args(["-R", path])
        .status();
    #[cfg(windows)]
    let status = std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .status();
    #[cfg(not(any(target_os = "macos", windows)))]
    let status = std::process::Command::new("xdg-open").arg(path).status();

    match status {
        Ok(code) if code.success() => Ok(()),
        Ok(code) => Err(format!("file manager exited with {code}")),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        VersionBump, display_version, format_timestamp, progress_bar, provider_label,
        provider_label_localized, truncate, version_bump,
    };
    use crate::tui::i18n::Locale;
    use chipacabra_core::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };

    #[test]
    fn strips_build_metadata() {
        assert_eq!(display_version(Some("1.2.3+build.45")), "1.2.3");
        assert_eq!(display_version(None), "?");
    }

    #[test]
    fn detects_semver_bumps() {
        assert_eq!(
            version_bump(Some("1.2.3"), "2.0.0"),
            Some(VersionBump::Major)
        );
        assert_eq!(
            version_bump(Some("1.2.3"), "1.3.0"),
            Some(VersionBump::Minor)
        );
        assert_eq!(
            version_bump(Some("1.2.3"), "1.2.4"),
            Some(VersionBump::Patch)
        );
        assert_eq!(version_bump(Some("1.2.3"), "1.2.3"), None);
    }

    #[test]
    fn formats_unix_timestamps() {
        assert_eq!(format_timestamp(0), "-");
        assert_eq!(format_timestamp(1_700_000_000), "2023-11-14 22:13");
    }

    #[test]
    fn truncates_with_ellipsis() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello world", 5), "hell…");
    }

    fn labeled_update(provider: &str) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("test:label"),
                name: "Test".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::WindowsRegistry,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: "test".to_owned(),
            available: "2.0".to_owned(),
            provider: provider.to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    #[test]
    fn formats_provider_labels_for_system_providers() {
        assert_eq!(
            provider_label(&labeled_update("windows-update")),
            "Windows Update"
        );
        assert_eq!(
            provider_label(&labeled_update("macos-update")),
            "macOS Update"
        );
        assert_eq!(provider_label(&labeled_update("firmware")), "Firmware");
        assert_eq!(
            provider_label(&labeled_update("flatpak-runtime")),
            "Flatpak runtime"
        );
        assert_eq!(provider_label(&labeled_update("linux")), "linux");
        assert_eq!(provider_label(&labeled_update("drivers")), "drivers");
        assert_eq!(
            provider_label_localized(Locale::Ru, &labeled_update("firmware")),
            crate::tui::i18n::t(Locale::Ru, "provider.firmware")
        );
        assert_eq!(progress_bar(5, Some(10)).chars().count(), 32);
    }
}
