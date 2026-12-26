//! macOS operating-system updates through `/usr/sbin/softwareupdate`.
//!
//! `softwareupdate --list` is parsed in the C locale. Installation runs the
//! same tool through one `osascript` administrator prompt; the machine is
//! never restarted automatically.

use std::process::Command;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::process::run;
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Provider identifier stored in [`AppUpdate::provider`].
pub(crate) const PROVIDER_ID: &str = "macos-update";

/// Path of the macOS software update tool.
const SOFTWAREUPDATE: &str = "/usr/sbin/softwareupdate";

/// Timeout for listing available macOS updates.
const CHECK_TIMEOUT: Duration = Duration::from_secs(300);

/// Timeout for downloading and installing one macOS update.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(90);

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
        let mut updates: Vec<AppUpdate> = parse_updates(&text)
            .into_iter()
            .filter_map(build_update)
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

/// Builds one system update row from a parsed block.
fn build_update(raw: RawUpdate) -> Option<AppUpdate> {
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
    let app = InstalledApp {
        entry_id: EntryId::new(format!("macos-update:{}", raw.label.to_lowercase())),
        name,
        publisher: Some("Apple".to_owned()),
        version: None,
        reported_versions: ReportedVersions::default(),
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
fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 200
        && !label.starts_with('-')
        && label.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, ' ' | '.' | '_' | '+' | '-' | '(' | ')' | ',')
        })
}

#[cfg(test)]
mod tests {
    use super::{PROVIDER_ID, build_update, parse_updates, valid_label};
    use crate::model::UpdateOrigin;

    const SAMPLE: &str = r"Software Update found the following new or updated software:
* Label: macOS Sequoia 15.2-24C101
	Title: macOS Sequoia 15.2, Version: 15.2, Size: 13500000 KiB, Recommended: YES, Action: restart,
* Label: Command Line Tools for Xcode-16.2
	Title: Command Line Tools for Xcode, Version: 16.2, Size: 833715 KiB, Recommended: YES,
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
        let updates: Vec<_> = parsed.into_iter().filter_map(build_update).collect();
        assert_eq!(updates[0].provider, PROVIDER_ID);
        assert_eq!(updates[0].available, "15.2");
        assert_eq!(updates[0].source.as_deref(), Some("reboot"));
        assert_eq!(updates[0].origin(), UpdateOrigin::System);
    }

    #[test]
    fn rejects_unsafe_labels() {
        assert!(valid_label("macOS Sequoia 15.2-24C101"));
        assert!(valid_label("Command Line Tools for Xcode-16.2"));
        assert!(!valid_label("-rf"));
        assert!(!valid_label("bad\"label"));
        assert!(!valid_label("bad;label"));
        assert!(!valid_label(""));
    }
}
