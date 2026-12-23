//! The Homebrew provider.
//!
//! `brew outdated --json=v2 --greedy` lists outdated formulae and casks in one
//! call. Casks are matched to scanned `.app` bundles by compact name, so an
//! update points at the installed application when one is known.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use crate::progress::{DownloadSample, InstallStage, ProgressEvent, ProgressSink, SpeedTracker};
use crate::providers::process::{ProcessEvent, run, run_observed};
use crate::providers::{Provider, ProviderCheck, ProviderError};
use crate::version::AppVersion;

/// Timeout for read-only queries, including Homebrew's own auto-update.
const CHECK_TIMEOUT: Duration = Duration::from_secs(180);

/// Timeout for one upgrade; casks can be large.
const UPDATE_TIMEOUT: Duration = Duration::from_mins(15);

/// How often the Homebrew download cache is sampled for transfer speed.
const DOWNLOAD_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);

/// The Homebrew provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct Brew;

impl Provider for Brew {
    fn id(&self) -> &'static str {
        "brew"
    }

    fn check(&self, apps: &[InstalledApp]) -> ProviderCheck {
        let mut command = Command::new("brew");
        command.args(["outdated", "--json=v2", "--greedy"]);
        prepare_env(&mut command, true);
        let output = match run(command, CHECK_TIMEOUT) {
            Ok(output) => output,
            Err(error) => return ProviderCheck::failed(error),
        };
        if !output.status.success() {
            return ProviderCheck::failed(failed_output("brew outdated", &output));
        }
        let text = crate::text::decode_console(&output.stdout);
        match parse_outdated(&text) {
            Ok(outdated) => ProviderCheck {
                updates: build_updates(outdated, apps),
                errors: Vec::new(),
                leftovers: Vec::new(),
                hints: std::collections::BTreeMap::new(),
            },
            Err(reason) => ProviderCheck::failed(ProviderError::Unavailable(format!(
                "brew outdated: cannot parse JSON: {reason}"
            ))),
        }
    }

    fn update(&self, update: &AppUpdate) -> Result<(), ProviderError> {
        let mut ignore = |_event: ProgressEvent| {};
        upgrade_with_progress(update, &mut ignore)
    }

    fn update_with_progress(
        &self,
        update: &AppUpdate,
        progress: ProgressSink<'_>,
    ) -> Result<(), ProviderError> {
        upgrade_with_progress(update, progress)
    }
}

/// Runs one `brew upgrade`, reporting stages and cache-based download speed.
fn upgrade_with_progress(
    update: &AppUpdate,
    progress: ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let args = upgrade_args(&update.package, update.source.as_deref())?;
    let mut command = Command::new("brew");
    command.args(&args);
    prepare_env(&mut command, false);
    progress(ProgressEvent::stage(InstallStage::Installing));
    let cache_dir = homebrew_cache_dir().map(|dir| dir.join("downloads"));
    let baseline = cache_dir.as_deref().map_or(0, directory_size);
    let mut tracker = SpeedTracker::new(Duration::from_secs(2));
    let started = Instant::now();
    let mut last_sample = Instant::now();
    let mut stage = InstallStage::Installing;
    let mut seen_installing = false;
    let mut line_buffer = String::new();
    let output = run_observed(command, UPDATE_TIMEOUT, |event| match event {
        ProcessEvent::Output { bytes } => {
            let text = String::from_utf8_lossy(bytes);
            line_buffer.push_str(&text);
            while let Some(index) = line_buffer.find(['\n', '\r']) {
                let line = line_buffer[..index].trim().to_owned();
                line_buffer.drain(..=index);
                let lower = line.to_ascii_lowercase();
                let next = if contains_any(&lower, &["downloading", "fetching"]) {
                    Some(InstallStage::Downloading)
                } else if contains_any(&lower, &["pouring", "installing", "upgrading", "linking"]) {
                    Some(InstallStage::Installing)
                } else {
                    None
                };
                if let Some(next) = next
                    && stage != next
                {
                    stage = next;
                    seen_installing = next == InstallStage::Installing;
                    progress(ProgressEvent::stage(next));
                }
            }
            if line_buffer.len() > 4096 {
                line_buffer.clear();
            }
        }
        ProcessEvent::Tick => {
            let Some(dir) = cache_dir.as_deref() else {
                return;
            };
            if seen_installing || last_sample.elapsed() < DOWNLOAD_SAMPLE_INTERVAL {
                return;
            }
            last_sample = Instant::now();
            let downloaded = directory_size(dir).saturating_sub(baseline);
            if downloaded == 0 {
                return;
            }
            let rate = tracker.record(started.elapsed(), downloaded);
            stage = InstallStage::Downloading;
            progress(ProgressEvent::downloading(DownloadSample {
                downloaded,
                total: None,
                bytes_per_second: rate,
            }));
        }
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed_output("brew upgrade", &output))
    }
}

/// Whether any of `needles` occurs in `haystack`.
fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// Homebrew's cache directory, honoring `HOMEBREW_CACHE`.
fn homebrew_cache_dir() -> Option<PathBuf> {
    if let Some(cache) = std::env::var_os("HOMEBREW_CACHE")
        && !cache.is_empty()
    {
        return Some(PathBuf::from(cache));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Caches/Homebrew"))
}

/// Total size of regular files under `root`; missing paths count as zero.
fn directory_size(root: &Path) -> u64 {
    let mut total = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                stack.push(entry.path());
            } else if metadata.is_file() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    total
}

/// Keeps Homebrew quiet and non-interactive.
///
/// `brew outdated` keeps Homebrew's own auto-update enabled so its formula
/// metadata and the Homebrew installation refresh on brew's daily schedule.
/// Explicit upgrades leave it off to avoid extra network work.
fn prepare_env(command: &mut Command, allow_auto_update: bool) {
    if allow_auto_update {
        command.env_remove("HOMEBREW_NO_AUTO_UPDATE");
    } else {
        command.env("HOMEBREW_NO_AUTO_UPDATE", "1");
    }
    command
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .env("NONINTERACTIVE", "1");
}

/// Turns a non-zero command result into a provider error.
fn failed_output(program: &str, output: &Output) -> ProviderError {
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
    ProviderError::CommandFailed {
        program: program.to_owned(),
        status: output.status.to_string(),
        stderr: detail,
    }
}

/// Arguments for one `brew upgrade`, chosen by the update's source.
fn upgrade_args<'a>(package: &'a str, source: Option<&str>) -> Result<Vec<&'a str>, ProviderError> {
    match source {
        Some("cask") => Ok(vec!["upgrade", "--cask", package]),
        None | Some("formula") => Ok(vec!["upgrade", package]),
        Some(other) => Err(ProviderError::Unavailable(format!(
            "brew: unknown source {other}"
        ))),
    }
}

/// Parsed `brew outdated --json=v2` document.
#[derive(Debug, Default, Deserialize)]
struct Outdated {
    /// Outdated formulae.
    #[serde(default)]
    formulae: Vec<OutdatedItem>,
    /// Outdated casks.
    #[serde(default)]
    casks: Vec<OutdatedItem>,
}

/// One outdated formula or cask.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct OutdatedItem {
    /// Formula name or cask token.
    name: String,
    /// Installed versions, newest keg first.
    #[serde(default)]
    installed_versions: Vec<String>,
    /// Version Homebrew offers.
    current_version: String,
    /// Whether Homebrew pins the package (`brew pin`).
    #[serde(default)]
    pinned: bool,
}

/// Parses the JSON printed by `brew outdated --json=v2`.
fn parse_outdated(text: &str) -> Result<Outdated, serde_json::Error> {
    serde_json::from_str(text)
}

/// What kind of Homebrew package an update comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A macOS app installed through a cask.
    Cask,
    /// A command-line formula.
    Formula,
}

impl Kind {
    /// Identifier stored in [`AppUpdate::source`].
    fn as_str(self) -> &'static str {
        match self {
            Self::Cask => "cask",
            Self::Formula => "formula",
        }
    }
}

/// Turns outdated packages into updates, skipping pinned ones.
fn build_updates(outdated: Outdated, apps: &[InstalledApp]) -> Vec<AppUpdate> {
    let casks = outdated
        .casks
        .into_iter()
        .filter(|item| !item.pinned)
        .map(|item| update_for(Kind::Cask, item, apps));
    let formulae = outdated
        .formulae
        .into_iter()
        .filter(|item| !item.pinned)
        .map(|item| update_for(Kind::Formula, item, apps));
    casks.chain(formulae).collect()
}

/// Builds one update, attaching the scanned app when a cask matches it.
fn update_for(kind: Kind, item: OutdatedItem, apps: &[InstalledApp]) -> AppUpdate {
    let app = match kind {
        Kind::Cask => match_cask(&item.name, apps)
            .cloned()
            .unwrap_or_else(|| synthesized(kind, &item)),
        Kind::Formula => synthesized(kind, &item),
    };
    AppUpdate {
        app,
        package: item.name,
        available: item.current_version,
        provider: "brew".to_owned(),
        source: Some(kind.as_str().to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

/// Finds the scanned `.app` whose name matches a cask token.
fn match_cask<'a>(token: &str, apps: &'a [InstalledApp]) -> Option<&'a InstalledApp> {
    if let Some(app) = apps
        .iter()
        .find(|app| app.meta.cask_token.as_deref() == Some(token))
    {
        return Some(app);
    }
    let wanted = compact(token);
    if wanted.is_empty() {
        return None;
    }
    apps.iter().find(|app| compact(&app.name) == wanted)
}

/// Lowercase alphanumeric characters only, ignoring punctuation and spacing.
fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// An entry for a Homebrew package the macOS scanner does not know as an app.
fn synthesized(kind: Kind, item: &OutdatedItem) -> InstalledApp {
    let installed = item.installed_versions.first();
    InstalledApp {
        entry_id: EntryId::new(format!(
            "brew:{}:{}",
            kind.as_str(),
            item.name.to_lowercase()
        )),
        name: item.name.clone(),
        publisher: None,
        version: installed.map(|version| AppVersion::parse(version)),
        reported_versions: ReportedVersions {
            installer: installed.cloned(),
            executable: None,
        },
        source: InstallSource::PackageManager,
        install: InstallInfo::default(),
        uninstall: None,

        meta: crate::model::AppMeta::default(),
    }
}

/// Index helpers kept private to this module's tests.
#[cfg(test)]
mod tests {
    use super::{
        Kind, OutdatedItem, build_updates, compact, parse_outdated, synthesized, upgrade_args,
    };
    use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

    const SAMPLE: &str = r#"{
        "formulae": [
            {
                "name": "git",
                "installed_versions": ["2.44.0"],
                "current_version": "2.45.0",
                "pinned": false,
                "pinned_version": null
            },
            {
                "name": "pinned-tool",
                "installed_versions": ["1.0"],
                "current_version": "1.1",
                "pinned": true,
                "pinned_version": "1.0"
            }
        ],
        "casks": [
            {
                "name": "google-chrome",
                "installed_versions": ["124.0.6367.60"],
                "current_version": "125.0.6422.60",
                "pinned": false,
                "pinned_version": null
            },
            {
                "name": "firefox",
                "installed_versions": ["126.0"],
                "current_version": "127.0",
                "pinned": true,
                "pinned_version": "126.0"
            }
        ]
    }"#;

    fn app(name: &str, version: &str) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new(format!("macos-app:/applications/{name}.app")),
            name: name.to_owned(),
            publisher: None,
            version: Some(crate::version::AppVersion::parse(version)),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::MacApplication,
            install: InstallInfo::default(),
            uninstall: None,

            meta: crate::model::AppMeta::default(),
        }
    }

    #[test]
    fn parses_outdated_document() {
        let outdated = parse_outdated(SAMPLE).expect("sample parses");
        assert_eq!(outdated.formulae.len(), 2);
        assert_eq!(outdated.casks.len(), 2);
        assert_eq!(outdated.casks[0].current_version, "125.0.6422.60");
        assert!(outdated.formulae[1].pinned);
        assert!(parse_outdated("not json").is_err());
    }

    #[test]
    fn matches_casks_to_scanned_apps_and_skips_pinned() {
        let apps = [app("Google Chrome", "124.0.6367.60")];
        let updates = build_updates(parse_outdated(SAMPLE).expect("sample parses"), &apps);
        assert_eq!(
            updates
                .iter()
                .map(|update| (update.package.as_str(), update.source.as_deref()))
                .collect::<Vec<_>>(),
            [("google-chrome", Some("cask")), ("git", Some("formula")),]
        );
        let chrome = &updates[0];
        assert_eq!(chrome.app.entry_id.as_str(), apps[0].entry_id.as_str());
        assert_eq!(chrome.app.name, "Google Chrome");
        assert_eq!(chrome.available, "125.0.6422.60");
        let git = &updates[1];
        assert_eq!(git.app.entry_id.as_str(), "brew:formula:git");
        assert_eq!(
            git.app.version.as_ref().map(ToString::to_string),
            Some("2.44.0".to_owned())
        );
    }

    #[test]
    fn compact_matching_ignores_case_and_spacing() {
        assert_eq!(compact("Google Chrome"), compact("google-chrome"));
        assert_eq!(compact("Visual Studio Code"), compact("visual-studio-code"));
        assert_ne!(compact("Firefox"), compact("Firefox Developer Edition"));
    }

    #[test]
    fn builds_cask_and_formula_upgrade_arguments() {
        assert_eq!(
            upgrade_args("google-chrome", Some("cask")).expect("cask args"),
            ["upgrade", "--cask", "google-chrome"]
        );
        assert_eq!(
            upgrade_args("git", Some("formula")).expect("formula args"),
            ["upgrade", "git"]
        );
        assert_eq!(
            upgrade_args("git", None).expect("default args"),
            ["upgrade", "git"]
        );
        assert!(upgrade_args("x", Some("unknown")).is_err());
    }

    #[test]
    fn synthesizes_missing_formula_entries() {
        let item = OutdatedItem {
            name: "git".to_owned(),
            installed_versions: vec!["2.44.0".to_owned()],
            current_version: "2.45.0".to_owned(),
            pinned: false,
        };
        let entry = synthesized(Kind::Formula, &item);
        assert_eq!(entry.name, "git");
        assert_eq!(entry.entry_id.as_str(), "brew:formula:git");
        assert_eq!(entry.source, InstallSource::PackageManager);
    }
}
