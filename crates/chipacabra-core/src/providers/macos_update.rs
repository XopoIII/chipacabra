//! macOS operating-system updates through `/usr/sbin/softwareupdate`.
//!
//! `softwareupdate --list` is parsed in the C locale. Installation runs the
//! same tool through one `osascript` administrator prompt; the machine is
//! never restarted automatically.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    SOURCE_REBOOT_PENDING, SOURCE_REBOOT_REQUIRED, Scope,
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

/// Staged macOS update metadata written when an OS update is ready for reboot.
const STAGED_SYSTEM_VERSION_PLIST: &str =
    "/System/Volumes/Update/mnt1/System/Library/CoreServices/SystemVersion.plist";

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
        let staged = read_staged_macos_update(
            Path::new(STAGED_SYSTEM_VERSION_PLIST),
            macos_current.as_deref(),
        );
        let mut updates: Vec<AppUpdate> = parse_updates(&text)
            .into_iter()
            .filter_map(|raw| {
                let current =
                    current_version_for(&raw, macos_current.as_deref(), safari_current.as_deref());
                let pending_reboot = is_staged_match(&raw, staged.as_ref());
                build_update(raw, current, pending_reboot)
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
        if update.is_pending_reboot() {
            return Err(ProviderError::Unavailable(
                "update is already installed; restart your computer to finish".to_owned(),
            ));
        }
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

/// Staged macOS `(version, build)` prepared on the Update volume awaiting restart.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StagedMacOs {
    version: Option<String>,
    build: Option<String>,
}

/// Reads a staged macOS version/build when it differs from the running OS.
fn read_staged_macos_update(path: &Path, running_version: Option<&str>) -> Option<StagedMacOs> {
    let info = plist::Value::from_file(path).ok()?;
    let dict = info.as_dictionary()?;
    let version = dict
        .get("ProductVersion")
        .and_then(plist::Value::as_string)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let build = dict
        .get("ProductBuildVersion")
        .and_then(plist::Value::as_string)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if version.is_none() && build.is_none() {
        return None;
    }
    if running_version.is_some() && version.as_deref() == running_version {
        return None;
    }
    Some(StagedMacOs { version, build })
}

/// Whether `raw` matches the macOS update already staged for the next restart.
fn is_staged_match(raw: &RawUpdate, staged: Option<&StagedMacOs>) -> bool {
    let Some(staged) = staged else {
        return false;
    };
    if !is_macos_update(raw) {
        return false;
    }
    let build_matches = staged.build.as_deref().is_some_and(|build| {
        raw.label
            .rsplit('-')
            .next()
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(build))
    });
    let version_matches = staged
        .version
        .as_deref()
        .is_some_and(|version| !raw.version.is_empty() && raw.version == version);
    build_matches || version_matches
}

/// Builds one system update row from a parsed block.
fn build_update(raw: RawUpdate, current: Option<&str>, pending_reboot: bool) -> Option<AppUpdate> {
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
    if pending_reboot {
        notes.push("Installed — restart required to finish");
    } else {
        if raw.recommended {
            notes.push("Recommended");
        }
        if raw.restart {
            notes.push("Restart required");
        }
    }
    let source = if pending_reboot {
        Some(SOURCE_REBOOT_PENDING.to_owned())
    } else if raw.restart {
        Some(SOURCE_REBOOT_REQUIRED.to_owned())
    } else {
        None
    };
    Some(AppUpdate {
        app,
        package: raw.label,
        available,
        provider: PROVIDER_ID.to_owned(),
        source,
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
mod tests;
