//! The `MacPorts` provider backed by `port outdated`.

#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use crate::model::{AppMeta, EntryId, InstallInfo, InstallSource, ReportedVersions};
use crate::model::{AppUpdate, InstalledApp};
#[cfg(target_os = "macos")]
use crate::providers::update_for_package;
use crate::providers::{Provider, ProviderCheck, ProviderError};
#[cfg(target_os = "macos")]
use crate::version::AppVersion;

/// Timeout for read-only queries.
#[cfg(target_os = "macos")]
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout for installing an upgrade after authorization.
#[cfg(target_os = "macos")]
const UPDATE_TIMEOUT: Duration = Duration::from_mins(20);

/// The `MacPorts` provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct MacPorts;

/// One outdated port.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Outdated {
    name: String,
    installed: String,
    available: String,
}

/// Parses `port outdated` lines (`name installed < available`).
#[cfg(any(target_os = "macos", test))]
fn parse_outdated(text: &str) -> Vec<Outdated> {
    let mut items = Vec::new();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() == 4 && tokens[2] == "<" {
            items.push(Outdated {
                name: tokens[0].to_owned(),
                installed: tokens[1].to_owned(),
                available: tokens[3].to_owned(),
            });
        }
    }
    items
}

/// Whether a port name is safe to embed in the elevated shell command.
#[cfg(any(target_os = "macos", test))]
fn valid_port_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '@' | '.' | '_' | '+' | '-')
        })
}

/// Builds the `AppleScript` that runs `port <action> <name>` as administrator.
#[cfg(any(target_os = "macos", test))]
fn action_applescript(port: &str, action: &str, name: &str) -> String {
    let command = format!(
        "PATH=/opt/local/bin:/usr/local/bin:/usr/bin:/bin:{} {action} {}",
        shell_quote(port),
        shell_quote(name)
    );
    let escaped = command.replace('\\', "\\\\").replace('"', "\\\"");
    format!("do shell script \"{escaped}\" with administrator privileges")
}

/// Builds the `AppleScript` that runs `port upgrade <name>` as administrator.
#[cfg(any(target_os = "macos", test))]
fn upgrade_applescript(port: &str, name: &str) -> String {
    action_applescript(port, "upgrade", name)
}

/// Builds the `AppleScript` that runs `port uninstall <name>` as administrator.
#[cfg(any(target_os = "macos", test))]
fn uninstall_applescript(port: &str, name: &str) -> String {
    action_applescript(port, "uninstall", name)
}

/// Path of the `port` binary on this machine.
#[cfg(target_os = "macos")]
fn port_binary() -> String {
    if std::path::Path::new("/opt/local/bin/port").exists() {
        "/opt/local/bin/port".to_owned()
    } else {
        "port".to_owned()
    }
}

/// One installed port parsed from `port installed`.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstalledPort {
    name: String,
    version: String,
}

/// Parses `port -q installed` output.
#[cfg(any(target_os = "macos", test))]
fn parse_installed(text: &str) -> Vec<InstalledPort> {
    let mut ports = Vec::new();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let name = tokens[0];
        let Some(version) = tokens[1].strip_prefix('@') else {
            continue;
        };
        if !valid_port_name(name) || version.is_empty() {
            continue;
        }
        ports.push(InstalledPort {
            name: name.to_owned(),
            version: version.to_owned(),
        });
    }
    ports
}

/// `MacPorts` ports installed on this machine.
pub fn installed_app_packages() -> Vec<InstalledApp> {
    #[cfg(target_os = "macos")]
    {
        let port = port_binary();
        let Ok(output) =
            crate::providers::process::run_command(&port, &["-q", "installed"], CHECK_TIMEOUT)
        else {
            return Vec::new();
        };
        let text = crate::text::decode_console(&output.stdout);
        parse_installed(&text)
            .into_iter()
            .map(|installed| InstalledApp {
                entry_id: EntryId::new(format!("macports:{}", installed.name.to_lowercase())),
                name: installed.name.clone(),
                publisher: None,
                version: Some(AppVersion::parse(&installed.version)),
                reported_versions: ReportedVersions {
                    installer: Some(installed.version),
                    executable: None,
                },
                source: InstallSource::PackageManager,
                install: InstallInfo {
                    location: None,
                    executable: None,
                    exe: None,
                },
                uninstall: None,
                meta: AppMeta {
                    macports_port: Some(installed.name),
                    ..AppMeta::default()
                },
            })
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// Removes one `MacPorts` port with administrator rights.
///
/// # Errors
/// Returns [`ProviderError`] when `port uninstall` fails or the name is invalid.
pub fn uninstall(package: &str) -> Result<(), ProviderError> {
    #[cfg(target_os = "macos")]
    {
        if !valid_port_name(package) {
            return Err(ProviderError::Unavailable(format!(
                "macports: invalid port name {package:?}"
            )));
        }
        let port = port_binary();
        let script = uninstall_applescript(&port, package);
        let output = crate::providers::process::run_command(
            "/usr/bin/osascript",
            &["-e", &script],
            UPDATE_TIMEOUT,
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(ProviderError::CommandFailed {
                program: "port uninstall".to_owned(),
                status: output.status.to_string(),
                stderr: crate::text::decode_console(&output.stderr)
                    .trim()
                    .to_owned(),
            })
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = package;
        Err(ProviderError::Unsupported)
    }
}

/// Quotes one shell word with single quotes.
#[cfg(any(target_os = "macos", test))]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

impl Provider for MacPorts {
    fn id(&self) -> &'static str {
        "macports"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        #[cfg(target_os = "macos")]
        {
            let port = port_binary();
            let Ok(output) =
                crate::providers::process::run_command(&port, &["-q", "outdated"], CHECK_TIMEOUT)
            else {
                return ProviderCheck::default();
            };
            let text = crate::text::decode_console(&output.stdout);
            let updates = parse_outdated(&text)
                .into_iter()
                .map(|item| {
                    update_for_package(
                        "macports",
                        &item.name,
                        Some(&item.installed),
                        &item.name,
                        &item.available,
                        apps,
                    )
                })
                .collect();
            ProviderCheck {
                updates,
                errors: Vec::new(),
                leftovers: Vec::new(),
                hints: std::collections::BTreeMap::new(),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = apps;
            ProviderCheck::default()
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        #[cfg(target_os = "macos")]
        {
            if !valid_port_name(&update.package) {
                return Err(ProviderError::Unavailable(format!(
                    "macports: invalid port name {}",
                    update.package
                )));
            }
            let port = port_binary();
            let script = upgrade_applescript(&port, &update.package);
            let output = crate::providers::process::run_command(
                "/usr/bin/osascript",
                &["-e", &script],
                UPDATE_TIMEOUT,
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(ProviderError::CommandFailed {
                    program: "port upgrade".to_owned(),
                    status: output.status.to_string(),
                    stderr: crate::text::decode_console(&output.stderr)
                        .trim()
                        .to_owned(),
                })
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = update;
            Err(ProviderError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_installed, parse_outdated, uninstall_applescript, upgrade_applescript,
        valid_port_name,
    };

    #[test]
    fn parses_port_outdated_output() {
        let text = "\
The following installed ports are outdated:
curl                           8.5.0_0 < 8.5.1_0
openssl3                       3.2.1_0 < 3.2.2_0
";
        let items = parse_outdated(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "curl");
        assert_eq!(items[0].installed, "8.5.0_0");
        assert_eq!(items[0].available, "8.5.1_0");
        assert_eq!(items[1].name, "openssl3");
    }

    #[test]
    fn builds_elevated_commands_safely() {
        let script = upgrade_applescript("/opt/local/bin/port", "curl");
        assert!(script.contains("/opt/local/bin/port' upgrade 'curl'"));
        assert!(script.contains("with administrator privileges"));
        let remove = uninstall_applescript("/opt/local/bin/port", "curl");
        assert!(remove.contains("/opt/local/bin/port' uninstall 'curl'"));
        assert!(valid_port_name("libcxx"));
        assert!(!valid_port_name("curl; rm -rf /"));
    }

    #[test]
    fn parses_installed_ports() {
        let text = "The following ports are currently installed:\n  curl @8.5.0_0 (active)\n  openssl3 @3.2.1_0 (active)\n";
        let ports = parse_installed(text);
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].name, "curl");
        assert_eq!(ports[0].version, "8.5.0_0");
    }
}
