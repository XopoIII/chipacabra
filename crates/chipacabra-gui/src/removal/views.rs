//! Serialisable preview views for the macOS uninstall dialog.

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
}

#[cfg(target_os = "macos")]
impl From<LeftoverItem> for LeftoverView {
    fn from(item: LeftoverItem) -> Self {
        Self {
            id: item.id,
            path: item.path.map(|path| path.display().to_string()),
            kind: item.kind,
            label: item.label,
            size: item.size,
            risky: item.risky,
            enabled: item.enabled,
            requires_admin: item.requires_admin,
            note: item.note,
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
}

#[cfg(target_os = "macos")]
impl From<UninstallPlan> for UninstallPlanView {
    fn from(plan: UninstallPlan) -> Self {
        Self {
            name: plan.name,
            bundle_id: plan.bundle_id,
            bundle_path: plan.bundle_path.map(|path| path.display().to_string()),
            method: plan.method,
            command: plan.command,
            items: plan.items.into_iter().map(LeftoverView::from).collect(),
            admin_required: plan.admin_required,
            notes: plan.notes,
        }
    }
}
