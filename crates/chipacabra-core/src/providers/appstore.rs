//! Mac App Store provider backed by the public iTunes Search API.
//!
//! Installed App Store applications are recognised by their bundle receipt.
//! Lookups compare the installed short version with the store version and
//! respect the release's minimum macOS version. Installations download through
//! `mas update <adam-id>` with an administrator prompt, with a fallback
//! installer for when `mas` hangs after downloading.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use crate::cache::{self, HttpCacheEntry};
use crate::model::{AppUpdate, InstallSource, InstalledApp, Scope};
use crate::providers::process::run;
use crate::providers::{Provider, ProviderCheck, ProviderError, macos_version};
use crate::version::AppVersion;

mod batch;
mod install;
mod multi;

pub use multi::AppStoreEvent;

/// Timeout for one lookup request.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The App Store update provider.
#[derive(Debug)]
pub struct AppStore {
    agent: ureq::Agent,
    cache_dir: PathBuf,
}

impl AppStore {
    /// Creates a provider caching lookup responses under `cache_dir`.
    pub fn new(cache_dir: PathBuf) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            cache_dir,
        }
    }

    /// Looks up the latest store version for one bundle id.
    fn lookup(&self, bundle_id: &str) -> Result<Option<StoreApp>, ProviderError> {
        let body = self.fetch(bundle_id)?;
        parse_lookup(&body, bundle_id)
            .map_err(|error| ProviderError::Unavailable(format!("appstore {bundle_id}: {error}")))
    }

    /// Fetches the lookup JSON, revalidating a cached body with `ETag`.
    fn fetch(&self, bundle_id: &str) -> Result<String, ProviderError> {
        let safe: String = bundle_id
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '.' || character == '-' {
                    character
                } else {
                    '_'
                }
            })
            .collect();
        let cache_path = self.cache_dir.join("appstore").join(format!("{safe}.json"));
        let cached = cache::load(&cache_path);
        let mut request = self
            .agent
            .get("https://itunes.apple.com/lookup")
            .query("bundleId", bundle_id)
            .query("entity", "macSoftware")
            .header("User-Agent", "chipacabra");
        if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        match request.call() {
            Ok(response) => {
                if response.status() == ureq::http::StatusCode::NOT_MODIFIED {
                    return cached.map(|entry| entry.body).ok_or_else(|| {
                        ProviderError::Unavailable(format!(
                            "appstore {bundle_id}: 304 without a cached body"
                        ))
                    });
                }
                let mut response = response;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.body_mut().read_to_string().map_err(|error| {
                    ProviderError::Unavailable(format!("appstore {bundle_id}: {error}"))
                })?;
                let _ = cache::store(
                    &cache_path,
                    &HttpCacheEntry {
                        etag,
                        body: body.clone(),
                    },
                );
                Ok(body)
            }
            Err(error) => Err(ProviderError::Unavailable(format!(
                "appstore {bundle_id}: {error}"
            ))),
        }
    }
}

impl Provider for AppStore {
    fn id(&self) -> &'static str {
        "appstore"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut found = ProviderCheck::default();
        let current_os = macos_version();
        for app in apps {
            if app.source != InstallSource::MacAppStore || app.meta.cask_token.is_some() {
                continue;
            }
            let Some(bundle_id) = app.meta.bundle_id.as_deref() else {
                continue;
            };
            let result = match self.lookup(bundle_id) {
                Ok(result) => result,
                Err(error) => {
                    found.errors.push(error);
                    continue;
                }
            };
            let Some(store) = result else {
                continue;
            };
            let Some(available_text) = store.version.clone() else {
                continue;
            };
            if let (Some(current_os), Some(minimum)) = (
                current_os.clone(),
                store.minimum_os_version.as_deref().map(AppVersion::parse),
            ) && current_os < minimum
            {
                continue;
            }
            let available = AppVersion::parse(&available_text);
            let newer = app
                .version
                .as_ref()
                .is_none_or(|installed| installed < &available);
            if !newer {
                continue;
            }
            let package = store
                .track_id
                .map(|id| id.to_string())
                .or_else(|| app.meta.adam_id.map(|id| id.to_string()))
                .unwrap_or_else(|| bundle_id.to_owned());
            found.updates.push(AppUpdate {
                app: app.clone(),
                package,
                available: available_text,
                provider: "appstore".to_owned(),
                source: None,
                current_released: None,
                available_released: store
                    .current_version_release_date
                    .as_deref()
                    .and_then(release_date),
                release_notes: store.release_notes.clone(),
                release_url: store.track_view_url.clone(),
                scope: Scope::Host,
            });
        }
        found
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let Some(id) = update
            .package
            .parse::<u64>()
            .ok()
            .or(update.app.meta.adam_id)
        else {
            return Err(ProviderError::Unavailable(format!(
                "appstore {}: missing ADAM id",
                update.app.name
            )));
        };
        let Some(bundle) = update.app.meta.bundle_path.as_deref() else {
            return Err(ProviderError::Unavailable(format!(
                "appstore {}: missing application bundle path",
                update.app.name
            )));
        };
        let mas = ensure_mas()?;
        let (uid, gid, user, home) = current_user()?;
        install::run(&install::Request {
            adam_id: id,
            mas: &mas,
            bundle,
            available: &update.available,
            uid: &uid,
            gid: &gid,
            user: &user,
            home: &home,
        })
    }
}

/// One matching result of an App Store lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoreApp {
    /// Store version string.
    version: Option<String>,
    /// Minimum macOS version required by the release.
    minimum_os_version: Option<String>,
    /// Release date timestamp.
    current_version_release_date: Option<String>,
    /// Store ADAM id.
    track_id: Option<u64>,
    /// What's new text for the current version.
    release_notes: Option<String>,
    /// Store product page URL.
    track_view_url: Option<String>,
}

/// Parses an iTunes lookup response and picks the matching bundle id.
fn parse_lookup(body: &str, bundle_id: &str) -> Result<Option<StoreApp>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Response {
        #[serde(default)]
        results: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(rename = "bundleId", default)]
        bundle_id: Option<String>,
        #[serde(default)]
        version: Option<String>,
        #[serde(rename = "minimumOsVersion", default)]
        minimum_os_version: Option<String>,
        #[serde(rename = "currentVersionReleaseDate", default)]
        current_version_release_date: Option<String>,
        #[serde(rename = "trackId", default)]
        track_id: Option<u64>,
        #[serde(rename = "releaseNotes", default)]
        release_notes: Option<String>,
        #[serde(rename = "trackViewUrl", default)]
        track_view_url: Option<String>,
    }
    let response: Response = serde_json::from_str(body)?;
    Ok(response
        .results
        .into_iter()
        .find(|item| {
            item.bundle_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(bundle_id))
        })
        .map(|item| StoreApp {
            version: item.version,
            minimum_os_version: item.minimum_os_version,
            current_version_release_date: item.current_version_release_date,
            track_id: item.track_id,
            release_notes: item
                .release_notes
                .map(|notes| notes.trim().to_owned())
                .filter(|notes| !notes.is_empty()),
            track_view_url: item.track_view_url,
        }))
}

/// Extracts the `YYYY-MM-DD` part of an ISO timestamp.
fn release_date(stamp: &str) -> Option<String> {
    let date = stamp.get(..10)?;
    let bytes = date.as_bytes();
    let valid = bytes.len() == 10
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    valid.then(|| date.to_owned())
}

/// Uid, gid, user name and home directory of the logged-in user.
type CurrentUser = (String, String, String, String);

/// Reads the uid, gid, user name and home directory of the logged-in user.
///
/// `mas` expects `sudo`-style `SUDO_UID`/`SUDO_GID` variables when it runs as
/// root; `do shell script ... with administrator privileges` does not set them.
fn current_user() -> Result<CurrentUser, ProviderError> {
    let uid = command_text("/usr/bin/id", &["-u"])?;
    let gid = command_text("/usr/bin/id", &["-g"])?;
    let user = std::env::var("USER")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map_or_else(|| command_text("/usr/bin/id", &["-un"]), Ok)?;
    let home = std::env::var("HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            ProviderError::Unavailable("cannot determine the current home directory".to_owned())
        })?;
    Ok((uid, gid, user, home))
}

/// Runs a tiny helper command and returns trimmed stdout.
fn command_text(program: &str, args: &[&str]) -> Result<String, ProviderError> {
    let output = crate::providers::process::run_command(program, args, Duration::from_secs(5))?;
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: program.to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        });
    }
    let text = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    if text.is_empty() {
        Err(ProviderError::Unavailable(format!(
            "{program}: empty output"
        )))
    } else {
        Ok(text)
    }
}

/// Finds `mas`, installing it through Homebrew when it is missing.
fn ensure_mas() -> Result<String, ProviderError> {
    if let Some(path) = find_mas() {
        return Ok(path);
    }
    let brew = find_brew().ok_or_else(|| {
        ProviderError::Unavailable(
            "macOS App Store updates need `mas`: install Homebrew and run `brew install mas`"
                .to_owned(),
        )
    })?;
    let mut command = Command::new(&brew);
    command
        .args(["install", "mas"])
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("NONINTERACTIVE", "1");
    let output = run(command, Duration::from_mins(10))?;
    if !output.status.success() {
        return Err(ProviderError::CommandFailed {
            program: "brew install mas".to_owned(),
            status: output.status.to_string(),
            stderr: crate::text::decode_console(&output.stderr)
                .trim()
                .to_owned(),
        });
    }
    find_mas().ok_or_else(|| {
        ProviderError::Unavailable(
            "installed `mas` but cannot find it; restart chipacabra and try again".to_owned(),
        )
    })
}

/// Locates the Homebrew executable on an Apple Silicon or Intel Mac.
fn find_brew() -> Option<String> {
    for candidate in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        if std::path::Path::new(candidate).is_file() {
            return Some(candidate.to_owned());
        }
    }
    let output =
        crate::providers::process::run_command("/usr/bin/which", &["brew"], Duration::from_secs(5))
            .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    (!path.is_empty()).then_some(path)
}

/// Locates the `mas` CLI on the machine.
fn find_mas() -> Option<String> {
    for candidate in [
        "/opt/homebrew/bin/mas",
        "/usr/local/bin/mas",
        "/usr/bin/mas",
    ] {
        if std::path::Path::new(candidate).is_file() {
            return Some(candidate.to_owned());
        }
    }
    let output =
        crate::providers::process::run_command("/usr/bin/which", &["mas"], Duration::from_secs(5))
            .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = crate::text::decode_console(&output.stdout)
        .trim()
        .to_owned();
    (!path.is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::{parse_lookup, release_date};

    #[test]
    fn parses_lookup_result_by_bundle_id() {
        let body = r#"{"resultCount":2,"results":[
            {"bundleId":"com.other.app","version":"9.0","trackId":1},
            {"bundleId":"com.example.app","version":"2.4.0","minimumOsVersion":"13.0",
             "currentVersionReleaseDate":"2026-12-01T08:00:00Z","trackId":42}
        ]}"#;
        let found = parse_lookup(body, "com.example.app")
            .expect("json parses")
            .expect("app found");
        assert_eq!(found.version.as_deref(), Some("2.4.0"));
        assert_eq!(found.track_id, Some(42));
        assert_eq!(found.minimum_os_version.as_deref(), Some("13.0"));
        assert_eq!(
            release_date(found.current_version_release_date.as_deref().unwrap_or("")),
            Some("2026-12-01".to_owned())
        );
        assert!(
            parse_lookup(body, "com.missing.app")
                .expect("json parses")
                .is_none()
        );
    }

    #[test]
    fn keeps_release_notes_and_store_url() {
        let body = r#"{"resultCount":1,"results":[
            {"bundleId":"com.example.app","version":"2.5.0","trackId":42,
             "releaseNotes":"  Faster startup.  ",
             "trackViewUrl":"https://apps.apple.com/app/id42"}
        ]}"#;
        let found = parse_lookup(body, "com.example.app")
            .expect("json parses")
            .expect("app found");
        assert_eq!(found.release_notes.as_deref(), Some("Faster startup."));
        assert_eq!(
            found.track_view_url.as_deref(),
            Some("https://apps.apple.com/app/id42")
        );
    }
}
