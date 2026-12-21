//! Installing a GitHub release asset inside a WSL2 distribution.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::AppRule;
use crate::ecosystems::command::shell_quote;
use crate::providers::ProviderError;
use crate::providers::process::split_args;

use super::exec::run_wsl_root_script;

/// Timeout for installing one downloaded asset inside a distribution.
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
            std::env::temp_dir().join(format!("chipacabra-wsl-{}-{stamp}", std::process::id()));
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

/// Installs a downloaded Linux asset inside `distro` as root.
pub(crate) fn install_asset(
    distro: &str,
    asset_name: &str,
    bytes: &[u8],
    rule: &AppRule,
) -> Result<(), ProviderError> {
    let payload = TempPayload::create(asset_name, bytes)?;
    let windows_path = payload.path.to_string_lossy().into_owned();
    let mut script = format!(
        "path=$(wslpath -u {} 2>/dev/null) || path=\n\
         [ -n \"$path\" ] && [ -f \"$path\" ] || exit 1\n",
        shell_quote(&windows_path)
    );
    let lower = asset_name.to_ascii_lowercase();
    let suffix = |value: &str| lower.strip_suffix(value).is_some();
    let extra_args = rule
        .silent_args
        .as_deref()
        .map_or_else(Vec::new, split_args);
    let quoted_args: Vec<String> = extra_args.iter().map(|arg| shell_quote(arg)).collect();
    let args = quoted_args.join(" ");
    if suffix(".deb") {
        script.push_str(
            "if command -v apt-get >/dev/null 2>&1; then\n\
             DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a apt-get install -y --no-install-recommends \"$path\"\n\
             else\n\
             dpkg -i \"$path\"\n\
             fi\n",
        );
    } else if suffix(".rpm") {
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
        let destination = archive_destination(rule);
        let _ = write!(
            script,
            "mkdir -p {destination}\n\
             tar -xf \"$path\" -C {destination}\n"
        );
    } else if suffix(".zip") {
        let destination = archive_destination(rule);
        let _ = write!(
            script,
            "mkdir -p {destination}\n\
             unzip -o \"$path\" -d {destination}\n"
        );
    } else if suffix(".sh") {
        let _ = writeln!(script, "sh \"$path\" {args}");
    } else {
        let slug = binary_slug(&rule.name);
        let _ = writeln!(
            script,
            "install -m 0755 \"$path\" {}",
            shell_quote(&format!("/usr/local/bin/{slug}"))
        );
    }
    let output = run_wsl_root_script(distro, &script, INSTALL_TIMEOUT)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(super::exec::failed("wsl install asset", &output))
    }
}

/// Destination directory for an archive asset.
fn archive_destination(rule: &AppRule) -> String {
    rule.silent_args
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| shell_quote("/usr/local"), shell_quote)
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
    use super::binary_slug;

    #[test]
    fn builds_safe_binary_names() {
        assert_eq!(binary_slug("My Tool!"), "my-tool");
        assert_eq!(binary_slug("  "), "app");
    }
}
