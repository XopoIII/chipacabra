//! Personal profile (`apps.toml`) loading.
//!
//! The profile is machine-local state: it describes which applications to track, how to
//! match them and which versions to pin. It is never committed to the project repository.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// A personal profile: which applications to track and how.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profile {
    /// Explicit mappings and overrides.
    #[serde(default)]
    pub apps: Vec<AppRule>,
}

/// A single application rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRule {
    /// Display name.
    pub name: String,
    /// Provider identifier, for example `winget` or `github`.
    pub provider: String,
    /// Provider-specific package or repository identifier.
    pub id: String,
    /// Optional pinned version; updates are skipped while it is set.
    #[serde(default)]
    pub pin: Option<String>,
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
}

#[cfg(test)]
mod tests {
    use super::Profile;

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
    }
}
