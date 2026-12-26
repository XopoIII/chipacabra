//! Test-only state setters used by the headless TUI screenshot exporter.

use chipacabra_app::CheckResults;
use chipacabra_app::settings::SyncInfo;
use chipacabra_core::automation::ScheduleStatus;
use chipacabra_core::doctor::Check;
use chipacabra_core::github_device::GithubStatus;
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::quarantine::Manifest;
use chipacabra_core::state::HistoryEntry;

use super::App;
use super::settings::{SettingsModal, SettingsSubMode};
use crate::tui::i18n::{Language, Locale};
use crate::tui::model::{AppsSubTab, CleanupSubTab, GroupMode, Section, WorkerEvent};
use crate::tui::theme::ThemeMode;

impl App {
    /// Seeds deterministic demo data and preferences for screenshot rendering.
    pub(in crate::tui) fn seed_screenshot_state(
        &mut self,
        results: CheckResults,
        maintenance: Vec<MaintenanceAction>,
        doctor: Vec<Check>,
        quarantine: Vec<Manifest>,
        history: Vec<HistoryEntry>,
    ) {
        self.workers_enabled = false;
        self.interrupted = None;
        self.mouse_error = None;
        self.prefs.mouse_enabled = true;
        self.prefs.icon_color = chipacabra_core::brand::IconColor::Mint;
        self.apply_event(WorkerEvent::Checked(Ok(results)));
        self.maintenance_actions = maintenance;
        self.maintenance_loading = false;
        self.doctor_checks = doctor;
        self.quarantine = quarantine;
        self.history = history;
        self.inspector.visible = true;
        self.inspector.scroll = 0;
    }

    /// Switches theme and locale for one screenshot frame.
    pub(in crate::tui) fn set_screenshot_theme_locale(&mut self, theme: ThemeMode, locale: Locale) {
        self.prefs.theme_mode = theme;
        self.prefs.locale = locale;
        self.prefs.language = match locale {
            Locale::En => Language::En,
            Locale::Ru => Language::Ru,
            Locale::Zh => Language::Zh,
        };
    }

    /// Configures active section, sub-tabs, cursor and modals for one shot.
    pub(in crate::tui) fn set_screenshot_view(
        &mut self,
        section: Section,
        apps_sub: AppsSubTab,
        cleanup_sub: CleanupSubTab,
        group_mode: GroupMode,
        cursor: usize,
    ) {
        self.section = section;
        self.apps_sub_tab = apps_sub;
        self.cleanup_sub_tab = cleanup_sub;
        self.group_mode = group_mode;
        self.settings_modal = None;
        self.doctor_modal = None;
        self.quarantine_modal = None;
        self.detail = None;
        self.confirm = None;
        self.cursors[section.number().saturating_sub(1)] = cursor;
        self.inspector.scroll = 0;
    }

    /// Marks specific update keys as checked for visual clarity in screenshots.
    pub(in crate::tui) fn set_screenshot_selected_updates(&mut self, keys: Vec<String>) {
        self.update_selected = keys.into_iter().collect();
    }

    /// Marks specific leftover ids as checked for visual clarity in screenshots.
    pub(in crate::tui) fn set_screenshot_selected_leftovers(&mut self, ids: Vec<String>) {
        self.leftover_selected = ids.into_iter().collect();
    }

    /// Opens the Settings modal populated with deterministic demo status.
    pub(in crate::tui) fn open_screenshot_settings(
        &mut self,
        github: GithubStatus,
        sync: SyncInfo,
        schedule: ScheduleStatus,
    ) {
        self.settings_modal = Some(SettingsModal {
            cursor: 0,
            mode: SettingsSubMode::List,
            github: Some(github),
            sync: Some(sync),
            schedule: Some(schedule),
            busy: false,
            message: None,
            device_context: None,
        });
    }
}
