//! Merging of entries that describe the same installation.

use std::collections::BTreeMap;

use crate::model::{EntryId, InstalledApp};

/// Merges entries by [`InstalledApp::entry_id`], keeping the richest fields.
///
/// The result is sorted by entry id, so scanner output is deterministic even
/// when the underlying enumeration order is not.
pub fn dedupe(apps: Vec<InstalledApp>) -> Vec<InstalledApp> {
    let mut merged: BTreeMap<EntryId, InstalledApp> = BTreeMap::new();
    for app in apps {
        merged
            .entry(app.entry_id.clone())
            .and_modify(|existing| merge(existing, &app))
            .or_insert(app);
    }
    merged.into_values().collect()
}

/// Fills the gaps of `into` with information from `from`.
fn merge(into: &mut InstalledApp, from: &InstalledApp) {
    if into.publisher.is_none() {
        into.publisher.clone_from(&from.publisher);
    }
    if into.version.is_none() {
        into.version.clone_from(&from.version);
    }
    if into.reported_versions.installer.is_none() {
        into.reported_versions
            .installer
            .clone_from(&from.reported_versions.installer);
    }
    if into.reported_versions.executable.is_none() {
        into.reported_versions
            .executable
            .clone_from(&from.reported_versions.executable);
    }
    if into.install.location.is_none() {
        into.install.location.clone_from(&from.install.location);
    }
    if into.install.executable.is_none() {
        into.install.executable.clone_from(&from.install.executable);
    }
    if into.install.exe.is_none() {
        into.install.exe.clone_from(&from.install.exe);
    }
    if into.uninstall.is_none() {
        into.uninstall.clone_from(&from.uninstall);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::dedupe;
    use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

    fn app(id: &str) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new(id),
            name: "Example".to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,

            meta: crate::model::AppMeta::default(),
        }
    }

    #[test]
    fn merges_entries_with_the_same_id() {
        let mut registry = app("winreg:example");
        registry.publisher = Some("Example Corp".to_owned());
        let mut file = app("winreg:example");
        file.install.location = Some(PathBuf::from(r"C:\Program Files\Example"));

        let merged = dedupe(vec![file, registry]);

        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].publisher.as_deref(), Some("Example Corp"));
        assert_eq!(
            merged[0].install.location,
            Some(PathBuf::from(r"C:\Program Files\Example"))
        );
    }

    #[test]
    fn output_is_sorted_by_id() {
        let merged = dedupe(vec![app("b"), app("a"), app("c")]);
        let ids: Vec<_> = merged.iter().map(|app| app.entry_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }
}
