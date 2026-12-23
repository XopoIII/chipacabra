//! Update-age policy, automatic-install limits and calendar helpers.
//!
//! A profile may opt into a release cooldown and manual major upgrades. These
//! limits apply only to unattended (`auto = true`) installs; manual commands
//! always let the user choose.

use serde::{Deserialize, Serialize};

use crate::model::AppUpdate;

/// Automatic update policy from the `[policy]` profile table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Policy {
    /// Days a release must age before an automatic install offers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_cooldown_days: Option<u32>,
    /// Whether `auto = true` may install a new major version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_major_upgrades: Option<bool>,
    /// Enables opt-in OSV advisory lookup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_advisories: Option<bool>,
}

impl Policy {
    /// Whether every policy option is unset (legacy behaviour).
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.auto_cooldown_days.is_none()
            && self.auto_major_upgrades.is_none()
            && self.security_advisories.is_none()
    }
}

/// Extra per-update metadata from providers (Sparkle appcast and advisories).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateHints {
    /// Whether the vendor marks this update as critical.
    #[serde(default)]
    pub critical: bool,
    /// Optional Sparkle threshold: critical only below this installed version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_below: Option<String>,
    /// Lowest installed version allowed to auto-upgrade (Sparkle field).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum_auto_version: Option<String>,
    /// Sparkle phased rollout interval in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phased_rollout_interval_secs: Option<u64>,
    /// Installed release has an advisory fixed by the offered version.
    #[serde(default)]
    pub security_fix: bool,
    /// Offered version introduces a known advisory compared with installed.
    #[serde(default)]
    pub security_introduced: bool,
}

impl UpdateHints {
    /// Whether any hint is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.critical
            && self.critical_below.is_none()
            && self.minimum_auto_version.is_none()
            && self.phased_rollout_interval_secs.is_none()
            && !self.security_fix
            && !self.security_introduced
    }
}

/// Whether `policy` lets an automatic run install `update` with optional hints.
///
/// `today_days` is days since the Unix epoch (UTC).
#[must_use]
pub fn allows_auto(
    policy: &Policy,
    update: &AppUpdate,
    hints: Option<&UpdateHints>,
    today_days: i64,
) -> bool {
    let hints = hints.cloned().unwrap_or_default();
    let critical = is_critical(update, &hints);
    let security_override = hints.security_fix && !hints.security_introduced;
    if let Some(minimum) = hints.minimum_auto_version.as_deref()
        && let Some(installed) = update.app.version.as_ref()
        && installed < &crate::version::AppVersion::parse(minimum)
    {
        return false;
    }
    if !critical
        && !security_override
        && let Some(days) = policy.auto_cooldown_days
        && days > 0
        && let Some(released) = update
            .available_released
            .as_deref()
            .and_then(parse_date_days)
    {
        let age = today_days.saturating_sub(released);
        if age < i64::from(days) {
            return false;
        }
    }
    let installed_major = update
        .app
        .version
        .as_ref()
        .and_then(|version| leading_major(version.as_str()));
    let available_major = leading_major(&update.available);
    if !critical
        && policy.auto_major_upgrades == Some(false)
        && let (Some(installed), Some(available)) = (installed_major, available_major)
        && available > installed
    {
        return false;
    }
    if !critical
        && let Some(interval) = hints.phased_rollout_interval_secs
        && let Some(released) = update
            .available_released
            .as_deref()
            .and_then(parse_date_days)
    {
        let capped = interval.min(30 * 86_400);
        let delay_days = i64::try_from(capped.div_ceil(86_400).saturating_mul(6)).unwrap_or(30);
        if today_days < released.saturating_add(delay_days) {
            return false;
        }
    }
    true
}

/// Whether the vendor hint marks this update critical for the installed app.
fn is_critical(update: &AppUpdate, hints: &UpdateHints) -> bool {
    if !hints.critical {
        return false;
    }
    let Some(threshold) = hints.critical_below.as_deref() else {
        return true;
    };
    update
        .app
        .version
        .as_ref()
        .is_none_or(|installed| installed < &crate::version::AppVersion::parse(threshold))
}

/// Extracts the leading numeric major component from a version string.
pub(crate) fn leading_major(version: &str) -> Option<u64> {
    let trimmed = version.trim();
    let trimmed = trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed);
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Days since 1970-01-01 UTC.
#[must_use]
pub fn today_days() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs() / 86_400).unwrap_or(0)
        })
}

/// Parses a strict `YYYY-MM-DD` date into days since the Unix epoch.
#[must_use]
pub fn parse_date_days(value: &str) -> Option<i64> {
    let bytes = value.trim().as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = value.get(0..4)?.parse().ok()?;
    let month: u32 = value.get(5..7)?.parse().ok()?;
    let day: u32 = value.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

/// Number of days in a Gregorian month.
fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Civil date to days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month = i64::from(month);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Days since 1970-01-01 to civil `(year, month, day)`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + i64::from(month <= 2),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// Parses a Sparkle `pubDate` (`E, dd MMM yyyy HH:mm:ss Z`) to `YYYY-MM-DD` UTC.
#[must_use]
pub fn parse_rfc2822_date(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let day: u32 = parts[1].parse().ok()?;
    let month = match parts[2].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[3].parse().ok()?;
    let mut time = parts[4].split(':');
    let hour: i64 = time.next()?.parse().ok()?;
    let minute: i64 = time.next()?.parse().ok()?;
    let second: i64 = time.next()?.parse().ok()?;
    let offset_seconds = parts
        .get(5)
        .and_then(|zone| parse_zone_offset(zone))
        .unwrap_or(0);
    let days = days_from_civil(year, month, day);
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + minute * 60 + second)?
        .checked_sub(offset_seconds)?;
    let utc_days = seconds.div_euclid(86_400);
    let (utc_year, utc_month, utc_day) = civil_from_days(utc_days);
    Some(format!("{utc_year:04}-{utc_month:02}-{utc_day:02}"))
}

/// Parses `+HHMM`, `-HHMM`, `Z` or named UTC zones.
fn parse_zone_offset(zone: &str) -> Option<i64> {
    if zone.eq_ignore_ascii_case("z")
        || zone.eq_ignore_ascii_case("utc")
        || zone.eq_ignore_ascii_case("gmt")
    {
        return Some(0);
    }
    let bytes = zone.as_bytes();
    if bytes.len() != 5 || !matches!(bytes[0], b'+' | b'-') {
        return None;
    }
    let hours: i64 = zone.get(1..3)?.parse().ok()?;
    let minutes: i64 = zone.get(3..5)?.parse().ok()?;
    let sign = if bytes[0] == b'-' { -1 } else { 1 };
    Some(sign * (hours * 3600 + minutes * 60))
}

#[cfg(test)]
mod tests {
    use super::{
        Policy, UpdateHints, allows_auto, leading_major, parse_date_days, parse_rfc2822_date,
    };
    use crate::model::{
        AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
    };
    use crate::version::AppVersion;

    fn update(installed: &str, available: &str, released: Option<&str>) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("a"),
                name: "App".to_owned(),
                publisher: None,
                version: Some(AppVersion::parse(installed)),
                reported_versions: ReportedVersions::default(),
                source: InstallSource::PackageManager,
                install: InstallInfo::default(),
                uninstall: None,
                meta: crate::model::AppMeta::default(),
            },
            package: "owner/repo".to_owned(),
            available: available.to_owned(),
            provider: "github".to_owned(),
            source: None,
            current_released: None,
            available_released: released.map(str::to_owned),
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    #[test]
    fn dates_and_major_versions_parse_strictly() {
        assert_eq!(parse_date_days("1970-01-01"), Some(0));
        assert_eq!(parse_date_days("2024-02-29"), Some(19_782));
        assert_eq!(parse_date_days("2023-02-29"), None);
        assert_eq!(parse_date_days("2026-13-01"), None);
        assert_eq!(
            parse_rfc2822_date("Mon, 05 Oct 2015 19:20:11 +0000").as_deref(),
            Some("2015-10-05")
        );
        assert_eq!(
            parse_rfc2822_date("Mon, 05 Oct 2015 23:30:00 -0200").as_deref(),
            Some("2015-10-06")
        );
        assert_eq!(parse_rfc2822_date("bad"), None);
        assert_eq!(leading_major("v2.3.4"), Some(2));
        assert_eq!(leading_major("2026.1"), Some(2026));
        assert_eq!(leading_major("beta"), None);
    }

    #[test]
    fn cooldown_policy_holds_fresh_but_not_old_or_security_or_critical() {
        let policy = Policy {
            auto_cooldown_days: Some(7),
            ..Policy::default()
        };
        let today = parse_date_days("2026-06-10").expect("date");
        let fresh = update("1.0", "1.1", Some("2026-06-08"));
        assert!(!allows_auto(&policy, &fresh, None, today));
        let old = update("1.0", "1.1", Some("2026-06-01"));
        assert!(allows_auto(&policy, &old, None, today));
        let unknown = update("1.0", "1.1", None);
        assert!(allows_auto(&policy, &unknown, None, today));
        let security = UpdateHints {
            security_fix: true,
            ..UpdateHints::default()
        };
        assert!(allows_auto(&policy, &fresh, Some(&security), today));
        let introduced = UpdateHints {
            security_fix: true,
            security_introduced: true,
            ..UpdateHints::default()
        };
        assert!(!allows_auto(&policy, &fresh, Some(&introduced), today));
        let critical = UpdateHints {
            critical: true,
            ..UpdateHints::default()
        };
        assert!(allows_auto(&policy, &fresh, Some(&critical), today));
    }

    #[test]
    fn major_policy_and_sparkle_hints_are_respected() {
        let policy = Policy {
            auto_major_upgrades: Some(false),
            ..Policy::default()
        };
        let today = parse_date_days("2026-06-10").expect("date");
        assert!(!allows_auto(
            &policy,
            &update("1.2", "2.0", None),
            None,
            today
        ));
        assert!(allows_auto(
            &policy,
            &update("1.2", "1.9", None),
            None,
            today
        ));
        let minimum = UpdateHints {
            minimum_auto_version: Some("1.0".to_owned()),
            ..UpdateHints::default()
        };
        assert!(!allows_auto(
            &Policy::default(),
            &update("0.9", "1.1", None),
            Some(&minimum),
            today
        ));
        let phased = UpdateHints {
            phased_rollout_interval_secs: Some(86_400),
            ..UpdateHints::default()
        };
        let release = update("1.0", "1.1", Some("2026-06-09"));
        assert!(!allows_auto(
            &Policy::default(),
            &release,
            Some(&phased),
            today
        ));
        let old_release = update("1.0", "1.1", Some("2026-06-01"));
        assert!(allows_auto(
            &Policy::default(),
            &old_release,
            Some(&phased),
            today
        ));
        let critical_below = UpdateHints {
            critical: true,
            critical_below: Some("2.0".to_owned()),
            ..UpdateHints::default()
        };
        let cooldown = Policy {
            auto_cooldown_days: Some(7),
            ..Policy::default()
        };
        let below = update("1.5", "2.1", Some("2026-06-09"));
        assert!(allows_auto(&cooldown, &below, Some(&critical_below), today));
        let above = update("2.5", "2.6", Some("2026-06-09"));
        assert!(!allows_auto(
            &cooldown,
            &above,
            Some(&critical_below),
            today
        ));
    }
}
