//! macOS discovery.
//!
//! Deferred on purpose: the macOS scanner (application bundles, `Info.plist`,
//! `brew`) is developed on the MacBook itself, in a separate milestone. Until
//! then this returns nothing so the rest of the pipeline compiles and runs.

use crate::model::InstalledApp;

/// Discovers applications installed on this Mac.
pub fn installed_apps() -> Vec<InstalledApp> {
    Vec::new()
}
