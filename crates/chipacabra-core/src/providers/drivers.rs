//! Windows driver updates through the Windows Update Agent.
//!
//! Windows Update serves Microsoft Update Catalog driver packages. The agent
//! COM API is used through PowerShell so the crate needs no new `unsafe` code.
//! Installed driver versions come from `Win32_PnPSignedDriver` and are matched
//! by device name; updates whose offered version is not newer are skipped.
//! Titles without a version show `latest` with the driver release date.

mod removal;

pub use removal::{DriverRemovalOutcome, DriverRemovalPlan, plan_removal, remove};

use std::time::Duration;

use serde::Deserialize;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Timeout for querying Windows Update for driver updates.
const CHECK_TIMEOUT: Duration = Duration::from_secs(180);

/// Timeout for downloading and installing one driver.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// Provider for Windows Update driver updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct Drivers;

/// Raw update row emitted by the PowerShell query.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
struct DriverRow {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    publisher: String,
    #[serde(default)]
    hardware_id: String,
    #[serde(default)]
    ver_date: String,
    #[serde(default)]
    installed: Option<String>,
}

/// JSON envelope emitted by the query script.
#[derive(Debug, Default, Deserialize)]
struct DriverPayload {
    #[serde(default)]
    updates: Vec<DriverRow>,
}

/// PowerShell query against the Windows Update Agent.
const CHECK_SCRIPT: &str = r#"
$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$found = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$installed = @{}
try {
  Get-CimInstance Win32_PnPSignedDriver | ForEach-Object {
    if ($_.DeviceName) { $installed[[string]$_.DeviceName] = [string]$_.DriverVersion }
  }
} catch {}
$items = @()
foreach ($u in $found.Updates) {
  $model = ''
  try { $model = [string]$u.DriverModel } catch {}
  $publisher = ''
  try { $publisher = [string]$u.DriverProvider } catch {}
  $class = ''
  try { $class = [string]$u.DriverClass } catch {}
  $hardwareId = ''
  try { $hardwareId = [string]$u.DriverHardwareID } catch {}
  $verDate = ''
  try { $verDate = ([datetime]$u.DriverVerDate).ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture) } catch {}
  $inst = $null
  if ($model -and $installed.ContainsKey($model)) { $inst = $installed[$model] }
  $items += [pscustomobject]@{
    id = [string]$u.Identity.UpdateID
    title = [string]$u.Title
    model = $model
    publisher = $publisher
    hardware_id = $hardwareId
    ver_date = $verDate
    class = $class
    installed = $inst
  }
}
if ($items.Count -eq 0) {
  Write-Output '{"updates":[]}'
} else {
  Write-Output ([pscustomobject]@{ updates = @($items) } | ConvertTo-Json -Depth 5 -Compress)
}
"#;

impl Provider for Drivers {
    fn id(&self) -> &'static str {
        "drivers"
    }

    fn check(&self, _apps: &[InstalledApp]) -> ProviderCheck {
        let encoded = encode_utf16le(CHECK_SCRIPT.trim());
        let output = match run_command(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ],
            CHECK_TIMEOUT,
        ) {
            Ok(output) => output,
            Err(error) => return ProviderCheck::failed(error),
        };
        if !output.status.success() {
            let stderr = crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned();
            let detail = if stderr.is_empty() {
                crate::text::decode_console(&output.stdout)
                    .trim()
                    .to_owned()
            } else {
                stderr
            };
            return ProviderCheck::failed(ProviderError::CommandFailed {
                program: "Windows Update driver search".to_owned(),
                status: output.status.to_string(),
                stderr: detail,
            });
        }
        let text = crate::text::decode_console(&output.stdout);
        match parse_updates(&text) {
            Ok(mut updates) => {
                updates.sort_by(|left, right| {
                    left.package
                        .cmp(&right.package)
                        .then_with(|| left.app.name.cmp(&right.app.name))
                });
                ProviderCheck {
                    updates,
                    errors: Vec::new(),
                    leftovers: Vec::new(),
                    hints: std::collections::BTreeMap::new(),
                }
            }
            Err(reason) => ProviderCheck::failed(ProviderError::Unavailable(format!(
                "cannot parse Windows Update driver results: {reason}"
            ))),
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        if !valid_driver_id(&update.package) {
            return Err(ProviderError::Unavailable(format!(
                "invalid driver update id {:?}",
                update.package
            )));
        }
        let script = install_script(&update.package);
        crate::elevate::run_script(&script, INSTALL_TIMEOUT)
            .map(|_| ())
            .map_err(ProviderError::Unavailable)
    }
}

/// Builds the elevated install script for one driver update id.
fn install_script(id: &str) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$found = $searcher.Search("IsInstalled=0 and Type='Driver'")
$target = $null
foreach ($u in $found.Updates) {{
  if ([string]$u.Identity.UpdateID -eq '{id}') {{ $target = $u; break }}
}}
if ($null -eq $target) {{ throw 'driver update was not found; refresh the list' }}
$updates = New-Object -ComObject Microsoft.Update.UpdateColl
$updates.Add($target) | Out-Null
$downloader = $session.CreateUpdateDownloader()
$downloader.Updates = $updates
$download = $downloader.Download()
if ($download.ResultCode -ne 2) {{ throw "driver download failed with code $($download.ResultCode)" }}
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $updates
$install = $installer.Install()
if ($install.ResultCode -ne 2) {{ throw "driver install failed with code $($install.ResultCode)" }}
"#
    )
}

/// Parses the JSON payload and turns rows into updates.
fn parse_updates(text: &str) -> Result<Vec<AppUpdate>, String> {
    let payload: DriverPayload =
        serde_json::from_str(text.trim()).map_err(|error| error.to_string())?;
    Ok(payload
        .updates
        .into_iter()
        .filter_map(build_update)
        .collect())
}

/// Builds one update, skipping rows with an invalid id or an already-current
/// installed version.
fn build_update(row: DriverRow) -> Option<AppUpdate> {
    if !valid_driver_id(&row.id) || row.title.trim().is_empty() {
        return None;
    }
    let offered = version_from_title(&row.title);
    let available = offered.clone().unwrap_or_else(|| "latest".to_owned());
    let installed = row
        .installed
        .as_deref()
        .map(str::trim)
        .filter(|version| !version.is_empty());
    if let Some(installed_version) = installed
        && let Some(offered_version) = offered.as_deref()
        && AppVersion::parse(installed_version) >= AppVersion::parse(offered_version)
    {
        return None;
    }
    let hardware_id = row.hardware_id.trim();
    let released = row.ver_date.trim();
    let name = if row.model.trim().is_empty() {
        row.title.trim().to_owned()
    } else {
        row.model.trim().to_owned()
    };
    let app = InstalledApp {
        entry_id: EntryId::new(format!("driver:{}", row.id.to_ascii_lowercase())),
        name,
        publisher: (!row.publisher.trim().is_empty()).then(|| row.publisher.trim().to_owned()),
        version: installed.map(AppVersion::parse),
        reported_versions: ReportedVersions {
            installer: installed.map(str::to_owned),
            executable: None,
        },
        source: InstallSource::Driver,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    Some(AppUpdate {
        app,
        package: row.id,
        available,
        provider: "drivers".to_owned(),
        // The hardware id lets removal match the installed OEM package.
        source: (!hardware_id.is_empty()).then(|| hardware_id.to_owned()),
        current_released: None,
        available_released: looks_like_date(released).then(|| released.to_owned()),
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    })
}

/// Whether a string is a plain `YYYY-MM-DD` date.
fn looks_like_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

/// Extracts the driver version from a title such as `Intel ... (24.40.0.4)`.
fn version_from_title(title: &str) -> Option<String> {
    if let Some(open) = title.rfind('(')
        && let Some(close) = title[open + 1..].find(')')
    {
        let candidate = title[open + 1..open + 1 + close].trim();
        if looks_like_version(candidate) {
            return Some(candidate.to_owned());
        }
    }
    let last = title.split_whitespace().last()?;
    looks_like_version(last).then(|| last.to_owned())
}

/// Whether a string looks like a dotted numeric version.
fn looks_like_version(text: &str) -> bool {
    text.contains('.')
        && text.chars().any(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
}

/// Whether an update id is a plain GUID safe to embed in PowerShell.
pub(super) fn valid_driver_id(id: &str) -> bool {
    id.len() == 36
        && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        && id.chars().filter(|c| *c == '-').count() == 4
}

/// Encodes a script as UTF-16LE base64 for PowerShell `-EncodedCommand`.
fn encode_utf16le(text: &str) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::{
        DriverRow, build_update, install_script, parse_updates, valid_driver_id, version_from_title,
    };
    use crate::model::InstallSource;

    const SAMPLE: &str = r#"{"updates":[
      {"id":"d1199072-9923-44f8-b64c-1e175eb8cf7f","title":"Intel net Driver Update (24.40.0.4)","model":"Intel(R) Wi-Fi 6E AX210 160MHz","publisher":"Intel","class":"Networking","hardware_id":"pci\\ven_8086&dev_2725","ver_date":"2026-04-13","installed":"23.170.0.1"},
      {"id":"0754c93d-940b-4c96-b06d-9015ee2622eb","title":"Intel Corporation Display Driver Update (32.0.101.7085)","model":"Intel(R) UHD Graphics 770","publisher":"Intel Corporation","class":"Video","installed":"32.0.101.7088"},
      {"id":"bad","title":"Ignored","model":"","publisher":"","class":"","installed":null}
    ]}"#;

    #[test]
    fn parses_driver_updates_and_skips_older_offered_versions() {
        let updates = parse_updates(SAMPLE).expect("payload parses");
        assert_eq!(updates.len(), 1);
        let update = &updates[0];
        assert_eq!(update.provider, "drivers");
        assert_eq!(update.package, "d1199072-9923-44f8-b64c-1e175eb8cf7f");
        assert_eq!(update.app.name, "Intel(R) Wi-Fi 6E AX210 160MHz");
        assert_eq!(update.available, "24.40.0.4");
        assert_eq!(
            update.app.version.as_ref().map(ToString::to_string),
            Some("23.170.0.1".to_owned())
        );
        assert_eq!(update.app.source, InstallSource::Driver);
        assert_eq!(
            update.app.entry_id.as_str(),
            "driver:d1199072-9923-44f8-b64c-1e175eb8cf7f"
        );
        assert_eq!(update.source.as_deref(), Some("pci\\ven_8086&dev_2725"));
        assert_eq!(update.available_released.as_deref(), Some("2026-04-13"));
    }

    #[test]
    fn extracts_versions_and_validates_ids() {
        assert_eq!(
            version_from_title("Intel ... (24.40.0.4)").as_deref(),
            Some("24.40.0.4")
        );
        assert_eq!(version_from_title("Driver 1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(version_from_title("No version here"), None);
        assert!(valid_driver_id("d1199072-9923-44f8-b64c-1e175eb8cf7f"));
        assert!(!valid_driver_id(
            "d1199072-9923-44f8-b64c-1e175eb8cf7f'; calc"
        ));
        assert!(!valid_driver_id("not-a-guid"));
    }

    #[test]
    fn builds_fallback_name_when_model_is_missing() {
        let update = build_update(DriverRow {
            id: "d1199072-9923-44f8-b64c-1e175eb8cf7f".to_owned(),
            title: "Garmin - Bus Controllers and Ports, Other hardware - Garmin USB GPS".to_owned(),
            model: String::new(),
            publisher: "Garmin".to_owned(),
            hardware_id: "usb\\vid_091e&pid_0003".to_owned(),
            ver_date: "2012-04-19".to_owned(),
            installed: None,
        })
        .expect("update builds");
        assert_eq!(
            update.app.name,
            "Garmin - Bus Controllers and Ports, Other hardware - Garmin USB GPS"
        );
        assert_eq!(update.available, "latest");
        assert_eq!(update.available_released.as_deref(), Some("2012-04-19"));
        assert_eq!(update.source.as_deref(), Some("usb\\vid_091e&pid_0003"));
        assert!(update.app.version.is_none());
    }

    #[test]
    fn keeps_garmin_model_without_a_title_version_short() {
        let update = build_update(DriverRow {
            id: "2fba6339-e495-4335-8575-5e211ed4522b".to_owned(),
            title: "Garmin - Bus Controllers and Ports, Other hardware - Garmin USB GPS".to_owned(),
            model: "Garmin USB GPS".to_owned(),
            publisher: "Garmin".to_owned(),
            hardware_id: "usb\\vid_091e&pid_0003".to_owned(),
            ver_date: "2012-04-19".to_owned(),
            installed: None,
        })
        .expect("update builds");
        assert_eq!(update.app.name, "Garmin USB GPS");
        assert_eq!(update.available, "latest");
        assert!(!update.available.contains("Bus Controllers"));
    }

    #[test]
    fn install_script_embeds_the_update_id() {
        let script = install_script("d1199072-9923-44f8-b64c-1e175eb8cf7f");
        assert!(script.contains("d1199072-9923-44f8-b64c-1e175eb8cf7f"));
        assert!(script.contains("Microsoft.Update.Session"));
        assert!(script.contains("CreateUpdateInstaller"));
    }
}
