//! Canonical English string catalog for the TUI.

/// Returns the English string for `key`, if known.
#[expect(
    clippy::too_many_lines,
    clippy::match_same_arms,
    reason = "flat translation lookup table"
)]
pub(super) fn lookup(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navigation
        "nav.updates" => "Updates",
        "nav.system" => "System",
        "nav.apps" => "Apps",
        "nav.cleanup" => "Cleanup",
        "nav.activity" => "Activity",
        "nav.undo" => "Undo",
        "nav.doctor" => "Doctor",
        "nav.settings" => "Settings",
        "nav.selfUpdate" => "Update {version}",
        "nav.wslScan" => "WSL2 scan",

        // Phases
        "phase.checking" => "checking",
        "phase.ready" => "ready",
        "phase.installing" => "installing",
        "phase.uninstalling" => "uninstalling",
        "phase.cleaning" => "cleaning",
        "phase.maintaining" => "maintaining",
        "phase.fixing" => "fixing",
        "phase.planning" => "planning",

        // Toolbar
        "toolbar.searchHint" => "/ Search",
        "toolbar.providerAll" => "Provider: All",
        "toolbar.providerPrefix" => "Provider",
        "toolbar.groupFlat" => "Flat",
        "toolbar.groupProvider" => "By provider",

        // Provider labels
        "provider.windowsUpdate" => "Windows Update",
        "provider.macosUpdate" => "macOS Update",
        "provider.firmware" => "Firmware",
        "provider.flatpakRuntime" => "Flatpak runtime",

        // Updates
        "updates.meta" => "{active} active, {skipped} skipped",
        "updates.metaFiltered" => "{visible} shown · {active} active, {skipped} skipped",
        "updates.emptyAll" => "Everything is up to date for the configured providers.",
        "updates.emptyFilter" => "No updates match the current filter.",
        "updates.skippedGroup" => "Skipped",
        "updates.wslGroup" => "WSL2",
        "updates.colApp" => "Application",
        "updates.colInstalled" => "Installed",
        "updates.colAvailable" => "Available",
        "updates.colProvider" => "Provider",
        "updates.colState" => "State",
        "updates.stateActive" => "active",
        "updates.stateSkipped" => "skipped",
        "updates.scanTitle" => "Checking for updates",
        "updates.installingTitle" => "Installing updates",
        "updates.uninstallingTitle" => "Uninstalling applications",
        "updates.updateNow" => "Update",
        "updates.skip" => "Skip",
        "updates.restore" => "Restore",
        "update.bump.major" => "MAJOR",
        "update.bump.minor" => "minor",
        "update.bump.patch" => "patch",

        // System
        "system.emptyAll" => "No system updates are available.",

        // Apps
        "apps.subAll" => "All",
        "apps.subUpToDate" => "Up to date",
        "apps.subWsl" => "WSL2",
        "apps.subUnmanaged" => "No source",
        "apps.empty" => "No applications match the current filter.",
        "apps.colVersion" => "Version",
        "apps.colSource" => "Source",
        "apps.colKind" => "Kind",
        "apps.kindUpToDate" => "up to date",
        "apps.kindWslUpdate" => "WSL update",
        "apps.kindWslPackage" => "WSL package",
        "apps.subSystem" => "System",
        "apps.kindSystemUpdate" => "System update",
        "apps.kindSystemPackage" => "System package",
        "apps.kindNoSource" => "no source",
        "apps.uninstall" => "Uninstall",
        "apps.findSource" => "Find source",
        "apps.details" => "Details",

        // Cleanup
        "cleanup.subLeftovers" => "Leftovers",
        "cleanup.subMaintenance" => "Source cleanup",
        "cleanup.emptyLeftovers" => "No leftovers found. Your system looks clean.",
        "cleanup.emptyMaintenance" => "No source cleanup actions available.",
        "cleanup.loadingMaintenance" => "Scanning source caches...",
        "cleanup.colName" => "Name",
        "cleanup.colKind" => "Kind",
        "cleanup.colRisk" => "Risk",
        "cleanup.colSize" => "Size",
        "cleanup.colReason" => "Reason",
        "cleanup.colAction" => "Action",
        "cleanup.colDetail" => "Command / paths",
        "cleanup.reclaimable" => "reclaimable",
        "cleanup.clean" => "Clean",
        "cleanup.run" => "Run",
        "cleanup.admin" => "admin",
        "cleanup.kind.orphanedApp" => "Orphaned app",
        "cleanup.kind.brokenShortcut" => "Broken shortcut",
        "cleanup.kind.wslResidual" => "WSL residual",
        "cleanup.kind.wslOrphaned" => "WSL orphaned",
        "cleanup.kind.orphanedAutostart" => "Orphaned autostart",
        "cleanup.kind.orphanedData" => "Orphaned data",
        "cleanup.kind.linuxResidual" => "Linux config leftover",
        "cleanup.kind.linuxOrphaned" => "Linux orphaned",
        "cleanup.risk.safe" => "safe",
        "cleanup.risk.review" => "review",
        "cleanup.risk.risky" => "risky",

        // Activity
        "activity.empty" => "No recorded operations yet.",
        "activity.colTime" => "Time",
        "activity.colAction" => "Action",
        "activity.colResult" => "Result",
        "activity.colName" => "Name",
        "activity.colDetail" => "Detail",
        "activity.ok" => "ok",
        "activity.failed" => "failed",

        // Inspector
        "inspector.title" => "INSPECTOR",
        "inspector.overview" => "OVERVIEW",
        "inspector.statPending" => "Pending",
        "inspector.statUpToDate" => "Up to date",
        "inspector.statReclaimable" => "Reclaimable",
        "inspector.statNoSource" => "No source",
        "inspector.providers" => "Active providers",
        "inspector.installed" => "Installed",
        "inspector.available" => "Available",
        "update.restartPending" => "restart pending",
        "update.restartRequired" => "restart required",
        "inspector.restartPendingNote" => "Installed — restart your computer to finish.",
        "inspector.released" => "Released",
        "inspector.package" => "Package ID",
        "inspector.provider" => "Provider",
        "inspector.source" => "Source",
        "inspector.publisher" => "Publisher",
        "inspector.bundleId" => "Bundle ID",
        "inspector.path" => "Path",
        "inspector.cli" => "CLI",
        "inspector.reason" => "Reason",
        "inspector.detail" => "Detail",
        "inspector.command" => "Command",
        "inspector.releaseNotes" => "Release notes",
        "inspector.noNotes" => "No release notes provided.",
        "inspector.hintsUpdate" => {
            "[u] Update  [i] Skip  [o] Open URL  [y] Copy CLI  [x] Uninstall"
        }
        "inspector.hintsSkipped" => "[i] Restore  [o] Open URL  [y] Copy CLI",
        "inspector.hintsApp" => "[x] Uninstall  [e] Reveal path  [Enter/n] Details",
        "inspector.hintsUnmanaged" => "[Enter/l] Find update source  [e] Reveal path",
        "inspector.hintsLeftover" => "[u] Clean  [e] Reveal path  [Enter/n] Details",
        "inspector.hintsMaintenance" => "[u] Run action  [Enter/n] Details",
        "inspector.hintsActivity" => "[Enter/n] Full detail  [L] Session log",

        // Doctor
        "doctor.title" => "Environment Diagnostics",
        "doctor.statusOk" => "ok",
        "doctor.statusWarn" => "warn",
        "doctor.statusFail" => "fail",
        "doctor.hint" => "f fix safe issues   r recheck   Esc close",
        "doctor.errorsHeading" => "Provider errors from last check",

        // Settings
        "settings.title" => "Settings",
        "settings.hint" => "j/k move   Enter/Space activate   Esc close",
        "settings.sectionAppearance" => "Appearance & Input",
        "settings.sectionGithub" => "GitHub Account",
        "settings.sectionSync" => "Profile Sync (Gist)",
        "settings.sectionSchedule" => "Daily Scheduler",
        "settings.selfUpdate" => "Check for updates",
        "settings.theme" => "Theme",
        "settings.theme.terminal" => "Terminal (ANSI)",
        "settings.theme.oneDark" => "One Dark",
        "settings.theme.oneLight" => "One Light",
        "settings.iconColor" => "Icon color",
        "settings.iconColor.auto" => "Auto (mono)",
        "settings.iconColor.mint" => "Mint",
        "settings.iconColor.coral" => "Coral",
        "settings.iconColor.blue" => "Blue",
        "settings.language" => "Language",
        "settings.lang.system" => "System",
        "settings.lang.native" => "English",
        "settings.mouse" => "Mouse support",
        "settings.on" => "On",
        "settings.off" => "Off",
        "settings.githubStatus" => "Status",
        "settings.githubNotSignedIn" => "Not signed in",
        "settings.githubDeviceLogin" => "Sign in with GitHub (Device Flow)",
        "settings.githubPatLogin" => "Use personal access token (PAT)",
        "settings.githubLogout" => "Sign out",
        "settings.syncStatus" => "Sync",
        "settings.syncDisabled" => "Disabled",
        "settings.syncEnable" => "Enable GitHub Gist sync",
        "settings.syncLink" => "Link existing Gist ID / URL",
        "settings.syncNow" => "Sync now",
        "settings.syncDisconnect" => "Disconnect Gist",
        "settings.syncDelete" => "Delete Gist on GitHub",
        "settings.scheduleStatus" => "Status",
        "settings.scheduleEnableNotify" => "Enable daily 09:00 (notify)",
        "settings.scheduleEnableAuto" => "Enable daily 09:00 (auto)",
        "settings.scheduleDisable" => "Disable scheduler",

        // Modals & Overlays
        "modal.confirm" => "Confirm",
        "modal.confirmHint" => "y / Enter confirm    n / Esc cancel",
        "modal.uninstallTitle" => "Uninstall Preview",
        "modal.uninstallSelected" => "Selected to remove: {size}",
        "modal.uninstallHint" => {
            "j/k move  Space toggle item  a all/none  Enter uninstall  Esc cancel"
        }
        "modal.quarantineTitle" => "Quarantine / Undo Cleanup",
        "modal.quarantineEmpty" => "Quarantine is empty. Nothing to restore.",
        "modal.quarantineHint" => "j/k move   Enter restore selected   Esc close",
        "modal.helpTitle" => "Keyboard & Mouse Shortcuts",
        "modal.logTitle" => "Session Operation Log",
        "modal.learnSearching" => "Searching GitHub & package managers...",
        "modal.learnPreviewing" => "Checking repository releases...",
        "selfUpdate.title" => "Self-update",
        "selfUpdate.currentVersion" => "Current version: {version}",
        "selfUpdate.targetVersion" => "New version: {version}",
        "selfUpdate.asset" => "Asset: {name}",
        "selfUpdate.assetSize" => "Size: {size}",
        "selfUpdate.published" => "Published: {date}",
        "selfUpdate.checking" => "Checking for updates...",
        "selfUpdate.available" => "A new cpc release is ready to install.",
        "selfUpdate.upToDate" => "cpc is up to date.",
        "selfUpdate.downloading" => "Downloading {version}: {downloaded} / {total}",
        "selfUpdate.downloadingUnknown" => "Downloading {version}: {downloaded}",
        "selfUpdate.installing" => "Installing cpc {version}...",
        "selfUpdate.installed" => "Installed cpc {version}. Restart cpc to use the new binary.",
        "selfUpdate.error" => "Error: {error}",
        "selfUpdate.hintChecking" => "r re-check   Esc close",
        "selfUpdate.hintAvailable" => "Enter / i download & install   r re-check   Esc close",
        "selfUpdate.hintBusy" => "Download and installation in progress — please wait",

        // Action bar & banners
        "bar.selected" => "{n} selected",
        "bar.mouseOff" => "mouse off: press s to enable",
        "help.body" => {
            "Navigation:\n  1-5 / Tab / Shift+Tab   Switch sections (Updates, System, Apps, Cleanup, Activity)\n  j/k or Up/Down          Move cursor\n  J/K                     Scroll right Inspector\n  [ / ] or Left/Right     Switch Apps and Cleanup sub-tabs\n  I                       Toggle right Inspector\n\nFiltering & Grouping:\n  / or Ctrl+K             Live search (Enter applies, Esc clears)\n  p                       Cycle provider filter\n  g                       Toggle Flat / By-provider grouping (Updates, System)\n\nActions:\n  Space / a               Toggle row / toggle all visible selectable rows\n  u                       Install updates / Clean leftovers / Run maintenance\n  x                       Uninstall selected or highlighted application(s) (Updates, Apps)\n  i                       Skip or restore update (Updates)\n  Enter / n               Details, release notes, toggle group, Find source (unmanaged)\n  o / y                   Open release URL / copy CLI command (Updates, System)\n  e                       Reveal install path (Apps, Cleanup leftovers)\n  r / R                   Refresh check / retry failed updates\n\nTools & Modals:\n  z                       Quarantine / Undo cleanup picker\n  d                       Environment diagnostics (Doctor) & auto-fix\n  s                       Settings (Theme, Language, Mouse, GitHub, Gist, Scheduler)\n  U                       Check for updates / open self-update modal\n  L                       Session operation log\n  ?                       This help\n  q / Ctrl+C              Quit (Esc/c cancels an active operation)\n\nMouse:\n  Click Rail, tabs, rows, checkboxes and action bar buttons.\n  Wheel scrolls lists, Inspector and open modal lists.\n  Click outside a non-destructive modal to close it.\n  Hold Shift/Option while dragging to select terminal text."
        }

        "bar.helpHint" => {
            "1-5 nav  j/k move  Space select  / search  p provider  g group  d doctor  s settings  ? help  q quit"
        }
        "banner.blockers" => "Blocked by {list} — press c to close & retry",
        "banner.syncError" => "Profile sync failed: {error}",
        "banner.selfUpdate" => "Update available: {version} — press U",
        "banner.providerErrors" => "{n} provider error(s) — press d for details, r to retry",
        "banner.failedUpdates" => "{n} update(s) failed — press R to retry failed, 4 for Activity",
        "banner.failedOperations" => "{n} operation(s) failed — press L for the session log",
        "banner.interrupted" => "Previous {kind} batch was interrupted ({done}/{total} done)",
        "banner.mouseUnavailable" => {
            "Mouse capture unavailable: {error} — use the keyboard or toggle mouse in Settings"
        }

        _ => return None,
    })
}
