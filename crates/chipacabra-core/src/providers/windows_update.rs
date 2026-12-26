//! Windows operating-system updates through the Windows Update Agent.
//!
//! Only non-driver `Type='Software'` updates are offered; driver updates
//! belong to the `drivers` provider. Installation runs in one elevated
//! PowerShell helper, matching the driver update flow.

use std::time::Duration;

use serde::Deserialize;

use crate::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    SOURCE_REBOOT_PENDING, SOURCE_REBOOT_REQUIRED, Scope,
};
use crate::providers::process::run_command;
use crate::providers::{Provider, ProviderCheck, ProviderError};

/// Provider identifier stored in [`AppUpdate::provider`].
pub(crate) const PROVIDER_ID: &str = "windows-update";

/// Timeout for querying Windows Update.
const CHECK_TIMEOUT: Duration = Duration::from_secs(240);

/// Timeout for downloading and installing one update.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(45);

/// Provider for Windows operating-system updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsUpdate;

/// Raw update row emitted by the PowerShell query.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
struct UpdateRow {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    kb: String,
    #[serde(default)]
    categories: String,
    #[serde(default)]
    reboot: bool,
    #[serde(default)]
    reboot_pending: bool,
    #[serde(default)]
    released: String,
    #[serde(default)]
    browse_only: bool,
}

/// JSON envelope emitted by the query script.
#[derive(Debug, Default, Deserialize)]
struct UpdatePayload {
    #[serde(default)]
    updates: Vec<UpdateRow>,
}

/// PowerShell query for visible, non-driver Windows updates.
const CHECK_SCRIPT: &str = r#"
$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$found = $searcher.Search("IsInstalled=0 and IsHidden=0 and Type='Software'")
$items = @()
foreach ($u in $found.Updates) {
  $kb = @()
  try { foreach ($k in $u.KBArticleIDs) { $kb += [string]$k } } catch {}
  $categories = @()
  try { foreach ($c in $u.Categories) { $categories += [string]$c.Name } } catch {}
  $released = ''
  try { $released = ([datetime]$u.LastDeploymentChangeTime).ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture) } catch {}
  $rebootBehavior = 0
  try { $rebootBehavior = [int]$u.InstallationBehavior.RebootBehavior } catch {}
  $items += [pscustomobject]@{
    id = [string]$u.Identity.UpdateID
    title = [string]$u.Title
    kb = ($kb -join ',')
    categories = ($categories -join ';')
    size = [int64]$u.MaxDownloadSize
    reboot = ($rebootBehavior -eq 1 -or $rebootBehavior -eq 2)
    reboot_pending = [bool]$u.RebootRequired
    released = $released
    browse_only = [bool]$u.BrowseOnly
  }
}
if ($items.Count -eq 0) {
  Write-Output '{"updates":[]}'
} else {
  Write-Output ([pscustomobject]@{ updates = @($items) } | ConvertTo-Json -Depth 5 -Compress)
}
"#;

impl Provider for WindowsUpdate {
    fn id(&self) -> &'static str {
        PROVIDER_ID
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
                program: "Windows Update search".to_owned(),
                status: output.status.to_string(),
                stderr: detail,
            });
        }
        let text = crate::text::decode_console(&output.stdout);
        match parse_updates(&text) {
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
                "cannot parse Windows Update results: {reason}"
            ))),
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        if update.is_pending_reboot() {
            return Err(ProviderError::Unavailable(
                "update is already installed; restart your computer to finish".to_owned(),
            ));
        }
        if !valid_update_id(&update.package) {
            return Err(ProviderError::Unavailable(format!(
                "invalid Windows update id {:?}",
                update.package
            )));
        }
        let script = install_script(&update.package);
        crate::elevate::run_script(&script, INSTALL_TIMEOUT)
            .map(|_| ())
            .map_err(ProviderError::Unavailable)
    }
}

/// Whether `id` is a Windows Update GUID.
fn valid_update_id(id: &str) -> bool {
    id.len() == 36
        && id.chars().enumerate().all(|(index, character)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                character == '-'
            } else {
                character.is_ascii_hexdigit()
            }
        })
}

/// Builds the elevated install script for one Windows Update id.
fn install_script(id: &str) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$found = $searcher.Search("IsInstalled=0 and Type='Software'")
$target = $null
foreach ($u in $found.Updates) {{
  if ([string]$u.Identity.UpdateID -eq '{id}') {{ $target = $u; break }}
}}
if ($null -eq $target) {{ throw 'Windows update was not found; refresh the list' }}
if (-not $target.EulaAccepted) {{ $target.AcceptEula() }}
$updates = New-Object -ComObject Microsoft.Update.UpdateColl
$updates.Add($target) | Out-Null
$downloader = $session.CreateUpdateDownloader()
$downloader.Updates = $updates
$download = $downloader.Download()
if ($download.ResultCode -ne 2) {{ throw "update download failed with code $($download.ResultCode)" }}
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $updates
$install = $installer.Install()
if ($install.ResultCode -ne 2) {{ throw "update install failed with code $($install.ResultCode)" }}
"#
    )
}

/// Parses the JSON payload and turns rows into updates.
fn parse_updates(text: &str) -> Result<Vec<AppUpdate>, String> {
    let payload: UpdatePayload =
        serde_json::from_str(text.trim()).map_err(|error| error.to_string())?;
    Ok(payload
        .updates
        .into_iter()
        .filter_map(build_update)
        .collect())
}

/// Builds one system update, skipping preview/browse-only rows.
fn build_update(row: UpdateRow) -> Option<AppUpdate> {
    if !valid_update_id(&row.id) || row.title.trim().is_empty() || row.browse_only {
        return None;
    }
    let kb = row.kb.trim();
    let available = if kb.is_empty() {
        "latest".to_owned()
    } else if kb.to_ascii_lowercase().starts_with("kb") {
        kb.to_owned()
    } else {
        format!("KB{kb}")
    };
    let categories = row.categories.trim();
    let release_notes = (!categories.is_empty()).then(|| format!("Categories: {categories}"));
    let app = InstalledApp {
        entry_id: EntryId::new(format!("windows-update:{}", row.id.to_ascii_lowercase())),
        name: row.title.trim().to_owned(),
        publisher: Some("Microsoft Windows Update".to_owned()),
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::SystemPackage,
        install: InstallInfo::default(),
        uninstall: None,
        meta: AppMeta::default(),
    };
    let released = row.released.trim();
    let source = if row.reboot_pending {
        Some(SOURCE_REBOOT_PENDING.to_owned())
    } else if row.reboot {
        Some(SOURCE_REBOOT_REQUIRED.to_owned())
    } else {
        None
    };
    Some(AppUpdate {
        app,
        package: row.id,
        available,
        provider: PROVIDER_ID.to_owned(),
        source,
        current_released: None,
        available_released: looks_like_date(released).then(|| released.to_owned()),
        release_notes,
        release_url: None,
        scope: Scope::Host,
    })
}

/// Whether `value` looks like an ISO date.
fn looks_like_date(value: &str) -> bool {
    value.len() == 10
        && value.as_bytes().get(4) == Some(&b'-')
        && value.as_bytes().get(7) == Some(&b'-')
        && value
            .chars()
            .enumerate()
            .all(|(index, character)| matches!(index, 4 | 7) || character.is_ascii_digit())
}

/// Encodes a script as base64 UTF-16LE for `powershell -EncodedCommand`.
fn encode_utf16le(text: &str) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::{PROVIDER_ID, build_update, parse_updates, valid_update_id};
    use crate::model::UpdateOrigin;

    const ID: &str = "12345678-1234-1234-1234-1234567890ab";

    #[test]
    fn parses_and_filters_windows_updates() {
        let text = format!(
            r#"{{"updates":[{{"id":"{ID}","title":"2026-12 Cumulative Update for Windows 11","kb":"5041234","categories":"Security Updates;Critical Updates","size":123456,"reboot":true,"released":"2026-12-10","browse_only":false}},{{"id":"{ID}","title":"Staged Security Update","kb":"5049999","reboot":true,"reboot_pending":true,"browse_only":false}},{{"id":"{ID}","title":"Preview update","kb":"5040000","browse_only":true}}]}}"#
        );
        let updates = parse_updates(&text).expect("parses");
        assert_eq!(updates.len(), 2);
        let update = &updates[0];
        assert_eq!(update.provider, PROVIDER_ID);
        assert_eq!(update.available, "KB5041234");
        assert_eq!(update.app.name, "2026-12 Cumulative Update for Windows 11");
        assert_eq!(update.source.as_deref(), Some("reboot"));
        assert!(update.requires_restart());
        assert_eq!(update.origin(), UpdateOrigin::System);
        assert!(updates[1].is_pending_reboot());
        assert!(
            update
                .release_notes
                .as_deref()
                .is_some_and(|n| n.contains("Security"))
        );
    }

    #[test]
    fn validates_update_ids_and_empty_payload() {
        assert!(valid_update_id(ID));
        assert!(!valid_update_id("not-a-guid"));
        assert!(!valid_update_id("../12345678-1234-1234-1234-1234567890ab"));
        assert!(
            parse_updates(r#"{"updates":[]}"#)
                .expect("empty")
                .is_empty()
        );
        assert!(
            build_update(super::UpdateRow {
                id: "bad".to_owned(),
                title: "x".to_owned(),
                kb: String::new(),
                categories: String::new(),
                reboot: false,
                reboot_pending: false,
                released: String::new(),
                browse_only: false,
            })
            .is_none()
        );
    }
}
