//! Serialisable preview views for the macOS uninstall dialog.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::uninstall::macos::{LeftoverItem, LeftoverKind, UninstallPlan};
use serde::Serialize;

/// One cleanup option shown in the uninstall preview.
#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeftoverView {
    /// Stable item id passed back when confirming.
    id: String,
    /// Filesystem path for file items.
    path: Option<String>,
    /// Item category.
    kind: LeftoverKind,
    /// Group title.
    label: String,
    /// Keyed translation of the group title.
    label_message: TextMessage,
    /// Size in bytes.
    size: u64,
    /// Whether deleting may affect other apps.
    risky: bool,
    /// Checked by default.
    enabled: bool,
    /// Needs administrator authorization.
    requires_admin: bool,
    /// Optional warning.
    note: Option<String>,
    /// Keyed translation of the optional warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    note_message: Option<TextMessage>,
}

#[cfg(target_os = "macos")]
impl From<LeftoverItem> for LeftoverView {
    fn from(item: LeftoverItem) -> Self {
        let label_message = TextMessage::new(
            &format!("uninstall.kind.{}", item.kind.message_key()),
            &item.label,
        );
        let note_message = item.note.as_ref().map(|note| match item.kind {
            LeftoverKind::Receipt => TextMessage::new("uninstall.note.receipt", note),
            LeftoverKind::Permissions => TextMessage::new("uninstall.note.permissions", note),
            _ => TextMessage::new("uninstall.note.shared", note),
        });
        Self {
            id: item.id,
            path: item.path.map(|path| path.display().to_string()),
            kind: item.kind,
            label: item.label,
            label_message,
            size: item.size,
            risky: item.risky,
            enabled: item.enabled,
            requires_admin: item.requires_admin,
            note: item.note,
            note_message,
        }
    }
}

/// Preview of a macOS uninstall.
#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallPlanView {
    /// Display name.
    name: String,
    /// Bundle identifier.
    bundle_id: Option<String>,
    /// Application bundle path.
    bundle_path: Option<String>,
    /// Uninstall method.
    method: String,
    /// Native command preview.
    command: Option<String>,
    /// Optional leftovers.
    items: Vec<LeftoverView>,
    /// Whether any enabled item needs admin rights.
    admin_required: bool,
    /// General notes.
    notes: Vec<String>,
    /// Keyed translations of the general notes.
    note_messages: Vec<TextMessage>,
    /// Keyed translation of the uninstall method.
    method_message: TextMessage,
}

/// Maps a known core macOS uninstall method to a translation key.
fn macos_method_message(method: &str) -> TextMessage {
    let key = match method {
        "brew" => Some("uninstall.method.brew"),
        "cask" => Some("uninstall.method.cask"),
        "appstore" => Some("uninstall.method.appstore"),
        "pkg" => Some("uninstall.method.pkg"),
        "manual" => Some("uninstall.appBundle"),
        _ => None,
    };
    key.map_or_else(
        || TextMessage::new("", method),
        |key| TextMessage::new(key, method),
    )
}

/// Maps authored macOS plan notes to keyed messages.
fn macos_note_messages(notes: &[String]) -> Vec<TextMessage> {
    notes
        .iter()
        .map(|note| {
            if note == "No application bundle was found on disk" {
                return TextMessage::new("uninstall.note.noBundle", note);
            }
            if let Some(rest) = note.strip_prefix("Homebrew cask ")
                && let Some(token) = rest.strip_suffix(" has no zap entries")
            {
                return TextMessage::new("uninstall.note.noZap", note).with_param("token", token);
            }
            TextMessage::new("", note)
        })
        .collect()
}

#[cfg(target_os = "macos")]
impl From<UninstallPlan> for UninstallPlanView {
    fn from(plan: UninstallPlan) -> Self {
        let note_messages = macos_note_messages(&plan.notes);
        let method_message = macos_method_message(&plan.method);
        Self {
            name: plan.name,
            bundle_id: plan.bundle_id,
            bundle_path: plan.bundle_path.map(|path| path.display().to_string()),
            method: plan.method,
            method_message,
            command: plan.command,
            items: plan.items.into_iter().map(LeftoverView::from).collect(),
            admin_required: plan.admin_required,
            notes: plan.notes,
            note_messages,
        }
    }
}
