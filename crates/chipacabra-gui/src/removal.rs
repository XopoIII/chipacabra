//! Uninstall preview and cleanup commands shared with the webview.
//!
//! Platform planning and execution live in `chipacabra-app`; this module maps
//! the shared plans to the localized view models expected by the webview and
//! keeps the Tauri-specific elevated helper orchestration.

pub(crate) mod batch;
mod helper;
mod leftovers_cleanup;
pub(crate) mod single;
#[cfg(target_os = "macos")]
mod views;

use std::path::Path;

#[cfg(not(target_os = "macos"))]
use chipacabra_app::UninstallPlan;
use chipacabra_app::cleanup::LeftoverChoice;
#[cfg(not(target_os = "macos"))]
use chipacabra_core::i18n::TextMessage;
use chipacabra_core::model::AppUpdate;
#[cfg(not(target_os = "macos"))]
use serde::Serialize;
use tauri::{AppHandle, State};

#[cfg(target_os = "macos")]
pub(crate) use views::UninstallPlanView;

pub(crate) use chipacabra_app::{LeftoverBatchSummary, LeftoverSummary, UninstallSummary};

use crate::AppState;

/// Finds a cached update, skipped update or up-to-date app by its key.
fn cached_update(state: &State<'_, AppState>, key: &str) -> Result<AppUpdate, String> {
    state.find_uninstall_target(key)
}

/// Cleans one orphaned uninstall entry, broken shortcut or WSL leftover.
#[tauri::command]
pub(crate) async fn clean_leftover(id: String, app: AppHandle) -> Result<LeftoverSummary, String> {
    leftovers_cleanup::clean_leftover(id, app).await
}

/// Cleans several leftovers sequentially with progress and cancellation.
#[tauri::command]
pub(crate) async fn clean_leftovers(
    items: Vec<LeftoverChoice>,
    app: AppHandle,
) -> Result<LeftoverBatchSummary, String> {
    leftovers_cleanup::clean_leftovers(items, app).await
}

/// Preview of a non-macOS uninstall.
#[cfg(not(target_os = "macos"))]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortablePlanView {
    /// Display name.
    name: String,
    /// Bundle identifier, always absent outside macOS.
    bundle_id: Option<String>,
    /// Install location, when known.
    bundle_path: Option<String>,
    /// Uninstall method.
    method: String,
    /// Keyed translation of the uninstall method.
    method_message: TextMessage,
    /// Native command preview.
    command: Option<String>,
    /// There is no selectable leftover checklist outside macOS.
    items: Vec<serde_json::Value>,
    /// Whether administrator authorisation is requested in the preview.
    admin_required: bool,
    /// General notes.
    notes: Vec<String>,
    /// Keyed translations of the general notes.
    note_messages: Vec<TextMessage>,
    /// Whether leftovers are cleaned up automatically after uninstalling.
    auto_cleanup: bool,
}

/// Maps a method description to its translation key.
#[cfg(not(target_os = "macos"))]
fn method_message(plan: &UninstallPlan, update: &AppUpdate) -> TextMessage {
    let method = plan.method.clone();
    let key = if plan.method.starts_with("WSL package") {
        "uninstall.method.wslPackage"
    } else if plan.method.starts_with("Linux package") {
        "uninstall.method.linuxPackage"
    } else if plan.method == "Flatpak application" {
        "uninstall.method.flatpak"
    } else if plan.method == "Snap package" {
        "uninstall.method.snap"
    } else if plan.method == "Desktop entry cleanup" {
        "uninstall.method.desktopEntry"
    } else if plan.method == "Manual removal" {
        "uninstall.method.manual"
    } else if plan.method.ends_with(" package") {
        if update.provider == "scoop" {
            "uninstall.method.scoop"
        } else {
            "uninstall.method.providerPackage"
        }
    } else {
        match plan.method.as_str() {
            "Scoop package" => "uninstall.method.scoop",
            "Chocolatey package" => "uninstall.method.chocolatey",
            "MacPorts port" => "uninstall.method.macports",
            "Windows driver package" => "uninstall.method.driverPackage",
            "Hide Windows Update driver offer" => "uninstall.method.hideDriverOffer",
            "Windows uninstaller" => "uninstall.method.windowsUninstaller",
            "Install directory cleanup" => "uninstall.method.installDirCleanup",
            "brew" => "uninstall.method.brew",
            "cask" => "uninstall.method.cask",
            "appstore" => "uninstall.method.appstore",
            "pkg" => "uninstall.method.pkg",
            "manual" => "uninstall.appBundle",
            _ => "",
        }
    };
    let mut message = TextMessage::new(key, &method);
    if key == "uninstall.method.wslPackage"
        && let Some(manager) = plan
            .method
            .strip_prefix("WSL package (")
            .and_then(|rest| rest.strip_suffix(')'))
    {
        message = message.with_param("manager", manager);
    }
    if key == "uninstall.method.linuxPackage"
        && let Some(manager) = plan
            .method
            .strip_prefix("Linux package (")
            .and_then(|rest| rest.strip_suffix(')'))
    {
        message = message.with_param("manager", manager);
    }
    if key == "uninstall.method.providerPackage" {
        message = message.with_param("provider", update.provider.clone());
    }
    message
}

/// Maps one plan note to a keyed translation message.
#[cfg(not(target_os = "macos"))]
fn note_message(note: &str) -> TextMessage {
    let key = if note == "No application bundle was found on disk" {
        "uninstall.note.noBundle"
    } else if note.starts_with("Homebrew cask ") && note.ends_with(" has no zap entries") {
        return TextMessage::new("uninstall.note.noZap", note).with_param(
            "token",
            note.trim_start_matches("Homebrew cask ")
                .trim_end_matches(" has no zap entries"),
        );
    } else if note.starts_with("The package is removed with its language package manager") {
        "uninstall.note.languageEcosystem"
    } else if note.starts_with("The package is removed with Scoop") {
        "uninstall.note.scoop"
    } else if note.starts_with("The package is removed with Chocolatey") {
        "uninstall.note.chocolatey"
    } else if note.starts_with("The port is removed with MacPorts") {
        "uninstall.note.macports"
    } else if note.starts_with("Removing the driver package") {
        "uninstall.note.driverPackage"
    } else if note.starts_with("No installed third-party driver") {
        "uninstall.note.driverOffer"
    } else if note.starts_with("Administrator authorisation will be requested") {
        "uninstall.note.adminConfirm"
    } else if note.starts_with("The uninstaller runs and leftover") {
        "uninstall.note.autoCleanup"
    } else if note.starts_with("The package is removed inside the ") {
        let distro = note
            .trim_start_matches("The package is removed inside the ")
            .split_whitespace()
            .next()
            .unwrap_or_default();
        return TextMessage::new("uninstall.note.wslPackage", note)
            .with_param("distro", distro.to_owned());
    } else {
        ""
    };
    TextMessage::new(key, note)
}

/// Builds the preview for platforms without a selectable leftover checklist.
#[cfg(all(test, not(target_os = "macos")))]
pub(crate) fn portable_plan(update: &AppUpdate) -> Result<PortablePlanView, String> {
    let plan =
        chipacabra_app::removal::plan_uninstall(update).map_err(|error| error.to_string())?;
    Ok(portable_from_app(update, plan))
}

/// Converts a shared plan into the non-macOS webview view.
#[cfg(not(target_os = "macos"))]
fn portable_from_app(update: &AppUpdate, plan: UninstallPlan) -> PortablePlanView {
    let method_message = method_message(&plan, update);
    let note_messages = plan.notes.iter().map(|note| note_message(note)).collect();
    PortablePlanView {
        name: plan.name,
        bundle_id: plan.bundle_id,
        bundle_path: plan.bundle_path,
        method: plan.method,
        method_message,
        command: plan.command,
        items: Vec::new(),
        admin_required: plan.admin_required,
        notes: plan.notes,
        note_messages,
        auto_cleanup: plan.auto_cleanup,
    }
}

/// Builds the uninstall preview for one offered application.
#[tauri::command]
pub(crate) async fn plan_uninstall(
    key: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let update = cached_update(&state, &key)?;
    tauri::async_runtime::spawn_blocking(move || plan_for_update(&update))
        .await
        .map_err(|error| format!("uninstall plan task failed: {error}"))?
}

/// Synchronous uninstall plan builder shared by single and batch previews.
pub(super) fn plan_for_update(update: &AppUpdate) -> Result<serde_json::Value, String> {
    let plan =
        chipacabra_app::removal::plan_uninstall(update).map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    {
        serde_json::to_value(UninstallPlanView::from_plan(plan, update))
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        serde_json::to_value(portable_from_app(update, plan))
            .map_err(|error| format!("cannot serialize uninstall plan: {error}"))
    }
}

/// Entry point for the elevated uninstall helper process.
pub(crate) fn run_uninstall_helper(path: &Path) -> i32 {
    helper::run_helper(path)
}

/// Runs the platform uninstall implementation and builds its summary.
pub(super) fn run_uninstall(
    update: &AppUpdate,
    selected: Option<Vec<String>>,
) -> Result<UninstallSummary, String> {
    chipacabra_app::removal::execute_platform_uninstall(update, selected)
        .map_err(|error| error.to_string())
}
