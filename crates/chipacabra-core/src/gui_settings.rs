//! Local GUI preferences that are not synchronized between machines.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Machine-local GUI and TUI preferences.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiSettings {
    /// Private GitHub Gist used for profile sync, when enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gist_id: Option<String>,
    /// Summary of the last successful Gist synchronization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync: Option<LastSync>,
    /// Preferred TUI color theme (`terminal`, `one-dark`, `one-light`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tui_theme: Option<String>,
    /// Preferred TUI language (`system`, `en`, `ru`, `zh`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tui_language: Option<String>,
    /// Whether mouse capture is enabled in the TUI (defaults to `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tui_mouse: Option<bool>,
    /// Preferred mascot icon color preset (`auto`, `mint`, `coral`, `blue`, `mono`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<String>,
}

/// Summary of one completed Gist synchronization stored locally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastSync {
    /// Unix timestamp of the sync.
    pub at: u64,
    /// Rules added to the local profile.
    pub added: usize,
    /// Rules changed locally.
    pub updated: usize,
    /// Rules removed locally.
    pub removed: usize,
    /// Total rules after merging.
    pub rules: usize,
}

/// Path of the local GUI settings file.
pub fn path() -> PathBuf {
    if let Some(override_path) = std::env::var_os("CHIPACABRA_GUI_SETTINGS") {
        return PathBuf::from(override_path);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library/Application Support/dev.chipacabra.gui/gui-settings.json");
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("dev.chipacabra.gui")
                .join("gui-settings.json");
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(config).join("chipacabra/gui-settings.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config/chipacabra/gui-settings.json");
        }
    }
    crate::cache::cache_dir().join("gui-settings.json")
}

/// Loads local settings, returning defaults when the file is absent or invalid.
pub fn load() -> GuiSettings {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Saves local settings atomically via a temporary file.
///
/// # Errors
/// Returns a message when the directory or file cannot be written.
pub fn save(settings: &GuiSettings) -> Result<(), String> {
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("cannot serialize GUI settings: {error}"))?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, text)
        .map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if cfg!(windows) && path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&tmp, &path)
        .map_err(|error| format!("cannot replace {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::GuiSettings;

    #[test]
    fn round_trips_gist_id_json() {
        let settings = GuiSettings {
            gist_id: Some("abc123".to_owned()),
            last_sync: Some(super::LastSync {
                at: 42,
                added: 1,
                updated: 2,
                removed: 3,
                rules: 4,
            }),
            ..GuiSettings::default()
        };
        let json = serde_json::to_string(&settings).expect("serializes");
        assert_eq!(
            json,
            r#"{"gistId":"abc123","lastSync":{"at":42,"added":1,"updated":2,"removed":3,"rules":4}}"#
        );
        assert_eq!(
            serde_json::from_str::<GuiSettings>(&json).expect("parses"),
            settings
        );
        let empty: GuiSettings = serde_json::from_str("{}").expect("empty parses");
        assert_eq!(empty.gist_id, None);
        assert_eq!(empty.icon_color, None);

        let with_icon = GuiSettings {
            icon_color: Some("coral".to_owned()),
            ..GuiSettings::default()
        };
        let icon_json = serde_json::to_string(&with_icon).expect("serializes icon color");
        assert_eq!(icon_json, r#"{"iconColor":"coral"}"#);
        assert_eq!(
            serde_json::from_str::<GuiSettings>(&icon_json).expect("parses icon color"),
            with_icon
        );
    }
}
