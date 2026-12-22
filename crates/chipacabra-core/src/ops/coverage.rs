//! Windows components that update themselves or through the OS/vendor.
//!
//! These applications have no package-manager source that chipacabra can
//! install from, but they are not truly uncovered: Steam, Office Click-to-Run,
//! Visual Studio Installer, Windows Update and vendor driver tools update
//! them. They are reported as managed instead of appearing under **No source**.

use crate::model::InstalledApp;

/// A Windows component managed outside chipacabra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelfManaged {
    /// Provider-like label shown in the up-to-date list.
    pub(crate) provider: &'static str,
}

impl SelfManaged {
    /// Builds a self-managed classification for `provider`.
    fn new(provider: &'static str) -> Self {
        Self { provider }
    }
}

/// Classifies an installed application as self-updating or OS/vendor-managed.
pub(crate) fn self_managed(app: &InstalledApp) -> Option<SelfManaged> {
    let name = app.name.to_lowercase();
    let publisher = app.publisher.as_deref().unwrap_or_default().to_lowercase();

    if app.entry_id.as_str().contains("steam app") {
        return Some(SelfManaged::new("steam"));
    }
    if publisher.starts_with("realtek") || name.starts_with("realtek") {
        return Some(SelfManaged::new("realtek"));
    }
    if publisher.starts_with("nvidia") || name.starts_with("nvidia") {
        return Some(SelfManaged::new("nvidia"));
    }
    if publisher.starts_with("intel") || name.starts_with("intel") || name.starts_with("oneapi") {
        return Some(SelfManaged::new("intel"));
    }
    if is_hp_printer_component(&name, &publisher) {
        return Some(SelfManaged::new("hp"));
    }
    if is_office_component(&name, &publisher) {
        return Some(SelfManaged::new("office"));
    }
    if is_visual_studio_component(&name, &publisher) {
        return Some(SelfManaged::new("visual-studio"));
    }
    if is_windows_update_component(&name, &publisher) {
        return Some(SelfManaged::new("windows-update"));
    }
    None
}

/// Whether the application is an HP printer/scanner component.
fn is_hp_printer_component(name: &str, publisher: &str) -> bool {
    (publisher == "hp" || publisher.starts_with("hp ") || publisher.starts_with("hewlett"))
        && (name == "scan to" || name.contains("scan to"))
}

/// Whether the application is part of Microsoft Office Click-to-Run.
fn is_office_component(name: &str, publisher: &str) -> bool {
    publisher.contains("microsoft")
        && (name.contains("office")
            || name.contains("microsoft 365")
            || name.contains("microsoft project")
            || name.contains("teams meeting add-in"))
}

/// Whether the application is maintained by the Visual Studio Installer.
fn is_visual_studio_component(name: &str, publisher: &str) -> bool {
    publisher.contains("microsoft")
        && (name.contains("visual studio")
            || name.starts_with("vs_")
            || name.contains("windows sdk")
            || name.contains("software development kit"))
}

/// Whether the application is a Microsoft Windows Update component.
fn is_windows_update_component(name: &str, publisher: &str) -> bool {
    let windows_component = publisher.contains("microsoft")
        || name.starts_with("microsoft windows application compatibility");
    windows_component
        && (name.contains("xbox service")
            || name.contains("update health tools")
            || name.contains("subsystem for linux update")
            || name.contains("application compatibility fix database"))
}

#[cfg(test)]
mod tests {
    use super::self_managed;
    use crate::model::{
        AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
    };

    fn app(name: &str, publisher: &str) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new(format!("test:{name}")),
            name: name.to_owned(),
            publisher: Some(publisher.to_owned()),
            version: None,
            reported_versions: ReportedVersions::default(),
            source: InstallSource::WindowsRegistry,
            install: InstallInfo::default(),
            uninstall: None,
            meta: AppMeta::default(),
        }
    }

    #[test]
    fn classifies_self_updating_and_os_components() {
        assert_eq!(
            self_managed(&app("Microsoft Office", "Microsoft Corporation"))
                .as_ref()
                .map(|managed| managed.provider),
            Some("office")
        );
        assert_eq!(
            self_managed(&app(
                "Microsoft Visual Studio Installer",
                "Microsoft Corporation"
            ))
            .as_ref()
            .map(|managed| managed.provider),
            Some("visual-studio")
        );
        assert_eq!(
            self_managed(&app("Windows SDK AddOn", "Microsoft Corporation"))
                .as_ref()
                .map(|managed| managed.provider),
            Some("visual-studio")
        );
        assert_eq!(
            self_managed(&app("NVIDIA FrameView SDK", "NVIDIA Corporation"))
                .as_ref()
                .map(|managed| managed.provider),
            Some("nvidia")
        );
        assert_eq!(
            self_managed(&app("Realtek Audio Driver", "Realtek Semiconductor Corp."))
                .as_ref()
                .map(|managed| managed.provider),
            Some("realtek")
        );
        assert_eq!(
            self_managed(&app("oneAPI Level Zero", "Intel"))
                .as_ref()
                .map(|managed| managed.provider),
            Some("intel")
        );
        assert_eq!(
            self_managed(&app("Scan To", "HP"))
                .as_ref()
                .map(|managed| managed.provider),
            Some("hp")
        );
    }

    #[test]
    fn classifies_steam_content_by_entry_id() {
        let mut steam = app("The Lab", "Valve");
        steam.entry_id = EntryId::new("windows-registry:hklm\\...\\steam app 450390");
        assert_eq!(
            self_managed(&steam).map(|managed| managed.provider),
            Some("steam")
        );
    }

    #[test]
    fn leaves_vendor_only_apps_unmanaged() {
        assert!(
            self_managed(&app(
                "\u{041a}\u{0440}\u{0438}\u{043f}\u{0442}\u{043e}\u{041f}\u{0440}\u{043e} CSP",
                "\u{041a}\u{043e}\u{043c}\u{043f}\u{0430}\u{043d}\u{0438}\u{044f} \u{041a}\u{0440}\u{0438}\u{043f}\u{0442}\u{043e}\u{041f}\u{0440}\u{043e}"
            ))
            .is_none()
        );
        assert!(
            self_managed(&app(
                "\u{041f}\u{043b}\u{0430}\u{0433}\u{0438}\u{043d} \u{043f}\u{043e}\u{043b}\u{044c}\u{0437}\u{043e}\u{0432}\u{0430}\u{0442}\u{0435}\u{043b}\u{044f} \u{0441}\u{0438}\u{0441}\u{0442}\u{0435}\u{043c} \u{044d}\u{043b}\u{0435}\u{043a}\u{0442}\u{0440}\u{043e}\u{043d}\u{043d}\u{043e}\u{0433}\u{043e} \u{043f}\u{0440}\u{0430}\u{0432}\u{0438}\u{0442}\u{0435}\u{043b}\u{044c}\u{0441}\u{0442}\u{0432}\u{0430}",
                "Rostelecom"
            ))
            .is_none()
        );
    }
}
