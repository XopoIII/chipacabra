//! Uninstall previews for package-manager providers.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::model::AppUpdate;

use super::PortablePlanView;

/// Uninstall command preview for providers with their own removal command.
pub(super) fn provider_uninstall_plan(update: &AppUpdate) -> Option<PortablePlanView> {
    if let Some(command) = chipacabra_core::ops::uninstall_preview(update) {
        let method = format!("{} package", update.provider);
        let note = "The package is removed with its language package manager.";
        return Some(PortablePlanView {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path: None,
            method: method.clone(),
            method_message: TextMessage::new("uninstall.method.providerPackage", method)
                .with_param("provider", update.provider.clone()),
            command: Some(command),
            items: Vec::new(),
            admin_required: false,
            notes: vec![note.to_owned()],
            note_messages: vec![TextMessage::new("uninstall.note.languageEcosystem", note)],
            auto_cleanup: false,
        });
    }
    let (method, method_key, command, admin_required, note, note_key) =
        match update.provider.as_str() {
            "scoop" => (
                "Scoop package",
                "uninstall.method.scoop",
                format!("scoop uninstall {}", update.package),
                false,
                "The package is removed with Scoop.",
                "uninstall.note.scoop",
            ),
            "chocolatey" => (
                "Chocolatey package",
                "uninstall.method.chocolatey",
                format!("choco uninstall {} -y --no-progress", update.package),
                true,
                "The package is removed with Chocolatey using administrator rights.",
                "uninstall.note.chocolatey",
            ),
            "macports" => (
                "MacPorts port",
                "uninstall.method.macports",
                format!("port uninstall {}", update.package),
                true,
                "The port is removed with MacPorts using administrator rights.",
                "uninstall.note.macports",
            ),
            _ => return None,
        };
    Some(PortablePlanView {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: None,
        method: method.to_owned(),
        method_message: TextMessage::new(method_key, method),
        command: Some(command),
        items: Vec::new(),
        admin_required,
        notes: vec![note.to_owned()],
        note_messages: vec![TextMessage::new(note_key, note)],
        auto_cleanup: false,
    })
}

/// Uninstall command line for provider-managed updates.
pub(super) fn provider_command(update: &AppUpdate) -> Option<String> {
    provider_uninstall_plan(update).and_then(|plan| plan.command)
}
