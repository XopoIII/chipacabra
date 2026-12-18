//! Uninstall preview for Windows Update driver rows.

use chipacabra_core::model::AppUpdate;

use super::PortablePlanView;

/// Builds the uninstall preview for a Windows Update driver.
pub(super) fn driver_plan(update: &AppUpdate) -> Result<PortablePlanView, String> {
    let plan = chipacabra_core::providers::drivers::plan_removal(update)?;
    let (method, bundle_path, notes) = if let Some(package) = &plan.package {
        (
            "Windows driver package",
            Some(package.clone()),
            vec![
                "Removing the driver package can disable the device until Windows installs a driver again; a restart may be required.".to_owned(),
                "Administrator authorisation will be requested when you confirm.".to_owned(),
            ],
        )
    } else {
        (
            "Hide Windows Update driver offer",
            None,
            vec![
                "No installed third-party driver package matches this update, so confirming hides the offer in Windows Update and removes it from chipacabra.".to_owned(),
                "Administrator authorisation will be requested when you confirm.".to_owned(),
            ],
        )
    };
    Ok(PortablePlanView {
        name: update.app.name.clone(),
        bundle_id: None,
        bundle_path,
        method: method.to_owned(),
        command: Some(plan.command),
        items: Vec::new(),
        admin_required: true,
        notes,
        auto_cleanup: false,
    })
}
