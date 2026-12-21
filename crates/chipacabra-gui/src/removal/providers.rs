//! Uninstall previews for package-manager providers.

use chipacabra_core::model::AppUpdate;

use super::PortablePlanView;

/// Uninstall command preview for providers with their own removal command.
pub(super) fn provider_uninstall_plan(update: &AppUpdate) -> Option<PortablePlanView> {
    if let Some(command) = chipacabra_core::ops::uninstall_preview(update) {
        return Some(PortablePlanView {
            name: update.app.name.clone(),
            bundle_id: None,
            bundle_path: None,
            method: format!("{} package", update.provider),
            command: Some(command),
            items: Vec::new(),
            admin_required: false,
            notes: vec!["The package is removed with its language package manager.".to_owned()],
            auto_cleanup: false,
        });
    }
    let (method, command, admin_required, note) = match update.provider.as_str() {
        "scoop" => (
            "Scoop package",
            format!("scoop uninstall {}", update.package),
            false,
            "The package is removed with Scoop.",
        ),
        "chocolatey" => (
            "Chocolatey package",
            format!("choco uninstall {} -y --no-progress", update.package),
            true,
            "The package is removed with Chocolatey using administrator rights.",
        ),
        "macports" => (
            "MacPorts port",
            format!("port uninstall {}", update.package),
            true,
            "The port is removed with MacPorts using administrator rights.",
        ),
        _ => return None,
    };
    Some(PortablePlanView {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path: None,
        method: method.to_owned(),
        command: Some(command),
        items: Vec::new(),
        admin_required,
        notes: vec![note.to_owned()],
        auto_cleanup: false,
    })
}

/// Uninstall command line for provider-managed updates.
pub(super) fn provider_command(update: &AppUpdate) -> Option<String> {
    provider_uninstall_plan(update).and_then(|plan| plan.command)
}
