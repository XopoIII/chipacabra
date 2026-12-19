//! Personal profile (`apps.toml`) loading and saving.
//!
//! The profile is machine-local state: it describes which applications to
//! track, how to match them and which versions to pin. It is never committed
//! to the project repository.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::AppUpdate;
use crate::scan::normalize;
use crate::version::AppVersion;

/// A personal profile: which applications to track and how.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Explicit mappings and overrides.
    #[serde(default)]
    pub apps: Vec<AppRule>,
}

/// A single application rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRule {
    /// Display name of the installed application, as shown by `scan`.
    pub name: String,
    /// Provider identifier, for example `winget` or `github`.
    pub provider: String,
    /// Provider-specific package or repository identifier (`owner/repo` for github).
    pub id: String,
    /// Optional pinned version; updates are skipped while it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// Substring of the release asset to install, for example `-setup.exe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Arguments passed to the installer for a silent install.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_args: Option<String>,
    /// Expected SHA-256 of the asset (hex), checked before running it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Offered versions to skip until a different version is released.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
    /// Whether unattended `--auto` runs may install updates for this rule.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto: bool,
    /// Per-platform asset substrings keyed by `os-arch`, `os` or similar.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, String>,
}

/// Serde helper that omits `false` flags.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Current operating system name used in asset keys.
pub fn platform_os() -> &'static str {
    std::env::consts::OS
}

/// Current CPU architecture name used in asset keys.
pub fn platform_arch() -> &'static str {
    std::env::consts::ARCH
}

/// Current `os-arch` asset key, for example `macos-aarch64`.
pub fn platform_key() -> String {
    format!("{}-{}", platform_os(), platform_arch())
}

impl AppRule {
    /// Asset substring for the current platform: exact `os-arch`, then `os`,
    /// then the legacy `asset` field.
    pub fn asset_pattern(&self) -> Option<&str> {
        let key = platform_key();
        self.assets
            .get(&key)
            .or_else(|| self.assets.get(platform_os()))
            .map(String::as_str)
            .or(self.asset.as_deref())
    }

    /// Whether `version` is skipped by this rule.
    pub fn skips(&self, version: &str) -> bool {
        let offered = AppVersion::parse(version);
        self.skip
            .iter()
            .any(|skipped| AppVersion::parse(skipped) == offered)
    }
}

/// Error while loading a profile.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    /// The file could not be read.
    #[error("cannot read profile {path}: {source}")]
    Io {
        /// Path that failed.
        path: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The file is not valid TOML or does not match the schema.
    #[error("cannot parse profile: {0}")]
    Parse(#[from] toml::de::Error),
    /// The profile could not be serialized or written.
    #[error("cannot write profile {path}: {source}")]
    Save {
        /// Path that failed.
        path: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The profile could not be serialized.
    #[error("cannot serialize profile: {0}")]
    Serialize(#[from] toml::ser::Error),
}

impl Profile {
    /// Loads a profile from a TOML file.
    ///
    /// # Errors
    /// Returns [`ProfileError`] when the file cannot be read or parsed.
    pub fn load(path: &Path) -> Result<Self, ProfileError> {
        let text = std::fs::read_to_string(path).map_err(|source| ProfileError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(toml::from_str(&text)?)
    }

    /// Loads a profile, treating a missing file as an empty one.
    ///
    /// # Errors
    /// Returns [`ProfileError`] when the file exists but cannot be read or parsed.
    pub fn load_or_default(path: &Path) -> Result<Self, ProfileError> {
        if path.exists() {
            Self::load(path)
        } else {
            Ok(Self::default())
        }
    }

    /// Writes the profile as TOML.
    ///
    /// # Errors
    /// Returns [`ProfileError`] when the profile cannot be serialized or written.
    pub fn save(&self, path: &Path) -> Result<(), ProfileError> {
        let text = toml::to_string_pretty(self)?;
        std::fs::write(path, text).map_err(|source| ProfileError::Save {
            path: path.display().to_string(),
            source,
        })
    }

    /// Finds a rule by application name and provider.
    pub fn find(&self, name: &str, provider: &str) -> Option<&AppRule> {
        self.apps
            .iter()
            .find(|rule| rule.name == name && rule.provider == provider)
    }

    /// Whether `update`'s offered version is skipped by a profile rule.
    ///
    /// A rule applies when the provider matches and either the application
    /// name or the package id matches the update.
    pub fn skips_update(&self, update: &AppUpdate) -> bool {
        let offered = AppVersion::parse(&update.available);
        self.apps.iter().any(|rule| {
            rule.provider == update.provider
                && (normalize::name(&rule.name) == normalize::name(&update.app.name)
                    || rule.id.eq_ignore_ascii_case(&update.package))
                && rule
                    .skip
                    .iter()
                    .any(|skipped| AppVersion::parse(skipped) == offered)
        })
    }

    /// Whether `update` may be installed by an unattended `--auto` run.
    pub fn allows_auto(&self, update: &AppUpdate) -> bool {
        self.apps.iter().any(|rule| {
            rule.auto
                && rule.provider == update.provider
                && (normalize::name(&rule.name) == normalize::name(&update.app.name)
                    || rule.id.eq_ignore_ascii_case(&update.package))
        })
    }

    /// Remembers `update`'s offered version as skipped for this application.
    ///
    /// Existing rule fields are preserved; a new rule is created for
    /// provider-discovered updates.
    pub fn skip_update(&mut self, update: &AppUpdate) {
        let mut rule = self
            .find(&update.app.name, &update.provider)
            .cloned()
            .unwrap_or_else(|| AppRule {
                name: update.app.name.clone(),
                provider: update.provider.clone(),
                id: update.package.clone(),
                pin: None,
                asset: None,
                silent_args: None,
                sha256: None,
                skip: Vec::new(),
                auto: false,
                assets: BTreeMap::new(),
            });
        if rule.id.is_empty() {
            rule.id.clone_from(&update.package);
        }
        if !rule.skips(&update.available) {
            rule.skip.push(update.available.clone());
        }
        self.upsert(rule);
    }

    /// Removes one offered version from the skip lists of matching rules.
    ///
    /// Returns whether any rule changed.
    pub fn unskip_update(&mut self, update: &AppUpdate) -> bool {
        let offered = AppVersion::parse(&update.available);
        let mut changed = false;
        for rule in &mut self.apps {
            if rule.provider == update.provider
                && (normalize::name(&rule.name) == normalize::name(&update.app.name)
                    || rule.id.eq_ignore_ascii_case(&update.package))
            {
                let before = rule.skip.len();
                rule.skip
                    .retain(|skipped| AppVersion::parse(skipped) != offered);
                changed |= rule.skip.len() != before;
            }
        }
        changed
    }

    /// Clears skip lists for rules matching `package` by id (case-insensitive).
    ///
    /// Returns the number of rules changed.
    pub fn unskip_package(&mut self, package: &str) -> usize {
        let mut changed = 0;
        for rule in &mut self.apps {
            if rule.id.eq_ignore_ascii_case(package) && !rule.skip.is_empty() {
                rule.skip.clear();
                changed += 1;
            }
        }
        changed
    }

    /// Inserts a rule, replacing an existing rule with the same name and provider.
    pub fn upsert(&mut self, rule: AppRule) {
        if let Some(existing) = self
            .apps
            .iter_mut()
            .find(|existing| existing.name == rule.name && existing.provider == rule.provider)
        {
            *existing = rule;
        } else {
            self.apps.push(rule);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{AppRule, Profile};
    use crate::model::AppUpdate;

    fn rule(name: &str) -> AppRule {
        AppRule {
            name: name.to_owned(),
            provider: "github".to_owned(),
            id: "owner/repo".to_owned(),
            pin: None,
            asset: Some("-setup.exe".to_owned()),
            silent_args: Some("/S".to_owned()),
            sha256: None,
            skip: Vec::new(),
            auto: false,
            assets: BTreeMap::new(),
        }
    }

    #[test]
    fn parses_a_minimal_profile() {
        let profile: Profile = toml::from_str(
            r#"
            [[apps]]
            name = "7-Zip"
            provider = "winget"
            id = "7zip.7zip"
            "#,
        )
        .expect("profile should parse");

        assert_eq!(profile.apps.len(), 1);
        assert_eq!(profile.apps[0].provider, "winget");
        assert_eq!(profile.apps[0].pin, None);
        assert_eq!(profile.apps[0].asset, None);
    }

    #[test]
    fn round_trips_through_a_file() {
        let dir = std::env::temp_dir().join(format!("chipacabra-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let path = dir.join("apps.toml");
        let mut profile = Profile::default();
        profile.upsert(rule("Krita"));

        profile.save(&path).expect("profile saves");
        let loaded = Profile::load(&path).expect("profile loads");

        assert_eq!(loaded.apps.len(), 1);
        assert_eq!(loaded.apps[0].asset.as_deref(), Some("-setup.exe"));
        std::fs::remove_dir_all(dir).expect("temp dir cleans up");
    }

    #[test]
    fn finds_a_rule_by_name_and_provider() {
        let mut profile = Profile::default();
        profile.upsert(rule("Krita"));
        assert!(profile.find("Krita", "github").is_some());
        assert!(profile.find("Krita", "winget").is_none());
    }

    #[test]
    fn upsert_replaces_the_same_name_and_provider() {
        let mut profile = Profile::default();
        profile.upsert(rule("Krita"));
        let mut replacement = rule("Krita");
        replacement.id = "other/repo".to_owned();
        profile.upsert(replacement);

        assert_eq!(profile.apps.len(), 1);
        assert_eq!(profile.apps[0].id, "other/repo");
    }

    fn update(name: &str, provider: &str, package: &str, available: &str) -> AppUpdate {
        use crate::model::{
            AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
        };
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new(package),
                name: name.to_owned(),
                publisher: None,
                version: Some(crate::version::AppVersion::parse("1.0")),
                reported_versions: ReportedVersions::default(),
                source: InstallSource::PackageManager,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: package.to_owned(),
            available: available.to_owned(),
            provider: provider.to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    #[test]
    fn skipped_versions_are_withheld_until_another_version() {
        let mut profile = Profile::default();
        let first = update("Krita", "winget", "KDE.Krita", "6.0");
        profile.skip_update(&first);
        assert!(profile.skips_update(&first));
        assert!(!profile.skips_update(&update("Krita", "winget", "KDE.Krita", "6.1")));
        assert_eq!(profile.apps[0].skip, vec!["6.0".to_owned()]);

        assert_eq!(profile.unskip_package("kde.krita"), 1);
        assert!(!profile.skips_update(&first));
    }

    #[test]
    fn unskip_update_removes_only_the_restored_version() {
        let mut profile = Profile::default();
        let first = update("Krita", "github", "owner/repo", "6.0");
        let second = update("Krita", "github", "owner/repo", "6.1");
        profile.skip_update(&first);
        profile.skip_update(&second);
        assert!(profile.unskip_update(&first));
        assert!(!profile.skips_update(&first));
        assert!(profile.skips_update(&second));
        assert_eq!(profile.apps[0].skip, vec!["6.1".to_owned()]);
        assert!(!profile.unskip_update(&first));
    }

    #[test]
    fn auto_flag_allows_only_matching_rules_and_providers() {
        let krita = update("Krita", "winget", "KDE.Krita", "6.0");
        let mut profile = Profile::default();
        assert!(!profile.allows_auto(&krita));
        let mut rule = rule("Krita");
        rule.provider = "winget".to_owned();
        rule.id = "KDE.Krita".to_owned();
        rule.auto = true;
        profile.upsert(rule);
        assert!(profile.allows_auto(&krita));
        assert!(!profile.allows_auto(&update("Krita", "brew", "krita", "6.0")));
        assert!(!profile.allows_auto(&update("Other", "winget", "Other.App", "2.0")));
    }

    #[test]
    fn skipping_preserves_existing_rule_fields() {
        let mut profile = Profile::default();
        profile.upsert(rule("Krita"));
        profile.skip_update(&update("Krita", "github", "owner/repo", "6.0"));
        assert_eq!(profile.apps.len(), 1);
        assert_eq!(profile.apps[0].id, "owner/repo");
        assert_eq!(profile.apps[0].asset.as_deref(), Some("-setup.exe"));
        assert_eq!(profile.apps[0].skip, vec!["6.0".to_owned()]);
    }

    #[test]
    fn selects_assets_by_platform_and_round_trips_map() {
        use super::{platform_key, platform_os};
        let mut rule = rule("Krita");
        rule.asset = Some("legacy-asset".to_owned());
        assert_eq!(rule.asset_pattern(), Some("legacy-asset"));
        rule.assets
            .insert(platform_os().to_owned(), "os-asset".to_owned());
        assert_eq!(rule.asset_pattern(), Some("os-asset"));
        rule.assets
            .insert(platform_key(), "exact-arch-asset".to_owned());
        assert_eq!(rule.asset_pattern(), Some("exact-arch-asset"));

        let profile = Profile { apps: vec![rule] };
        let text = toml::to_string_pretty(&profile).expect("serializes");
        let parsed: Profile = toml::from_str(&text).expect("parses");
        assert_eq!(parsed.apps[0].asset_pattern(), Some("exact-arch-asset"));
    }
}
