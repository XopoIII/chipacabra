//! Removing an installed driver package or hiding an uninstalled driver offer.
//!
//! Windows Update Agent cannot uninstall a driver update. When the device has
//! a third-party OEM driver package bound to it, the package is removed with
//! `pnputil /delete-driver ... /uninstall /force`. When the update is only an
//! offer for a device without such a package, the offer is hidden from Windows
//! Update so it stops appearing in checks.

use std::time::Duration;

use crate::model::AppUpdate;
use crate::providers::process::run_command;

use super::valid_driver_id;

/// Timeout for enumerating device driver packages.
const ENUM_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for removing one driver package or hiding one offer.
const REMOVE_TIMEOUT: Duration = Duration::from_mins(5);

/// What uninstalling a driver row will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverRemovalPlan {
    /// Bound third-party OEM package such as `oem18.inf`, when one exists.
    pub package: Option<String>,
    /// Command shown in the uninstall preview and operation log.
    pub command: String,
}

impl DriverRemovalPlan {
    /// Whether confirming hides the Windows Update offer instead of deleting
    /// an installed driver package.
    pub fn hides_offer(&self) -> bool {
        self.package.is_none()
    }
}

/// Result of carrying out a driver removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverRemovalOutcome {
    /// Command that ran, shown in the operation log.
    pub command: String,
    /// Non-fatal notes such as a required restart.
    pub warnings: Vec<String>,
}

/// Plans how to remove one offered Windows Update driver.
pub fn plan_removal(update: &AppUpdate) -> Result<DriverRemovalPlan, String> {
    if !valid_driver_id(&update.package) {
        return Err(format!("invalid driver update id {:?}", update.package));
    }
    let package = match update.source.as_deref() {
        Some(hardware_ids) => find_installed_package(hardware_ids)?,
        None => None,
    };
    let command = package.as_ref().map_or_else(
        || "Hide this driver offer in Windows Update".to_owned(),
        |package| format!("pnputil /delete-driver {package} /uninstall /force"),
    );
    Ok(DriverRemovalPlan { package, command })
}

/// Removes the installed driver package or hides the offered update.
pub fn remove(update: &AppUpdate) -> Result<DriverRemovalOutcome, String> {
    let plan = plan_removal(update)?;
    let mut warnings = Vec::new();
    if let Some(package) = &plan.package {
        let output = crate::elevate::run_script(&delete_script(package), REMOVE_TIMEOUT)?;
        if output.contains(REBOOT_MARKER) {
            warnings.push("A restart is required to finish removing the driver".to_owned());
        }
    } else {
        crate::elevate::run_script(&hide_script(&update.package), REMOVE_TIMEOUT)?;
    }
    Ok(DriverRemovalOutcome {
        command: plan.command,
        warnings,
    })
}

/// Marker emitted by the elevated script when Windows requests a restart.
const REBOOT_MARKER: &str = "CHIPACABRA_REBOOT_REQUIRED";

/// Finds an installed third-party OEM package bound to any hardware id.
fn find_installed_package(hardware_ids: &str) -> Result<Option<String>, String> {
    for hardware_id in hardware_ids
        .split(';')
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        let output = run_command(
            "pnputil.exe",
            &[
                "/enum-devices",
                "/deviceid",
                hardware_id,
                "/drivers",
                "/format",
                "xml",
            ],
            ENUM_TIMEOUT,
        )
        .map_err(|error| format!("cannot enumerate driver packages: {error}"))?;
        if !output.status.success() {
            continue;
        }
        let text = crate::text::decode_console(&output.stdout);
        if let Some(package) = parse_installed_package(&text)? {
            return Ok(Some(package));
        }
    }
    Ok(None)
}

/// Extracts a bound OEM driver package from `pnputil` XML output.
fn parse_installed_package(xml: &str) -> Result<Option<String>, String> {
    if !xml.contains("<Device") {
        return Ok(None);
    }
    let document = roxmltree::Document::parse(xml)
        .map_err(|error| format!("cannot parse pnputil output: {error}"))?;
    for device in document
        .descendants()
        .filter(|node| node.has_tag_name("Device"))
    {
        let Some(name) = device
            .children()
            .find(|node| node.has_tag_name("DriverName"))
            .and_then(|node| node.text())
            .map(str::trim)
        else {
            continue;
        };
        if valid_oem_package(name) {
            return Ok(Some(name.to_ascii_lowercase()));
        }
    }
    Ok(None)
}

/// Whether a published driver name is a third-party `oemNN.inf` package.
fn valid_oem_package(name: &str) -> bool {
    name.is_ascii()
        && name.len() >= 8
        && name.len() <= 24
        && name[..3].eq_ignore_ascii_case("oem")
        && name[name.len() - 4..].eq_ignore_ascii_case(".inf")
        && name[3..name.len() - 4]
            .chars()
            .all(|character| character.is_ascii_digit())
}

/// Elevated script that deletes one OEM driver package.
fn delete_script(package: &str) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
$output = & pnputil.exe /delete-driver '{package}' /uninstall /force 2>&1 | Out-String
$code = $LASTEXITCODE
if ($code -eq 3010) {{
  Write-Output '{REBOOT_MARKER}'
}} elseif ($code -ne 0) {{
  throw "pnputil exited with code $code: $($output.Trim())"
}}
Write-Output $output
"#
    )
}

/// Elevated script that hides one offered driver update in Windows Update.
fn hide_script(update_id: &str) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$found = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$target = $null
foreach ($u in $found.Updates) {{
  if ([string]$u.Identity.UpdateID -eq '{update_id}') {{ $target = $u; break }}
}}
if ($null -eq $target) {{ throw 'driver update was not found; refresh the list' }}
$target.IsHidden = $true
"#
    )
}

#[cfg(test)]
mod tests {
    use super::{
        DriverRemovalPlan, delete_script, hide_script, parse_installed_package, valid_oem_package,
    };
    use crate::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };

    const BOUND_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PnpUtil Version="10.0.26200">
    <Device InstanceId="PCI\VEN_8086&amp;DEV_2725">
        <DriverName>oem18.inf</DriverName>
        <ExtensionDriverNames>
            <DriverName>oem96.inf</DriverName>
        </ExtensionDriverNames>
    </Device>
</PnpUtil>"#;

    const EMPTY_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PnpUtil Version="10.0.26200">
    <Device InstanceId="USB\VID_091E&amp;PID_0003">
        <Status>Disconnected</Status>
    </Device>
</PnpUtil>"#;

    const INBOX_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PnpUtil Version="10.0.26200">
    <Device InstanceId="SWD\DRIVERENUM\VOICE">
        <DriverName>c_swcomponent.inf</DriverName>
    </Device>
</PnpUtil>"#;

    fn driver_update(source: Option<&str>) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("driver:2fba6339-e495-4335-8575-5e211ed4522b"),
                name: "Garmin USB GPS".to_owned(),
                publisher: Some("Garmin".to_owned()),
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::Driver,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: "2fba6339-e495-4335-8575-5e211ed4522b".to_owned(),
            available: "latest".to_owned(),
            provider: "drivers".to_owned(),
            source: source.map(str::to_owned),
            current_released: None,
            available_released: Some("2012-04-19".to_owned()),
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    #[test]
    fn finds_bound_oem_package_and_ignores_inbox_drivers() {
        assert_eq!(
            parse_installed_package(BOUND_XML).expect("parses"),
            Some("oem18.inf".to_owned())
        );
        assert_eq!(parse_installed_package(EMPTY_XML).expect("parses"), None);
        assert_eq!(parse_installed_package(INBOX_XML).expect("parses"), None);
        assert_eq!(
            parse_installed_package("<PnpUtil>No devices</PnpUtil>").expect("parses"),
            None
        );
    }

    #[test]
    fn validates_oem_names_and_rejects_injection() {
        assert!(valid_oem_package("oem0.inf"));
        assert!(valid_oem_package("OEM248.INF"));
        assert!(!valid_oem_package("oem.inf"));
        assert!(!valid_oem_package("oem18'.inf"));
        assert!(!valid_oem_package("netwtw6e.inf"));
        assert!(!valid_oem_package("../oem18.inf"));
    }

    #[test]
    fn plans_hiding_when_no_source_or_package_is_present() {
        let plan = super::plan_removal(&driver_update(None)).expect("plans");
        assert!(plan.hides_offer());
        assert_eq!(plan.package, None);
        assert_eq!(plan.command, "Hide this driver offer in Windows Update");
        let plan = DriverRemovalPlan {
            package: Some("oem18.inf".to_owned()),
            command: "pnputil /delete-driver oem18.inf /uninstall /force".to_owned(),
        };
        assert!(!plan.hides_offer());
    }

    #[test]
    fn rejects_invalid_update_ids() {
        let mut update = driver_update(None);
        update.package = "not-a-guid".to_owned();
        assert!(super::plan_removal(&update).is_err());
    }

    #[test]
    fn scripts_use_elevated_driver_commands() {
        let script = delete_script("oem18.inf");
        assert!(script.contains("pnputil.exe /delete-driver 'oem18.inf' /uninstall /force"));
        assert!(script.contains("3010"));
        let hide = hide_script("2fba6339-e495-4335-8575-5e211ed4522b");
        assert!(hide.contains("IsHidden = $true"));
        assert!(hide.contains("2fba6339-e495-4335-8575-5e211ed4522b"));
    }
}
