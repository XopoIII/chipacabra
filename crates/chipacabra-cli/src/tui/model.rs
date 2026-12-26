//! Shared state, modal, worker-event and mouse hit-test types for the TUI.

use chipacabra_app::cleanup::LeftoverChoice;
use chipacabra_app::settings::SyncInfo;
use chipacabra_app::{
    AppEvent, BatchUninstallPlan, CheckResults, DoctorFixReport, InstallSummary,
    LeftoverBatchSummary, MaintenanceSummary, UninstallBatchSummary,
};
use chipacabra_core::automation::ScheduleStatus;
use chipacabra_core::brand::IconColor;
use chipacabra_core::doctor::Check;
use chipacabra_core::gist_sync::{GistSummary, GistSyncReport};
use chipacabra_core::github_device::{DeviceLogin, GithubStatus};
use chipacabra_core::maintenance::MaintenanceAction;
use chipacabra_core::matching::RepoMatch;
use chipacabra_core::ops::PackageCandidate;
use chipacabra_core::providers::github::RepoPreview;
use chipacabra_core::self_update::AvailableUpdate;
use ratatui::layout::Rect;

use super::i18n::{Language, Locale};
use super::theme::ThemeMode;

/// User-adjustable TUI preferences persisted in `gui-settings.json`.
#[derive(Debug, Clone)]
pub(super) struct UiPrefs {
    /// Active color theme.
    pub theme_mode: ThemeMode,
    /// Preferred mascot icon color preset.
    pub icon_color: IconColor,
    /// Preferred interface language.
    pub language: Language,
    /// Resolved concrete locale for rendering.
    pub locale: Locale,
    /// Whether mouse capture is enabled.
    pub mouse_enabled: bool,
    /// Whether mouse capture toggled since the last terminal sync.
    pub mouse_dirty: bool,
}

impl UiPrefs {
    /// Loads preferences from local settings, defaulting to Terminal/System/mouse on.
    pub(super) fn load() -> Self {
        let saved = chipacabra_core::gui_settings::load();
        let theme_mode = saved
            .tui_theme
            .as_deref()
            .map_or(ThemeMode::Terminal, ThemeMode::from_str);
        let icon_color = saved
            .icon_color
            .as_deref()
            .map_or(IconColor::Auto, IconColor::from_key);
        let language = saved
            .tui_language
            .as_deref()
            .map_or(Language::System, Language::from_str);
        let locale = language.resolve();
        let mouse_enabled = saved.tui_mouse.unwrap_or(true);
        Self {
            theme_mode,
            icon_color,
            language,
            locale,
            mouse_enabled,
            mouse_dirty: false,
        }
    }

    /// Persists the current preferences into `gui-settings.json`.
    pub(super) fn save(&self) {
        let mut settings = chipacabra_core::gui_settings::load();
        settings.tui_theme = Some(self.theme_mode.as_str().to_owned());
        settings.icon_color = Some(self.icon_color.as_str().to_owned());
        settings.tui_language = Some(self.language.as_str().to_owned());
        settings.tui_mouse = Some(self.mouse_enabled);
        let _ = chipacabra_core::gui_settings::save(&settings);
    }
}

/// Right Inspector split-pane state.
#[derive(Debug, Clone, Copy)]
pub(super) struct InspectorPane {
    /// Whether the Inspector panel is visible (wide terminals).
    pub visible: bool,
    /// Current vertical scroll offset in lines.
    pub scroll: u16,
}

impl Default for InspectorPane {
    fn default() -> Self {
        Self {
            visible: true,
            scroll: 0,
        }
    }
}

/// Live search filter state.
#[derive(Debug, Clone, Default)]
pub(super) struct FilterState {
    /// Current filter text.
    pub text: String,
    /// Whether keystrokes are currently captured by the filter prompt.
    pub editing: bool,
}

/// Primary navigation sections shown in the Navigation Rail (matching the GUI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// Offered application updates, WSL2 distros and skipped items.
    Updates,
    /// Operating-system updates, drivers, firmware and Flatpak runtimes.
    System,
    /// Installed applications (up to date, WSL2, no update source).
    Apps,
    /// Leftovers and source cache maintenance.
    Cleanup,
    /// Recorded operation history.
    Activity,
}

impl Section {
    /// Primary sections in display order.
    pub(super) const ALL: [Self; 5] = [
        Self::Updates,
        Self::System,
        Self::Apps,
        Self::Cleanup,
        Self::Activity,
    ];

    /// One-based index in the Navigation Rail.
    pub(super) fn number(self) -> usize {
        match self {
            Self::Updates => 1,
            Self::System => 2,
            Self::Apps => 3,
            Self::Cleanup => 4,
            Self::Activity => 5,
        }
    }

    /// Section for a one-based digit key (`1`..=`5`).
    pub(super) fn from_number(number: usize) -> Option<Self> {
        number
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(index).copied())
    }

    /// Next section, wrapping around.
    pub(super) fn next(self) -> Self {
        Self::ALL[self.number() % Self::ALL.len()]
    }

    /// Previous section, wrapping around.
    pub(super) fn previous(self) -> Self {
        Self::ALL[(self.number() + Self::ALL.len() - 2) % Self::ALL.len()]
    }

    /// Localization key for the section title.
    pub(super) fn title_key(self) -> &'static str {
        match self {
            Self::Updates => "nav.updates",
            Self::System => "nav.system",
            Self::Apps => "nav.apps",
            Self::Cleanup => "nav.cleanup",
            Self::Activity => "nav.activity",
        }
    }
}

/// Segmented sub-tabs inside the Apps section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum AppsSubTab {
    /// All application categories together.
    #[default]
    All,
    /// Managed host applications that are up to date.
    UpToDate,
    /// Installed WSL2 packages.
    Wsl,
    /// Applications without a known update source.
    Unmanaged,
}

impl AppsSubTab {
    /// All sub-tabs in display order.
    pub(super) const ALL: [Self; 4] = [Self::All, Self::UpToDate, Self::Wsl, Self::Unmanaged];

    /// Next sub-tab, wrapping around.
    pub(super) fn next(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    /// Previous sub-tab, wrapping around.
    pub(super) fn previous(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Sub-tabs inside the unified Cleanup section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CleanupSubTab {
    /// Orphaned apps, shortcuts, autostart, data leftovers.
    #[default]
    Leftovers,
    /// Source caches, old packages, temp/log maintenance actions.
    Maintenance,
}

impl CleanupSubTab {
    /// Toggles between Leftovers and Maintenance.
    pub(super) fn toggle(self) -> Self {
        match self {
            Self::Leftovers => Self::Maintenance,
            Self::Maintenance => Self::Leftovers,
        }
    }
}

/// Grouping mode for the Updates list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum GroupMode {
    /// Single flat list of updates.
    #[default]
    Flat,
    /// Collapsible groups by provider.
    ByProvider,
}

impl GroupMode {
    /// Toggles between flat and provider-grouped modes.
    pub(super) fn toggle(self) -> Self {
        match self {
            Self::Flat => Self::ByProvider,
            Self::ByProvider => Self::Flat,
        }
    }
}

/// What the TUI is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// A provider check is running.
    Checking,
    /// Idle and ready for input.
    Ready,
    /// Updates are being installed.
    Installing,
    /// Applications are being uninstalled.
    Uninstalling,
    /// Leftovers or quarantine restore are running.
    Cleaning,
    /// Maintenance actions are running.
    Maintaining,
    /// Diagnostics fixes are running.
    Fixing,
    /// Preparing an uninstall preview plan in the background.
    Planning,
}

/// One destructive action waiting for confirmation.
#[derive(Debug)]
pub(super) enum PendingAction {
    /// Clean selected leftovers.
    Clean { items: Vec<LeftoverChoice> },
    /// Run selected maintenance actions.
    Maintenance { actions: Vec<(String, String)> },
    /// Run safe doctor fixes.
    DoctorFix,
    /// Delete the linked GitHub Gist remotely and locally.
    DeleteGist,
}

/// Confirmation modal state.
#[derive(Debug)]
pub(super) struct ConfirmState {
    /// Question shown to the user.
    pub prompt: String,
    /// Action executed on confirmation.
    pub action: PendingAction,
}

/// Scrollable text overlay for details, logs, release notes and help.
#[derive(Debug, Clone)]
pub(super) struct DetailOverlay {
    /// Popup title including key hints.
    pub title: String,
    /// Lines of text.
    pub lines: Vec<String>,
    /// Current vertical scroll offset.
    pub scroll: u16,
}

/// Quarantine / Undo picker modal state.
#[derive(Debug, Clone)]
pub(super) struct QuarantineModal {
    /// Available quarantine entries, newest first.
    pub entries: Vec<chipacabra_core::quarantine::Manifest>,
    /// Highlighted row index.
    pub cursor: usize,
}

/// Environment diagnostics (Doctor) modal state.
#[derive(Debug, Clone)]
pub(super) struct DoctorModal {
    /// Highlighted check index.
    pub cursor: usize,
    /// Last fix report, when `f` has been run.
    pub last_report: Option<DoctorFixReport>,
}

/// Result of one background mutating operation.
#[derive(Debug)]
pub(super) enum OperationResult {
    /// Install batch summary.
    Install(InstallSummary),
    /// Uninstall batch summary.
    Uninstall(UninstallBatchSummary),
    /// Leftover cleanup summary.
    Cleanup(LeftoverBatchSummary),
    /// Maintenance summaries and failures.
    Maintenance {
        summaries: Vec<MaintenanceSummary>,
        errors: Vec<String>,
    },
    /// Doctor fix report.
    Doctor(DoctorFixReport),
    /// Undo report.
    Undo(chipacabra_core::quarantine::UndoReport),
}

/// Events sent by background worker threads.
#[derive(Debug)]
pub(super) enum WorkerEvent {
    /// Host provider check finished.
    Checked(Result<CheckResults, String>),
    /// Background WSL2 check progress.
    WslProgress { label: String, percent: u8 },
    /// Background WSL2 check finished.
    WslChecked(Result<CheckResults, String>),
    /// Background doctor checks finished.
    DoctorLoaded(Vec<Check>),
    /// Background maintenance plan finished.
    MaintenanceLoaded(Vec<MaintenanceAction>),
    /// Background uninstall preview plan finished.
    UninstallPlanned(Result<Vec<BatchUninstallPlan>, String>),
    /// Background Find Source search finished.
    LearnSearched {
        app_name: String,
        matches: Result<Vec<RepoMatch>, String>,
        packages: Vec<PackageCandidate>,
    },
    /// Background repository release preview finished.
    LearnPreviewed {
        app_name: String,
        repo: String,
        preview: Result<RepoPreview, String>,
    },
    /// Settings status loaded (GitHub + Sync + Scheduler).
    SettingsLoaded {
        github: GithubStatus,
        sync: SyncInfo,
        schedule: ScheduleStatus,
    },
    /// GitHub Device Flow code received.
    GithubDeviceStarted(Result<DeviceLogin, String>),
    /// GitHub auth updated (Device Flow / PAT / logout).
    GithubUpdated(Result<GithubStatus, String>),
    /// Private Gist list loaded.
    GistsLoaded(Result<Vec<GistSummary>, String>),
    /// Gist sync action completed.
    SyncCompleted(Result<GistSyncReport, String>),
    /// Gist disconnect or delete completed.
    SyncInfoUpdated(Result<SyncInfo, String>),
    /// Scheduler action completed.
    ScheduleUpdated(Result<(String, ScheduleStatus), String>),
    /// Background self-update check finished.
    SelfUpdateChecked(Result<Option<AvailableUpdate>, String>),
    /// Background self-update download progress.
    SelfUpdateProgress {
        /// Bytes downloaded so far.
        downloaded: u64,
        /// Total archive size when known.
        total: Option<u64>,
    },
    /// Background self-update install finished.
    SelfUpdateInstalled(Result<(), String>),
    /// Mid-operation progress or item result.
    Event(AppEvent),
    /// A mutating operation finished.
    Finished(OperationResult),
    /// A background operation failed before finishing.
    Failed(String),
}

/// Interactive UI region recorded during frame rendering for mouse hit-testing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HitTarget {
    /// Primary Navigation Rail item.
    Nav(Section),
    /// Rail Undo button.
    Undo,
    /// Rail Doctor button.
    Doctor,
    /// Rail Settings button.
    Settings,
    /// Rail self-update action.
    SelfUpdate,
    /// Toolbar search box.
    Search,
    /// Toolbar provider filter button.
    ProviderFilter,
    /// Toolbar group mode toggle button.
    GroupToggle,
    /// Toolbar refresh button.
    Refresh,
    /// Apps segmented sub-tab.
    AppsSubTab(AppsSubTab),
    /// Cleanup sub-tab.
    CleanupSubTab(CleanupSubTab),
    /// Visible list row at index.
    Row(usize),
    /// Checkbox on visible list row at index.
    RowCheck(usize),
    /// Primary action bar button (Update / Uninstall / Clean / Run).
    PrimaryAction,
    /// Secondary action bar button (Skip / Find Source / Undo).
    SecondaryAction,
    /// Tertiary action bar button (Uninstall in Updates).
    TertiaryAction,
}

/// Collection of clickable regions for the most recently drawn frame.
#[derive(Debug, Default, Clone)]
pub(super) struct HitMap {
    /// Main list rectangle (for mouse wheel scrolling).
    pub list_area: Rect,
    /// Inspector rectangle (for mouse wheel scrolling).
    pub inspector_area: Rect,
    /// Topmost modal popup rectangle.
    pub modal_area: Rect,
    /// Ordered hit regions; last-registered wins on overlap.
    pub targets: Vec<(Rect, HitTarget)>,
}

impl HitMap {
    /// Clears all regions before drawing a new frame.
    pub(super) fn clear(&mut self) {
        self.list_area = Rect::default();
        self.inspector_area = Rect::default();
        self.modal_area = Rect::default();
        self.targets.clear();
    }

    /// Registers one clickable region.
    pub(super) fn push(&mut self, rect: Rect, target: HitTarget) {
        if rect.width > 0 && rect.height > 0 {
            self.targets.push((rect, target));
        }
    }

    /// Finds the topmost target at `(column, row)`.
    pub(super) fn hit(&self, column: u16, row: u16) -> Option<&HitTarget> {
        self.targets
            .iter()
            .rev()
            .find(|(rect, _)| contains(*rect, column, row))
            .map(|(_, target)| target)
    }
}

/// Whether `(column, row)` lies inside `rect`.
pub(super) fn contains(rect: Rect, column: u16, row: u16) -> bool {
    column >= rect.x
        && column < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}
