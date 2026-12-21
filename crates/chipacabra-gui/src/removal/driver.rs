//! Uninstall preview for Windows Update driver rows.

use chipacabra_core::i18n::TextMessage;
use chipacabra_core::model::AppUpdate;

use super::PortablePlanView;

/// Builds the uninstall preview for a Windows Update driver.
pub(super) fn driver_plan(update: &AppUpdate) -> Result<PortablePlanView, String> {
    let plan = chipacabra_core::providers::drivers::plan_removal(update)?;
    let (method, method_key, bundle_path, notes, note_keys) = if let Some(package) = &plan.package {
        (
            "Windows driver package",
            "uninstall.method.driverPackage",
            Some(package.clone()),
            vec![
                "Removing the driver package can disable the device until Windows installs a driver again; a restart may be required.".to_owned(),
                "Administrator authorisation will be requested when you confirm.".to_owned(),
            ],
            vec![
                "uninstall.note.driverPackage",
                "uninstall.note.adminConfirm",
            ],
        )
    } else {
        (
            "Hide Windows Update driver offer",
            "uninstall.method.hideDriverOffer",
            None,
            vec![
                "No installed third-party driver package matches this update, so confirming hides the offer in Windows Update and removes it from chipacabra.".to_owned(),
                "Administrator authorisation will be requested when you confirm.".to_owned(),
            ],
            vec!["uninstall.note.driverOffer", "uninstall.note.adminConfirm"],
        )
    };
    let note_messages = notes
        .iter()
        .zip(note_keys)
        .map(|(note, key)| TextMessage::new(key, note))
        .collect();
    Ok(PortablePlanView {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path,
        method: method.to_owned(),
        method_message: TextMessage::new(method_key, method),
        command: Some(plan.command),
        items: Vec::new(),
        admin_required: true,
        notes,
        note_messages,
        auto_cleanup: false,
    })
}
