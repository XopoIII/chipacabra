//! Linux firmware updates through `fwupdmgr` (fwupd).
//!
//! `fwupdmgr get-updates --json` lists devices with available firmware
//! releases. Installing runs `fwupdmgr update -y` as root through the shared
//! Linux privilege helper (`sudo` or `pkexec`).

#[cfg(target_os = "linux")]
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    SOURCE_REBOOT_PENDING, SOURCE_REBOOT_REQUIRED, Scope,
};
#[cfg(target_os = "linux")]
use crate::providers::process::run;
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Provider identifier stored in [`AppUpdate::provider`].
pub(crate) const PROVIDER_ID: &str = "firmware";

/// Timeout for querying fwupd for available updates.
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for refreshing metadata and installing one firmware update.
#[cfg(target_os = "linux")]
const INSTALL_TIMEOUT: Duration = Duration::from_mins(30);

/// Provider for Linux firmware updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct Firmware;

/// JSON payload printed by `fwupdmgr get-updates --json`.
#[derive(Debug, Default, Deserialize)]
struct FwupdPayload {
    #[serde(default, alias = "Devices")]
    devices: Vec<FwupdDevice>,
}

/// One device reported by fwupd.
#[derive(Debug, Default, Deserialize)]
struct FwupdDevice {
    #[serde(default, alias = "DeviceId", alias = "deviceId")]
    device_id: String,
    #[serde(default, alias = "Name")]
    name: String,
    #[serde(default, alias = "Version")]
    version: String,
    #[serde(default, alias = "Flags")]
    flags: Vec<String>,
    #[serde(default, alias = "UpdateState")]
    update_state: Option<u32>,
    #[serde(default, alias = "Releases")]
    releases: Vec<FwupdRelease>,
}

/// One firmware release offered for a device.
#[derive(Debug, Default, Deserialize)]
struct FwupdRelease {
    #[serde(default, alias = "Version")]
    version: String,
    #[serde(default, alias = "Description")]
    description: String,
}

impl Provider for Firmware {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        let output = match run_command(
            "fwupdmgr",
            &["get-updates", "--json", "--no-unreported-check"],
            CHECK_TIMEOUT,
        ) {
            Ok(output) => output,
            Err(error) => return missing_is_empty(error),
        };
        let stdout = crate::text::decode_console(&output.stdout);
        let stderr = crate::text::decode_console(&output.stderr);
        if !output.status.success() {
            let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
            if combined.contains("no updates") || combined.contains("nothing to do") {
                return ProviderCheck::default();
            }
            return ProviderCheck::failed(ProviderError::CommandFailed {
                program: "fwupdmgr get-updates".to_owned(),
                status: output.status.to_string(),
                stderr: stderr.trim().to_owned(),
            });
        }
        let json = match stdout.find('{') {
            Some(index) => &stdout[index..],
            None => return ProviderCheck::default(),
        };
        match parse_updates(json) {
            Ok(mut updates) => {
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
            Err(reason) => ProviderCheck::failed(ProviderError::Unavailable(format!(
                "cannot parse fwupd updates: {reason}"
            ))),
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        if update.is_pending_reboot() {
            return Err(ProviderError::Unavailable(
                "firmware update is already staged; restart your computer to finish".to_owned(),
            ));
        }
        if !valid_device_id(&update.package) {
            return Err(ProviderError::Unavailable(format!(
                "invalid firmware device id {:?}",
                update.package
            )));
        }
        #[cfg(target_os = "linux")]
        {
            let mut refresh = Command::new("fwupdmgr");
            refresh.args(["refresh", "--force"]).env("LC_ALL", "C");
            let _ = run(refresh, CHECK_TIMEOUT);
            let output = crate::linux_privilege::run_root(
                "fwupdmgr",
                &["update", "-y", "--no-reboot-check", &update.package],
                &[],
                INSTALL_TIMEOUT,
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "fwupdmgr update".to_owned(),
                    status: output.status.to_string(),
                    stderr: crate::text::decode_console(&output.stderr)
                        .trim()
                        .to_owned(),
                })
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(ProviderError::Unsupported)
        }
    }
}

/// Treats a missing `fwupdmgr` binary as "nothing to update".
fn missing_is_empty(error: ProviderError) -> ProviderCheck {
    match error {
        ProviderError::Unavailable(_) => ProviderCheck::default(),
        other => ProviderCheck::failed(other),
    }
}

/// Parses the fwupd JSON payload into firmware update rows.
fn parse_updates(text: &str) -> Result<Vec<AppUpdate>, String> {
    let payload: FwupdPayload =
        serde_json::from_str(text.trim()).map_err(|error| error.to_string())?;
    Ok(payload
        .devices
        .into_iter()
        .filter_map(build_update)
        .collect())
}

/// Builds one firmware update row from a device and its first release.
fn build_update(device: FwupdDevice) -> Option<AppUpdate> {
    let device_id = device.device_id.trim();
    if !valid_device_id(device_id) {
        return None;
    }
    let release = device
        .releases
        .into_iter()
        .find(|release| !release.version.trim().is_empty())?;
    let installed = device.version.trim();
    let name = if device.name.trim().is_empty() {
        device_id.to_owned()
    } else {
        device.name.trim().to_owned()
    };
    let app = InstalledApp {
        entry_id: EntryId::new(format!("firmware:{}", device_id.to_ascii_lowercase())),
        name,
        publisher: Some("fwupd".to_owned()),
        version: (!installed.is_empty()).then(|| crate::version::AppVersion::parse(installed)),
        reported_versions: ReportedVersions {
            installer: (!installed.is_empty()).then(|| installed.to_owned()),
            executable: None,
        },
        source: InstallSource::SystemPackage,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    let notes = release.description.trim();
    let pending_reboot = device.update_state == Some(3)
        || device
            .flags
            .iter()
            .any(|flag| flag.eq_ignore_ascii_case("needs-reboot"));
    let needs_restart = device
        .flags
        .iter()
        .any(|flag| flag.eq_ignore_ascii_case("needs-activation"));
    let source = if pending_reboot {
        Some(SOURCE_REBOOT_PENDING.to_owned())
    } else if needs_restart {
        Some(SOURCE_REBOOT_REQUIRED.to_owned())
    } else {
        None
    };
    Some(AppUpdate {
        app,
        package: device_id.to_owned(),
        available: release.version.trim().to_owned(),
        provider: PROVIDER_ID.to_owned(),
        source,
        current_released: None,
        available_released: None,
        release_notes: (!notes.is_empty()).then(|| notes.to_owned()),
        release_url: None,
        scope: Scope::Host,
    })
}

/// Whether `id` is safe to pass to `fwupdmgr`.
fn valid_device_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
        })
}

#[cfg(test)]
mod tests {
    use super::{PROVIDER_ID, parse_updates, valid_device_id};
    use crate::model::UpdateOrigin;

    #[test]
    fn parses_fwupd_json_updates() {
        let text = r#"{
            "Devices": [
                {
                    "DeviceId": "1234abcd-5678",
                    "Name": "ThinkPad Firmware",
                    "Version": "1.0",
                    "Releases": [{"Version": "1.2", "Description": "Fixes battery reporting"}]
                },
                {
                    "DeviceId": "5678efgh-1234",
                    "Name": "BIOS Staged",
                    "Version": "2.0",
                    "Flags": ["needs-reboot"],
                    "Releases": [{"Version": "2.1", "Description": "Security patch"}]
                },
                {
                    "DeviceId": "no-releases",
                    "Name": "Up to date device",
                    "Version": "2.0",
                    "Releases": []
                }
            ]
        }"#;
        let updates = parse_updates(text).expect("parses");
        assert_eq!(updates.len(), 2);
        let update = &updates[0];
        assert_eq!(update.provider, PROVIDER_ID);
        assert_eq!(update.package, "1234abcd-5678");
        assert_eq!(update.available, "1.2");
        assert_eq!(
            update
                .app
                .version
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("1.0")
        );
        assert_eq!(update.origin(), UpdateOrigin::System);
        assert!(!update.is_pending_reboot());
        assert!(updates[1].is_pending_reboot());
    }

    #[test]
    fn validates_device_ids() {
        assert!(valid_device_id("1234abcd-5678"));
        assert!(!valid_device_id("-bad"));
        assert!(!valid_device_id("bad id"));
        assert!(!valid_device_id(""));
    }
}
