//! Runs and repairs `mas update` for one Mac App Store application.
//!
//! `mas` 7.0.0 downloads the package through App Store services, but on recent
//! macOS versions `storedownloadd`'s install step fails with
//! `PKInstallErrorDomain` 201 and `mas` can wait forever instead of falling
//! back to `/usr/sbin/installer`. The embedded shell script watches the App
//! Store download folder, keeps the downloaded pkg and receipt, stops a hung
//! `mas`, installs the pkg as root and restores the receipt.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::privilege::run_admin_command;
use crate::providers::ProviderError;
use crate::providers::process::run_command;
use crate::version::AppVersion;

/// Outer safety timeout for the privileged script.
pub(super) const TIMEOUT: Duration = Duration::from_mins(30);

/// Script embedded from `install.sh`.
pub(super) const SCRIPT: &str = include_str!("install.sh");

/// Everything the App Store install script needs for one application.
#[derive(Debug)]
pub(super) struct Request<'a> {
    /// App Store ADAM id of the update.
    pub(super) adam_id: u64,
    /// Path to the `mas` executable.
    pub(super) mas: &'a str,
    /// Path to the installed `.app` bundle.
    pub(super) bundle: &'a Path,
    /// Version the store offers, used to verify the result.
    pub(super) available: &'a str,
    /// Uid of the logged-in user.
    pub(super) uid: &'a str,
    /// Gid of the logged-in user.
    pub(super) gid: &'a str,
    /// Name of the logged-in user.
    pub(super) user: &'a str,
    /// Home directory of the logged-in user.
    pub(super) home: &'a str,
}

/// Installs one update with an administrator prompt and verifies its version.
pub(super) fn run(request: &Request<'_>) -> Result<(), ProviderError> {
    if !request.bundle.is_dir() {
        return Err(ProviderError::Unavailable(format!(
            "appstore {}: application bundle not found at {}",
            request.adam_id,
            request.bundle.display()
        )));
    }
    let bundle = request.bundle.to_str().ok_or_else(|| {
        ProviderError::Unavailable("appstore: bundle path is not UTF-8".to_owned())
    })?;
    let download_root = download_root()?;
    let download_text = download_root.to_str().ok_or_else(|| {
        ProviderError::Unavailable("appstore: download path is not UTF-8".to_owned())
    })?;
    let script = ScriptFile::create()?;
    let script_text = script.path.to_str().ok_or_else(|| {
        ProviderError::Unavailable("appstore: script path is not UTF-8".to_owned())
    })?;
    let id = request.adam_id.to_string();
    let command = [
        "/bin/sh",
        script_text,
        &id,
        bundle,
        download_text,
        request.mas,
        request.uid,
        request.gid,
        request.user,
        request.home,
    ]
    .map(shell_quote)
    .join(" ");
    let output = run_admin_command(&command, TIMEOUT)?;
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: "appstore update".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        });
    }
    verify_installed_version(request.bundle, request.available)
}

/// A temporary script file removed on drop.
#[derive(Debug)]
struct ScriptFile {
    /// Path of the executable shell script.
    path: PathBuf,
}

impl ScriptFile {
    /// Writes the embedded script to a private temporary file.
    fn create() -> Result<Self, ProviderError> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "chipacabra-appstore-{}-{nonce}.sh",
            std::process::id()
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).mode(0o700);
        let mut file = options.open(&path).map_err(|error| {
            ProviderError::Unavailable(format!("cannot create install script: {error}"))
        })?;
        file.write_all(SCRIPT.as_bytes()).map_err(|error| {
            ProviderError::Unavailable(format!("cannot write install script: {error}"))
        })?;
        Ok(Self { path })
    }
}

impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Directory where App Store services place downloaded packages.
pub(super) fn download_root() -> Result<PathBuf, ProviderError> {
    let temp = user_temp_dir();
    temp.parent()
        .map(|parent| parent.join("C").join("com.apple.appstore"))
        .ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "appstore: cannot derive the download directory from {}",
                temp.display()
            ))
        })
}

/// The logged-in user's temporary directory as reported by `getconf`.
fn user_temp_dir() -> PathBuf {
    if let Ok(output) = run_command(
        "/usr/bin/getconf",
        &["DARWIN_USER_TEMP_DIR"],
        Duration::from_secs(5),
    ) && output.status.success()
    {
        let text = crate::text::decode_console(&output.stdout)
            .trim()
            .to_owned();
        if !text.is_empty() {
            return PathBuf::from(text);
        }
    }
    std::env::temp_dir()
}

/// Ensures the installed bundle now reports at least `available`.
pub(super) fn verify_installed_version(
    bundle: &Path,
    available: &str,
) -> Result<(), ProviderError> {
    let info = bundle.join("Contents").join("Info.plist");
    let value = plist::Value::from_file(&info).map_err(|error| ProviderError::CommandFailed {
        program: "appstore update".to_owned(),
        status: "verification failed".to_owned(),
        stderr: format!("cannot read {}: {error}", info.display()),
    })?;
    let installed = value
        .as_dictionary()
        .and_then(|dictionary| {
            dictionary
                .get("CFBundleShortVersionString")
                .or_else(|| dictionary.get("CFBundleVersion"))
        })
        .and_then(plist::Value::as_string)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned);
    let Some(installed) = installed else {
        return Err(ProviderError::CommandFailed {
            program: "appstore update".to_owned(),
            status: "verification failed".to_owned(),
            stderr: format!("{} has no version in {}", bundle.display(), info.display()),
        });
    };
    let actual = AppVersion::parse(&installed);
    let expected = AppVersion::parse(available);
    if actual < expected {
        return Err(ProviderError::CommandFailed {
            program: "appstore update".to_owned(),
            status: "verification failed".to_owned(),
            stderr: format!(
                "{} is still version {installed}; expected {available}",
                bundle.display()
            ),
        });
    }
    Ok(())
}

/// Quotes a string for a POSIX shell command line.
pub(super) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::{SCRIPT, download_root, shell_quote, verify_installed_version};
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    #[test]
    fn quotes_shell_arguments_with_spaces_and_quotes() {
        assert_eq!(
            shell_quote("/Applications/My App.app"),
            "'/Applications/My App.app'"
        );
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn derives_the_app_store_download_directory() {
        let temp = std::env::temp_dir();
        let expected = temp
            .parent()
            .expect("temp dir has a parent")
            .join("C")
            .join("com.apple.appstore");
        assert_eq!(download_root().expect("download root"), expected);
    }

    #[test]
    fn verifies_the_installed_bundle_version() {
        let root = PathBuf::from(format!(
            "{}/chipacabra-version-test-{}",
            std::env::temp_dir().display(),
            std::process::id()
        ));
        let bundle = root.join("Example.app");
        let contents = bundle.join("Contents");
        fs::create_dir_all(&contents).expect("bundle dirs create");
        fs::write(
            contents.join("Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleShortVersionString</key><string>2026.11.0</string>
</dict></plist>"#,
        )
        .expect("plist writes");

        assert!(verify_installed_version(&bundle, "2026.11.0").is_ok());
        assert!(verify_installed_version(&bundle, "2026.10.4").is_ok());
        assert!(verify_installed_version(&bundle, "2026.12.0").is_err());

        fs::remove_dir_all(root).expect("test dir cleans up");
    }

    #[test]
    fn captures_the_newest_complete_package_and_relinks_it() {
        let root = PathBuf::from(format!(
            "{}/chipacabra-appstore-capture-{}",
            std::env::temp_dir().display(),
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let downloads = root.join("downloads");
        fs::create_dir_all(&downloads).expect("download dir creates");
        let start = SCRIPT
            .find("file_signature() {")
            .expect("capture helpers start");
        let end = SCRIPT
            .find("# --- end capture helpers ---")
            .expect("capture helpers end");
        let helpers = &SCRIPT[start..end];
        let script = format!(
            r#"set -eu
{helpers}
dir="$1"
printf old > "$dir/a.pkg"
touch -t 202601010000 "$dir/a.pkg"
printf newer > "$dir/b.pkg"
touch -t 202601020000 "$dir/b.pkg"
[ "$(latest_pkg "$dir")" = "$dir/b.pkg" ]
printf partial > "$dir/c.pkg"
touch -t 202601030000 "$dir/c.pkg"
[ "$(latest_pkg "$dir")" = "$dir/c.pkg" ]
: > "$dir/c.pkg"
[ "$(latest_pkg "$dir")" = "$dir/b.pkg" ]
before_sig=$(file_signature "$dir/b.pkg")
link_file "$dir/b.pkg" "$dir/payload.pkg"
[ "$(cat "$dir/payload.pkg")" = "newer" ]
[ "$(file_signature "$dir/b.pkg")" = "$before_sig" ]
printf replacement > "$dir/c.pkg"
touch -t 202601040000 "$dir/c.pkg"
[ "$(latest_pkg "$dir")" = "$dir/c.pkg" ]
link_file "$dir/c.pkg" "$dir/payload.pkg"
[ "$(cat "$dir/payload.pkg")" = "replacement" ]
if package_valid "$dir/c.pkg"; then
    echo "plain text unexpectedly passed package validation" >&2
    exit 1
fi
"#
        );
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(&script)
            .arg("capture-test")
            .arg(&downloads)
            .output()
            .expect("capture test runs");
        assert!(
            output.status.success(),
            "capture test failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        fs::remove_dir_all(root).expect("test dir cleans up");
    }
}
