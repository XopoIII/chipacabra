//! Storing and resolving the GitHub access token.
//!
//! Tokens live in the OS keychain (macOS Keychain, Windows Credential
//! Manager) or a private file on other systems. Environment variables remain
//! supported as a fallback; secrets never enter the profile or sync files.

#[cfg(any(target_os = "macos", windows))]
use std::time::Duration;

#[cfg(any(target_os = "macos", windows))]
use crate::providers::process::run_command;

/// GitHub OAuth application client id override.
const CLIENT_ID_ENV: &str = "CHIPACABRA_GITHUB_CLIENT_ID";
/// Optional compile-time client id baked in at build time.
const DEFAULT_CLIENT_ID: &str = match option_env!("CHIPACABRA_GITHUB_CLIENT_ID") {
    Some(value) => value,
    None => "",
};
/// Keychain service / credential target name.
#[cfg(any(target_os = "macos", windows))]
const SERVICE: &str = "dev.chipacabra.github";
/// Keychain account / credential user name.
#[cfg(any(target_os = "macos", windows))]
const ACCOUNT: &str = "chipacabra";
/// Timeout for credential helper commands.
#[cfg(any(target_os = "macos", windows))]
const STORE_TIMEOUT: Duration = Duration::from_secs(10);

/// Human-readable name of the platform secret store.
pub fn storage_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Keychain"
    }
    #[cfg(windows)]
    {
        "Credential Manager"
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        "private file"
    }
}

/// GitHub OAuth app client id, if configured for Device Flow.
pub fn client_id() -> Option<String> {
    std::env::var(CLIENT_ID_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            (!DEFAULT_CLIENT_ID.trim().is_empty()).then(|| DEFAULT_CLIENT_ID.trim().to_owned())
        })
}

/// Resolves the token for API requests with the name of its source.
///
/// Stored credentials take precedence over environment variables.
pub fn resolve_token() -> Option<(String, &'static str)> {
    let stored = stored_token();
    let env = ["GITHUB_TOKEN", "GH_TOKEN"].into_iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
            .map(|token| (token, name))
    });
    select_token(stored, env)
}

/// Picks the stored token before an environment fallback.
fn select_token(
    stored: Option<String>,
    env: Option<(String, &'static str)>,
) -> Option<(String, &'static str)> {
    stored.map(|token| (token, storage_name())).or_else(|| {
        env.map(|(token, name)| {
            (
                token,
                if name == "GITHUB_TOKEN" {
                    "GITHUB_TOKEN"
                } else {
                    "GH_TOKEN"
                },
            )
        })
    })
}

/// Reads the stored token from the OS secret store.
pub fn stored_token() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        macos::read()
    }
    #[cfg(windows)]
    {
        windows_store::read()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        linux::read()
    }
}

/// Saves the token in the OS secret store, trimming whitespace.
///
/// # Errors
/// Returns a message when the store cannot be written.
pub fn store_token(token: &str) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("GitHub token is empty".to_owned());
    }
    #[cfg(target_os = "macos")]
    {
        macos::write(token)
    }
    #[cfg(windows)]
    {
        windows_store::write(token)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        linux::write(token)
    }
}

/// Removes the stored token from the OS secret store.
///
/// # Errors
/// Returns a message when the store cannot be updated.
pub fn clear_token() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::delete()
    }
    #[cfg(windows)]
    {
        windows_store::delete()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        linux::delete()
    }
}

/// Output check helper shared by platform stores.
#[cfg(any(target_os = "macos", windows))]
fn command_result(
    program: &str,
    args: &[&str],
    what: &str,
) -> Result<std::process::Output, String> {
    run_command(program, args, STORE_TIMEOUT).map_err(|error| format!("{what}: {error}"))
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{ACCOUNT, SERVICE, command_result};

    /// Reads the generic password from the login keychain.
    pub(super) fn read() -> Option<String> {
        let output = command_result(
            "security",
            &["find-generic-password", "-a", ACCOUNT, "-s", SERVICE, "-w"],
            "cannot read Keychain",
        )
        .ok()?;
        if !output.status.success() {
            return None;
        }
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!token.is_empty()).then_some(token)
    }

    /// Writes the generic password, replacing an existing item.
    pub(super) fn write(token: &str) -> Result<(), String> {
        let output = command_result(
            "security",
            &[
                "add-generic-password",
                "-U",
                "-a",
                ACCOUNT,
                "-s",
                SERVICE,
                "-w",
                token,
            ],
            "cannot write Keychain",
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "cannot write Keychain: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    /// Deletes the generic password; a missing item is already signed out.
    pub(super) fn delete() -> Result<(), String> {
        let output = command_result(
            "security",
            &["delete-generic-password", "-a", ACCOUNT, "-s", SERVICE],
            "cannot delete Keychain item",
        )?;
        if output.status.success()
            || String::from_utf8_lossy(&output.stderr).contains("could not be found")
        {
            Ok(())
        } else {
            Err(format!(
                "cannot delete Keychain item: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

#[cfg(windows)]
mod windows_store {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;

    use super::{ACCOUNT, SERVICE, command_result};

    /// Shared C# declarations for Windows Credential Manager operations.
    const DECLARATIONS: &str = r#"Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ChipCred {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct CREDENTIAL {
    public uint Flags; public uint Type; public string TargetName; public string Comment;
    public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
    public uint CredentialBlobSize; public IntPtr CredentialBlob; public uint Persist;
    public uint AttributeCount; public IntPtr Attributes; public string TargetAlias; public string UserName;
  }
  [DllImport("advapi32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern bool CredRead(string target, uint type, uint flags, out IntPtr credential);
  [DllImport("advapi32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern bool CredWrite(ref CREDENTIAL credential, uint flags);
  [DllImport("advapi32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern bool CredDelete(string target, uint type, uint flags);
  [DllImport("advapi32.dll", SetLastError=true)]
  public static extern void CredFree(IntPtr buffer);
}
"@
"#;

    /// Runs a PowerShell script, passing it encoded to avoid quoting issues.
    fn run_script(script: &str) -> Result<std::process::Output, String> {
        let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = BASE64.encode(utf16);
        command_result(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded],
            "cannot run PowerShell",
        )
    }

    /// Reads the generic credential and prints its blob as UTF-8.
    pub(super) fn read() -> Option<String> {
        let script = format!(
            "{DECLARATIONS}\n$ptr=[IntPtr]::Zero\nif ([ChipCred]::CredRead('{SERVICE}',1,0,[ref]$ptr)) {{\n  $cred=[Runtime.InteropServices.Marshal]::PtrToStructure($ptr,[type][ChipCred+CREDENTIAL])\n  $bytes=New-Object byte[] $cred.CredentialBlobSize\n  [Runtime.InteropServices.Marshal]::Copy($cred.CredentialBlob,$bytes,0,$bytes.Length)\n  [Console]::Out.Write([Text.Encoding]::UTF8.GetString($bytes))\n  [ChipCred]::CredFree($ptr)\n  exit 0\n}}\nexit 1\n"
        );
        let output = run_script(&script).ok()?;
        if !output.status.success() {
            return None;
        }
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!token.is_empty()).then_some(token)
    }

    /// Writes the generic credential with the token blob.
    pub(super) fn write(token: &str) -> Result<(), String> {
        let token_b64 = BASE64.encode(token.as_bytes());
        let script = format!(
            "{DECLARATIONS}\n$token=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{token_b64}'))\n$bytes=[Text.Encoding]::UTF8.GetBytes($token)\n$ptr=[Runtime.InteropServices.Marshal]::AllocHGlobal($bytes.Length)\ntry {{\n  [Runtime.InteropServices.Marshal]::Copy($bytes,0,$ptr,$bytes.Length)\n  $cred=New-Object 'ChipCred+CREDENTIAL'\n  $cred.Type=1\n  $cred.TargetName='{SERVICE}'\n  $cred.UserName='{ACCOUNT}'\n  $cred.CredentialBlobSize=$bytes.Length\n  $cred.CredentialBlob=$ptr\n  $cred.Persist=2\n  if (-not [ChipCred]::CredWrite([ref]$cred,0)) {{ Write-Error 'CredWrite failed'; exit 1 }}\n}} finally {{ [Runtime.InteropServices.Marshal]::FreeHGlobal($ptr) }}\n"
        );
        let output = run_script(&script)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "cannot write Credential Manager: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    /// Deletes the generic credential; a missing item is already signed out.
    pub(super) fn delete() -> Result<(), String> {
        let script = format!("{DECLARATIONS}\n[void][ChipCred]::CredDelete('{SERVICE}',1,0)\n");
        let output = run_script(&script)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "cannot delete Credential Manager item: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod linux {
    use std::path::PathBuf;

    fn token_path() -> PathBuf {
        crate::cache::cache_dir().join("github-token")
    }

    pub(super) fn read() -> Option<String> {
        let path = token_path();
        let token = std::fs::read_to_string(path).ok()?.trim().to_owned();
        (!token.is_empty()).then_some(token)
    }

    pub(super) fn write(token: &str) -> Result<(), String> {
        use std::os::unix::fs::PermissionsExt as _;

        let path = token_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        std::fs::write(&path, token)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("cannot restrict {}: {error}", path.display()))?;
        Ok(())
    }

    pub(super) fn delete() -> Result<(), String> {
        match std::fs::remove_file(token_path()) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("cannot remove GitHub token: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{select_token, storage_name};

    #[test]
    fn stored_token_wins_over_environment() {
        assert_eq!(
            select_token(
                Some("stored".to_owned()),
                Some(("env".to_owned(), "GITHUB_TOKEN")),
            ),
            Some(("stored".to_owned(), storage_name()))
        );
        assert_eq!(
            select_token(None, Some(("env".to_owned(), "GH_TOKEN"))),
            Some(("env".to_owned(), "GH_TOKEN"))
        );
        assert_eq!(select_token(None, None), None);
    }
}
