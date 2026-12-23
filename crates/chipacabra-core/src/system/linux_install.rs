//! Installing a verified GitHub release asset on a Linux system.
//!
//! Packages (`.deb`, `.rpm`) go through the distribution package manager with
//! administrator rights. User-level formats (`AppImage`, archives, `.sh`
//! installers, bare binaries) are installed without root into `~/.local`.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::AppRule;
use crate::ecosystems::command::shell_quote;
use crate::providers::ProviderError;
use crate::providers::process::split_args;

use super::Target;
use super::managers::failed;

/// Timeout for installing one downloaded asset.
const INSTALL_TIMEOUT: Duration = Duration::from_mins(15);

/// A downloaded asset in a temporary directory, removed on drop.
struct TempPayload {
    dir: PathBuf,
    path: PathBuf,
}

impl TempPayload {
    /// Writes the downloaded bytes into a unique temporary directory.
    fn create(name: &str, bytes: &[u8]) -> Result<Self, ProviderError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("chipacabra-asset-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|error| {
            ProviderError::Unavailable(format!("cannot create temp dir: {error}"))
        })?;
        let file_name = std::path::Path::new(name)
            .file_name()
            .map_or_else(|| "asset".into(), std::ffi::OsStr::to_os_string);
        let path = dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|error| {
            let _ = std::fs::remove_dir_all(&dir);
            ProviderError::Unavailable(format!("cannot write asset: {error}"))
        })?;
        Ok(Self { dir, path })
    }
}

impl Drop for TempPayload {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Installs a downloaded Linux asset on `target`.
pub(crate) fn install_asset(
    target: &Target,
    asset_name: &str,
    bytes: &[u8],
    rule: &AppRule,
) -> Result<(), ProviderError> {
    let payload = TempPayload::create(asset_name, bytes)?;
    let wsl = matches!(target, Target::Wsl { .. });
    let mut script = String::new();
    if wsl {
        let windows_path = payload.path.to_string_lossy().into_owned();
        let _ = writeln!(
            script,
            "path=$(wslpath -u {} 2>/dev/null) || path=\n\
             [ -n \"$path\" ] && [ -f \"$path\" ] || exit 1",
            shell_quote(&windows_path)
        );
    } else {
        let _ = writeln!(
            script,
            "path={}",
            shell_quote(&payload.path.to_string_lossy())
        );
    }
    let lower = asset_name.to_ascii_lowercase();
    let suffix = |value: &str| lower.strip_suffix(value).is_some();
    let extra_args = rule
        .silent_args
        .as_deref()
        .map_or_else(Vec::new, split_args);
    let quoted_args: Vec<String> = extra_args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted_args.join(" ");
    let mut needs_root = false;
    if suffix(".deb") {
        needs_root = true;
        script.push_str(
            "if command -v apt-get >/dev/null 2>&1; then\n\
             DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a apt-get install -y --no-install-recommends \"$path\"\n\
             else\n\
             dpkg -i \"$path\"\n\
             fi\n",
        );
    } else if suffix(".rpm") {
        needs_root = true;
        script.push_str(
            "if command -v dnf >/dev/null 2>&1; then\n\
             dnf install -y \"$path\"\n\
             elif command -v rpm >/dev/null 2>&1; then\n\
             rpm -Uvh \"$path\"\n\
             else\n\
             exit 1\n\
             fi\n",
        );
    } else if suffix(".tar.gz") || suffix(".tgz") || suffix(".tar.xz") {
        let destination = archive_destination(rule, wsl);
        let _ = write!(
            script,
            "mkdir -p {destination}\n\
             tar -xf \"$path\" -C {destination}\n"
        );
    } else if suffix(".zip") {
        let destination = archive_destination(rule, wsl);
        let _ = write!(
            script,
            "mkdir -p {destination}\n\
             unzip -o \"$path\" -d {destination}\n"
        );
    } else if suffix(".sh") {
        let _ = writeln!(script, "sh \"$path\" {args}");
    } else {
        let target_path = binary_destination(rule, wsl);
        let directory = binary_directory(wsl);
        let _ = writeln!(
            script,
            "mkdir -p {directory}\ninstall -m 0755 \"$path\" {target_path}"
        );
    }
    let as_root = needs_root || wsl;
    let output = super::exec::run_script(target, as_root, "sh", &script, INSTALL_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("install asset", &output))
    }
}

/// Destination directory for an archive asset.
fn archive_destination(rule: &AppRule, wsl: bool) -> String {
    if let Some(destination) = rule
        .silent_args
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return shell_quote(destination);
    }
    if wsl {
        "/usr/local".to_owned()
    } else {
        let slug = binary_slug(&rule.name);
        format!("\"$HOME/.local/opt/{slug}\"")
    }
}

/// Destination file for an `AppImage` or bare binary.
fn binary_destination(rule: &AppRule, wsl: bool) -> String {
    let slug = binary_slug(&rule.name);
    if wsl {
        shell_quote(&format!("/usr/local/bin/{slug}"))
    } else {
        format!("\"$HOME/.local/bin/{slug}\"")
    }
}

/// Destination directory for an `AppImage` or bare binary.
fn binary_directory(wsl: bool) -> String {
    if wsl {
        shell_quote("/usr/local/bin")
    } else {
        "\"$HOME/.local/bin\"".to_owned()
    }
}

/// Safe executable name derived from the rule's display name.
fn binary_slug(name: &str) -> String {
    let slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches(['-', '.']).to_owned();
    if slug.is_empty() {
        "app".to_owned()
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::{archive_destination, binary_destination, binary_directory, binary_slug};
    use crate::config::AppRule;

    fn rule(name: &str) -> AppRule {
        AppRule {
            name: name.to_owned(),
            provider: "github".to_owned(),
            id: "a/b".to_owned(),
            pin: None,
            asset: None,
            silent_args: None,
            sha256: None,
            skip: Vec::new(),
            auto: false,
            assets: std::collections::BTreeMap::new(),
            distro: None,
        }
    }

    #[test]
    fn builds_safe_binary_names() {
        assert_eq!(binary_slug("My Tool!"), "my-tool");
        assert_eq!(binary_slug("  "), "app");
    }

    #[test]
    fn installs_host_assets_into_user_local() {
        let rule = rule("My Tool");
        assert_eq!(
            binary_destination(&rule, false),
            "\"$HOME/.local/bin/my-tool\""
        );
        assert_eq!(binary_destination(&rule, true), "'/usr/local/bin/my-tool'");
        assert_eq!(
            archive_destination(&rule, false),
            "\"$HOME/.local/opt/my-tool\""
        );
        assert_eq!(archive_destination(&rule, true), "/usr/local");
        assert_eq!(binary_directory(false), "\"$HOME/.local/bin\"");
        assert_eq!(binary_directory(true), "'/usr/local/bin'");
    }
}
