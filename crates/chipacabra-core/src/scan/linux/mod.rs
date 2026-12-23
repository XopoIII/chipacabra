//! Linux discovery: XDG desktop entries and language package ecosystems.

mod desktop;

use crate::model::InstalledApp;

/// Discovers applications installed on this Linux machine.
pub fn installed_apps() -> Vec<InstalledApp> {
    let mut apps = desktop::discover();
    crate::providers::flatpak::apply_installed(&mut apps);
    crate::providers::snap::apply_installed(&mut apps);
    apps
}
