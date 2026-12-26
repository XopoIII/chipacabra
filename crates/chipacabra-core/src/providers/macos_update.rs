//! macOS operating-system updates through `/usr/sbin/softwareupdate`.
//!
//! `softwareupdate --list` is parsed in the C locale. Installation runs the
//! same tool through one `osascript` administrator prompt; the machine is
//! never restarted automatically.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::process::run;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Provider identifier stored in [`AppUpdate::provider`].
pub(crate) const PROVIDER_ID: &str = "macos-update";

/// Path of the macOS software update tool.
const SOFTWAREUPDATE: &str = "/usr/sbin/softwareupdate";

/// Timeout for listing available macOS updates.
const CHECK_TIMEOUT: Duration = Duration::from_secs(300);

/// Timeout for downloading and installing one macOS update.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(90);

/// Bundle metadata path of the installed Safari.
const SAFARI_INFO_PLIST: &str = "/Applications/Safari.app/Contents/Info.plist";

/// Provider for macOS system updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct MacOsUpdate;

/// One update block parsed from `softwareupdate --list`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RawUpdate {
    label: String,
    title: String,
    version: String,
    recommended: bool,
    restart: bool,
}

impl Provider for MacOsUpdate {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        let mut command = Command::new(SOFTWAREUPDATE);
        command.args(["--list"]).env("LC_ALL", "C");
        let output = match run(command, CHECK_TIMEOUT) {
            Ok(output) => output,
            Err(error) => return ProviderCheck::failed(error),
        };
        if !output.status.success() {
            return ProviderCheck::failed(ProviderError::CommandFailed {
                program: "softwareupdate --list".to_owned(),
                status: output.status.to_string(),
                stderr: crate::text::decode_console(&output.stderr)
                    .trim()
                    .to_owned(),
            });
        }
        let mut text = crate::text::decode_console(&output.stdout).into_owned();
        text.push('\n');
        text.push_str(&crate::text::decode_console(&output.stderr));
        let macos_current = current_macos_version();
        let safari_current = current_safari_version();
        let mut updates: Vec<AppUpdate> = parse_updates(&text)
            .into_iter()
            .filter_map(|raw| {
                let current =
                    current_version_for(&raw, macos_current.as_deref(), safari_current.as_deref());
                build_update(raw, current)
            })
            .collect();
        updates.sort_by(|left, right| {
            left.app
                .name
                .to_lowercase()
                .cmp(&right.app.name.to_lowercase())
                .then_with(|| left.package.cmp(&right.package))
        });
        ProviderCheck {
            updates,
            ..ProviderCheck::default()
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        if !valid_label(&update.package) {
            return Err(ProviderError::Unavailable(format!(
                "invalid macOS update label {:?}",
                update.package
            )));
        }
        let script = format!(
            "do shell script \"{SOFTWAREUPDATE} --install \" & quoted form of \"{}\" with administrator privileges",
            update.package
        );
        let mut command = Command::new("/usr/bin/osascript");
        command.args(["-e", &script]);
        let output = run(command, INSTALL_TIMEOUT)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(ProviderError::CommandFailed {
                program: "softwareupdate --install".to_owned(),
                status: output.status.to_string(),
                stderr: crate::text::decode_console(&output.stderr)
                    .trim()
                    .to_owned(),
            })
        }
    }
}

/// Parses blocks printed by `softwareupdate --list`.
fn parse_updates(text: &str) -> Vec<RawUpdate> {
    let mut updates = Vec::new();
    let mut current: Option<RawUpdate> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(label) = trimmed.strip_prefix("* Label:") {
            if let Some(previous) = current.take() {
                updates.push(previous);
            }
            current = Some(RawUpdate {
                label: label.trim().to_owned(),
                ..RawUpdate::default()
            });
        } else if let Some(detail) = trimmed.strip_prefix("Title:")
            && let Some(update) = current.as_mut()
        {
            fill_detail(update, detail.trim());
        }
    }
    if let Some(last) = current {
        updates.push(last);
    }
    updates
        .into_iter()
        .filter(|u| !u.label.is_empty())
        .collect()
}

/// Fills title, version and flags from one `Title:` detail line.
fn fill_detail(update: &mut RawUpdate, detail: &str) {
    let (title, rest) = detail
        .split_once(", Version:")
        .map_or((detail, ""), |(title, rest)| (title, rest));
    title
        .trim()
        .trim_end_matches(',')
        .trim()
        .clone_into(&mut update.title);
    rest.trim_start()
        .split(',')
        .next()
        .unwrap_or_default()
        .trim()
        .clone_into(&mut update.version);
    update.recommended = detail.contains("Recommended: YES");
    update.restart = detail
        .split("Action:")
        .nth(1)
        .is_some_and(|action| action.to_ascii_lowercase().contains("restart"));
}

/// Whether one parsed block describes the Safari update rather than macOS.
fn is_safari_update(raw: &RawUpdate) -> bool {
    raw.title.eq_ignore_ascii_case("Safari") || raw.label.to_ascii_lowercase().starts_with("safari")
}

/// Whether one parsed block is a macOS operating-system update.
fn is_macos_update(raw: &RawUpdate) -> bool {
    raw.title.to_ascii_lowercase().starts_with("macos")
        || raw.label.to_ascii_lowercase().starts_with("macos")
}

/// Picks the installed version that belongs to one update's product.
fn current_version_for<'a>(
    raw: &RawUpdate,
    macos: Option<&'a str>,
    safari: Option<&'a str>,
) -> Option<&'a str> {
    if is_safari_update(raw) {
        safari
    } else if is_macos_update(raw) {
        macos
    } else {
        None
    }
}

/// Version of the running macOS reported by `sw_vers`.
#[cfg(target_os = "macos")]
fn current_macos_version() -> Option<String> {
    super::macos_version().map(|version| version.as_str().to_owned())
}

/// Version of the running macOS; only available on macOS hosts.
#[cfg(not(target_os = "macos"))]
fn current_macos_version() -> Option<String> {
    None
}

/// Version of the installed Safari bundle.
fn current_safari_version() -> Option<String> {
    read_bundle_short_version(Path::new(SAFARI_INFO_PLIST))
}

/// Reads `CFBundleShortVersionString` from an application Info.plist.
fn read_bundle_short_version(path: &Path) -> Option<String> {
    let info = plist::Value::from_file(path).ok()?;
    let version = info
        .as_dictionary()?
        .get("CFBundleShortVersionString")?
        .as_string()?
        .trim();
    (!version.is_empty()).then(|| version.to_owned())
}

/// Builds one system update row from a parsed block.
fn build_update(raw: RawUpdate, current: Option<&str>) -> Option<AppUpdate> {
    if raw.label.is_empty() {
        return None;
    }
    let name = if raw.title.is_empty() {
        raw.label.clone()
    } else {
        raw.title.clone()
    };
    let available = if raw.version.is_empty() {
        "latest".to_owned()
    } else {
        raw.version.clone()
    };
    let current = current
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned);
    let app = InstalledApp {
        entry_id: EntryId::new(format!("macos-update:{}", raw.label.to_lowercase())),
        name,
        publisher: Some("Apple".to_owned()),
        version: current.as_deref().map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: current,
            executable: None,
        },
        source: InstallSource::SystemPackage,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    let mut notes = Vec::new();
    if raw.recommended {
        notes.push("Recommended");
    }
    if raw.restart {
        notes.push("Restart required");
    }
    Some(AppUpdate {
        app,
        package: raw.label,
        available,
        provider: PROVIDER_ID.to_owned(),
        source: raw.restart.then(|| "reboot".to_owned()),
        current_released: None,
        available_released: None,
        release_notes: (!notes.is_empty()).then(|| notes.join(" · ")),
        release_url: None,
        scope: Scope::Host,
    })
}

/// Whether `label` is safe to embed in the administrator shell script.
///
/// `softwareupdate --list` separates some product names with non-breaking
/// spaces (`macOS\u{a0}Tahoe\u{a0}26.7.5-25G450`), so U+00A0 must be accepted
/// alongside the ASCII punctuation Homebrew-style labels use.
fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 200
        && !label.starts_with('-')
        && label.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(
                    character,
                    ' ' | '\u{a0}' | '.' | '_' | '+' | '-' | '(' | ')' | ','
                )
        })
}

#[cfg(test)]
mod tests {
    use super::{
        PROVIDER_ID, build_update, current_version_for, is_macos_update, is_safari_update,
        parse_updates, read_bundle_short_version, valid_label,
    };
    use crate::model::UpdateOrigin;
    use std::path::Path;

    const SAMPLE: &str = r"Software Update found the following new or updated software:
* Label: macOS Sequoia 15.2-24C101
	Title: macOS Sequoia 15.2, Version: 15.2, Size: 13500000 KiB, Recommended: YES, Action: restart,
* Label: Command Line Tools for Xcode-16.2
	Title: Command Line Tools for Xcode, Version: 16.2, Size: 833715 KiB, Recommended: YES,
";

    /// Actual `softwareupdate --list` output with non-breaking spaces.
    const SAMPLE_WITH_NBSP: &str = "Software Update found the following new or updated software:
* Label: Safari27.3.1TahoeAuto-27.3.1
	Title: Safari, Version: 27.3.1, Size: 254666KiB, Recommended: YES,
* Label: macOS\u{a0}Tahoe\u{a0}26.7.5-25G450
	Title: macOS\u{a0}Tahoe\u{a0}26.7.5, Version: 26.7.5, Size: 3164810KiB, Recommended: YES, Action: restart,
* Label: macOS\u{a0}27.3.1-26C91
	Title: macOS\u{a0}27.3.1, Version: 27.3.1, Size: 11493406KiB, Recommended: YES, Action: restart,
";

    #[test]
    fn parses_softwareupdate_blocks() {
        let parsed = parse_updates(SAMPLE);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].label, "macOS Sequoia 15.2-24C101");
        assert_eq!(parsed[0].title, "macOS Sequoia 15.2");
        assert_eq!(parsed[0].version, "15.2");
        assert!(parsed[0].recommended);
        assert!(parsed[0].restart);
        assert_eq!(parsed[1].title, "Command Line Tools for Xcode");
        assert!(!parsed[1].restart);
        assert_eq!(
            current_version_for(&parsed[1], Some("15.1"), Some("26.6.2")),
            None
        );
    }

    #[test]
    fn builds_macos_update_with_current_version() {
        let parsed = parse_updates(SAMPLE);
        let updates: Vec<_> = parsed
            .into_iter()
            .filter_map(|raw| build_update(raw, Some("15.1")))
            .collect();
        assert_eq!(updates[0].provider, PROVIDER_ID);
        assert_eq!(updates[0].available, "15.2");
        assert_eq!(updates[0].source.as_deref(), Some("reboot"));
        assert_eq!(updates[0].origin(), UpdateOrigin::System);
        assert_eq!(
            updates[0].app.version.as_ref().map(ToString::to_string),
            Some("15.1".to_owned())
        );
        assert_eq!(
            updates[0].app.reported_versions.installer.as_deref(),
            Some("15.1")
        );
    }

    #[test]
    fn classifies_safari_and_macos_updates() {
        let parsed = parse_updates(SAMPLE_WITH_NBSP);
        let safari = &parsed[0];
        assert!(is_safari_update(safari));
        assert!(!is_safari_update(&parsed[1]));
        assert!(!is_safari_update(&parsed[2]));
        assert!(is_macos_update(&parsed[1]));
        assert!(is_macos_update(&parsed[2]));
        assert_eq!(
            current_version_for(safari, Some("26.6.2"), Some("26.6.2")),
            Some("26.6.2")
        );
        assert_eq!(
            current_version_for(&parsed[1], Some("26.6.2"), Some("26.6.2")),
            Some("26.6.2")
        );
    }

    #[test]
    fn accepts_softwareupdate_labels_with_non_breaking_spaces() {
        let parsed = parse_updates(SAMPLE_WITH_NBSP);
        assert_eq!(parsed.len(), 3);
        assert!(valid_label(&parsed[0].label));
        assert!(valid_label(&parsed[1].label));
        assert!(valid_label(&parsed[2].label));
        assert_eq!(parsed[1].label, "macOS\u{a0}Tahoe\u{a0}26.7.5-25G450");
        assert_eq!(parsed[1].version, "26.7.5");
        assert_eq!(parsed[2].version, "27.3.1");
        assert!(parsed[1].restart);
        assert!(parsed[2].restart);
    }

    #[test]
    fn builds_current_versions_for_macos_and_safari() {
        let parsed = parse_updates(SAMPLE_WITH_NBSP);
        let safari = build_update(parsed[0].clone(), Some("26.6.2")).expect("safari builds");
        assert_eq!(safari.app.name, "Safari");
        assert_eq!(
            safari.app.version.as_ref().map(ToString::to_string),
            Some("26.6.2".to_owned())
        );
        assert_eq!(
            safari.app.reported_versions.installer.as_deref(),
            Some("26.6.2")
        );
        let tahoe = build_update(parsed[1].clone(), Some("26.6.2")).expect("tahoe builds");
        assert_eq!(tahoe.app.name, "macOS\u{a0}Tahoe\u{a0}26.7.5");
        assert_eq!(
            tahoe.app.version.as_ref().map(ToString::to_string),
            Some("26.6.2".to_owned())
        );
        let missing = build_update(parsed[2].clone(), None).expect("missing builds");
        assert!(missing.app.version.is_none());
        assert!(missing.app.reported_versions.installer.is_none());
    }

    #[test]
    fn reads_safari_version_from_info_plist() {
        let path = std::env::temp_dir().join(format!(
            "chipacabra-safari-info-{}.plist",
            std::process::id()
        ));
        std::fs::write(
            &path,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleShortVersionString</key><string>26.6.2</string>
</dict></plist>"#,
        )
        .expect("plist writes");
        assert_eq!(
            read_bundle_short_version(Path::new(&path)),
            Some("26.6.2".to_owned())
        );
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            read_bundle_short_version(Path::new("/definitely/missing/Info.plist")),
            None
        );
    }

    #[test]
    fn rejects_unsafe_labels() {
        assert!(valid_label("macOS Sequoia 15.2-24C101"));
        assert!(valid_label("Command Line Tools for Xcode-16.2"));
        assert!(valid_label("macOS\u{a0}27.3.1-26C91"));
        assert!(!valid_label("-rf"));
        assert!(!valid_label("bad\"label"));
        assert!(!valid_label("bad;label"));
        assert!(!valid_label(""));
    }
}
