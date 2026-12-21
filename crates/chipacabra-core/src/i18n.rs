//! Structured user-facing messages shared with the desktop GUI.
//!
//! Core APIs keep returning plain English strings for the CLI and TUI. GUI view
//! models also carry a [`TextMessage`] key so the webview can translate the
//! message into the active language without duplicate catalogs in Rust.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A translatable message composed of a stable key, optional parameters and
/// an English fallback used when the frontend has no translation for the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMessage {
    /// Translation key in the GUI catalogs.
    pub key: String,
    /// Named interpolation parameters.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// English text shown by the CLI/TUI and used as a frontend fallback.
    pub fallback: String,
}

impl TextMessage {
    /// Builds a keyed message without parameters.
    pub fn new(key: &str, fallback: impl Into<String>) -> Self {
        Self {
            key: key.to_owned(),
            params: BTreeMap::new(),
            fallback: fallback.into(),
        }
    }

    /// Adds one named interpolation parameter.
    #[must_use]
    pub fn with_param(mut self, name: &str, value: impl Into<String>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::TextMessage;

    #[test]
    fn serializes_key_params_and_fallback() {
        let message = TextMessage::new("progress.stage.checkingProvider", "Checking winget")
            .with_param("provider", "winget");
        let json = serde_json::to_value(&message).expect("message serializes");
        assert_eq!(json["key"], "progress.stage.checkingProvider");
        assert_eq!(json["params"]["provider"], "winget");
        assert_eq!(json["fallback"], "Checking winget");

        let plain = TextMessage::new("activity.updated", "Updated");
        let json = serde_json::to_value(&plain).expect("message serializes");
        assert!(json.get("params").is_none());
    }
}
