//! Serialisable preview views for the macOS uninstall dialog.

use chipacabra_app::{UninstallItem, UninstallPlan};
use chipacabra_core::i18n::TextMessage;
use chipacabra_core::model::AppUpdate;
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
    kind: String,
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
impl From<UninstallItem> for LeftoverView {
    fn from(item: UninstallItem) -> Self {
        let label_message = TextMessage::new(&format!("uninstall.kind.{}", item.kind), &item.label);
        let note_message = item.note.as_ref().map(|note| match item.kind.as_str() {
            "receipt" => TextMessage::new("uninstall.note.receipt", note),
            "permissions" => TextMessage::new("uninstall.note.permissions", note),
            _ => TextMessage::new("uninstall.note.shared", note),
        });
        Self {
            id: item.id,
            path: item.path,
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
    /// Whether leftovers are cleaned up automatically after uninstalling.
    auto_cleanup: bool,
}

/// Maps the shared plan method to a translation message.
fn method_message(plan: &UninstallPlan, update: &AppUpdate) -> TextMessage {
    let method = plan.method.clone();
    let key = if plan.method.starts_with("WSL package") {
        "uninstall.method.wslPackage"
    } else if plan.method.ends_with(" package") {
        "uninstall.method.providerPackage"
    } else {
        match plan.method.as_str() {
            "brew" => "uninstall.method.brew",
            "cask" => "uninstall.method.cask",
            "appstore" => "uninstall.method.appstore",
            "pkg" => "uninstall.method.pkg",
            "manual" => "uninstall.appBundle",
            "Scoop package" => "uninstall.method.scoop",
            "Chocolatey package" => "uninstall.method.chocolatey",
            "MacPorts port" => "uninstall.method.macports",
            _ => "",
        }
    };
    let mut message = TextMessage::new(key, &method);
    if key == "uninstall.method.providerPackage" {
        message = message.with_param("provider", update.provider.clone());
    }
    if key == "uninstall.method.wslPackage"
        && let Some(manager) = plan
            .method
            .strip_prefix("WSL package (")
            .and_then(|rest| rest.strip_suffix(')'))
    {
        message = message.with_param("manager", manager);
    }
    message
}

/// Maps authored macOS plan notes to keyed messages.
fn note_messages(notes: &[String]) -> Vec<TextMessage> {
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
            if note.starts_with("The package is removed with its language package manager") {
                return TextMessage::new("uninstall.note.languageEcosystem", note);
            }
            if note.starts_with("The package is removed with Scoop") {
                return TextMessage::new("uninstall.note.scoop", note);
            }
            if note.starts_with("The package is removed with Chocolatey") {
                return TextMessage::new("uninstall.note.chocolatey", note);
            }
            if note.starts_with("The port is removed with MacPorts") {
                return TextMessage::new("uninstall.note.macports", note);
            }
            TextMessage::new("", note)
        })
        .collect()
}

#[cfg(target_os = "macos")]
impl UninstallPlanView {
    /// Builds the view from a shared plan and the update being removed.
    pub(crate) fn from_plan(plan: UninstallPlan, update: &AppUpdate) -> Self {
        let note_messages = note_messages(&plan.notes);
        let method_message = method_message(&plan, update);
        Self {
            name: plan.name,
            bundle_id: plan.bundle_id,
            bundle_path: plan.bundle_path,
            method: plan.method,
            method_message,
            command: plan.command,
            items: plan.items.into_iter().map(LeftoverView::from).collect(),
            admin_required: plan.admin_required,
            notes: plan.notes,
            note_messages,
            auto_cleanup: plan.auto_cleanup,
        }
    }
}
