//! Settings modal state and key handling (Theme, Language, Mouse, GitHub, Gist Sync, Scheduler).

use chipacabra_app::OperationContext;
use chipacabra_app::settings::SyncInfo;
use chipacabra_core::automation::{ScheduleMode, ScheduleStatus};
use chipacabra_core::gist_sync::GistSummary;
use chipacabra_core::github_device::{DeviceLogin, GithubStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{ConfirmState, PendingAction};
use crate::tui::worker;

/// One interactive row in the Settings modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tui) enum SettingsItem {
    SelfUpdate,
    Theme,
    IconColor,
    Language,
    Mouse,
    GithubDeviceLogin,
    GithubPatLogin,
    GithubLogout,
    SyncEnable,
    SyncLink,
    SyncNow,
    SyncDisconnect,
    SyncDelete,
    ScheduleNotify,
    ScheduleAuto,
    ScheduleDisable,
}

/// Sub-dialog inside Settings (PAT input, Gist link input, or Device Flow waiting).
#[derive(Debug, Clone)]
pub(in crate::tui) enum SettingsSubMode {
    /// Normal list navigation.
    List,
    /// Entering a GitHub personal access token (masked on screen).
    PatInput { input: String },
    /// Waiting for GitHub OAuth Device Flow approval in browser.
    DeviceFlow { login: DeviceLogin },
    /// Entering or picking a Gist id/URL to link.
    GistLink {
        input: String,
        gists: Vec<GistSummary>,
        cursor: usize,
    },
}

/// State of the Settings modal.
#[derive(Debug, Clone)]
pub(in crate::tui) struct SettingsModal {
    /// Highlighted row index.
    pub cursor: usize,
    /// Sub-mode (list or inline prompt).
    pub mode: SettingsSubMode,
    /// Current GitHub auth status, when loaded.
    pub github: Option<GithubStatus>,
    /// Current Gist sync info, when loaded.
    pub sync: Option<SyncInfo>,
    /// Current scheduler status, when loaded.
    pub schedule: Option<ScheduleStatus>,
    /// Whether a settings background action is running.
    pub busy: bool,
    /// Inline feedback or error message.
    pub message: Option<String>,
    /// Cancellation handle for active Device Flow polling.
    pub device_context: Option<OperationContext>,
}

impl SettingsModal {
    /// Creates a fresh Settings modal before background status finishes loading.
    pub(super) fn new() -> Self {
        Self {
            cursor: 0,
            mode: SettingsSubMode::List,
            github: None,
            sync: None,
            schedule: None,
            busy: true,
            message: None,
            device_context: None,
        }
    }

    /// Visible interactive items in display order.
    pub(in crate::tui) fn items(&self) -> Vec<SettingsItem> {
        let signed_in = self
            .github
            .as_ref()
            .is_some_and(|status| status.authenticated);
        let has_gist = self
            .sync
            .as_ref()
            .and_then(|info| info.gist_id.as_ref())
            .is_some();
        let scheduled = self.schedule.as_ref().is_some_and(|status| status.enabled);

        let mut list = vec![
            SettingsItem::SelfUpdate,
            SettingsItem::Theme,
            SettingsItem::IconColor,
            SettingsItem::Language,
            SettingsItem::Mouse,
        ];
        if signed_in {
            list.push(SettingsItem::GithubLogout);
        } else {
            list.push(SettingsItem::GithubDeviceLogin);
            list.push(SettingsItem::GithubPatLogin);
        }
        if has_gist {
            list.push(SettingsItem::SyncNow);
            list.push(SettingsItem::SyncDisconnect);
            list.push(SettingsItem::SyncDelete);
        } else {
            list.push(SettingsItem::SyncEnable);
            list.push(SettingsItem::SyncLink);
        }
        if scheduled {
            list.push(SettingsItem::ScheduleDisable);
        } else {
            list.push(SettingsItem::ScheduleNotify);
            list.push(SettingsItem::ScheduleAuto);
        }
        list
    }
}

impl App {
    /// Opens the Settings modal and loads GitHub/Sync/Scheduler status in the background.
    pub(super) fn open_settings(&mut self) {
        self.doctor_modal = None;
        self.quarantine_modal = None;
        self.detail = None;
        let modal = SettingsModal::new();
        self.settings_modal = Some(modal);
        if self.workers_enabled() {
            worker::spawn_load_settings(self.tx.clone());
        } else if let Some(modal) = self.settings_modal.as_mut() {
            modal.busy = false;
        }
    }

    /// Handles keys while the Settings modal is open.
    pub(super) fn on_settings_key(&mut self, key: KeyEvent) {
        let Some(mut modal) = self.settings_modal.take() else {
            return;
        };
        let keep_open = match modal.mode.clone() {
            SettingsSubMode::List => self.on_settings_list_key(key, &mut modal),
            SettingsSubMode::PatInput { input } => {
                self.on_pat_input_key(key, input, &mut modal);
                true
            }
            SettingsSubMode::DeviceFlow { login } => {
                on_device_flow_key(key, &login, &mut modal);
                true
            }
            SettingsSubMode::GistLink {
                input,
                gists,
                cursor,
            } => {
                self.on_gist_link_key(key, input, gists, cursor, &mut modal);
                true
            }
        };
        if keep_open {
            self.settings_modal = Some(modal);
        }
    }

    fn on_pat_input_key(&self, key: KeyEvent, mut input: String, modal: &mut SettingsModal) {
        match key.code {
            KeyCode::Esc => modal.mode = SettingsSubMode::List,
            KeyCode::Backspace => {
                input.pop();
                modal.mode = SettingsSubMode::PatInput { input };
            }
            KeyCode::Char(ch) => {
                input.push(ch);
                modal.mode = SettingsSubMode::PatInput { input };
            }
            KeyCode::Enter => {
                let token = input.trim().to_owned();
                modal.mode = SettingsSubMode::List;
                if !token.is_empty() {
                    modal.busy = true;
                    modal.message = Some("validating GitHub token...".to_owned());
                    if self.workers_enabled() {
                        worker::spawn_github_token(token, self.tx.clone());
                    }
                }
            }
            _ => {}
        }
    }

    fn on_gist_link_key(
        &self,
        key: KeyEvent,
        mut input: String,
        gists: Vec<GistSummary>,
        mut cursor: usize,
        modal: &mut SettingsModal,
    ) {
        match key.code {
            KeyCode::Esc => {
                modal.mode = SettingsSubMode::List;
                return;
            }
            KeyCode::Up => cursor = cursor.saturating_sub(1),
            KeyCode::Down if !gists.is_empty() => cursor = (cursor + 1).min(gists.len() - 1),
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char(ch) => input.push(ch),
            KeyCode::Enter => {
                let target = if input.trim().is_empty() {
                    gists.get(cursor).map(|g| g.id.clone())
                } else {
                    Some(input.trim().to_owned())
                };
                modal.mode = SettingsSubMode::List;
                if let Some(gist_id) = target {
                    modal.busy = true;
                    modal.message = Some("linking Gist and syncing...".to_owned());
                    if self.workers_enabled() {
                        worker::spawn_sync_link(
                            self.profile_path.clone(),
                            gist_id,
                            self.tx.clone(),
                        );
                    }
                }
                return;
            }
            _ => {}
        }
        modal.mode = SettingsSubMode::GistLink {
            input,
            gists,
            cursor,
        };
    }

    /// Handles keys in the main Settings list. Returns `false` if the modal should close.
    fn on_settings_list_key(&mut self, key: KeyEvent, modal: &mut SettingsModal) -> bool {
        let items = modal.items();
        if !items.is_empty() && modal.cursor >= items.len() {
            modal.cursor = items.len() - 1;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 's') => {
                if let Some(ctx) = modal.device_context.take() {
                    ctx.cancel();
                }
                return false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                modal.cursor = modal.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if !items.is_empty() {
                    modal.cursor = (modal.cursor + 1).min(items.len() - 1);
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(item) = items.get(modal.cursor).copied() {
                    if item == SettingsItem::SelfUpdate {
                        self.open_self_update_modal();
                        return false;
                    }
                    self.activate_settings_item(item, modal);
                }
            }
            _ => {}
        }
        true
    }

    /// Executes one selected Settings item.
    fn activate_settings_item(&mut self, item: SettingsItem, modal: &mut SettingsModal) {
        match item {
            SettingsItem::Theme => {
                self.prefs.theme_mode = self.prefs.theme_mode.next();
                self.save_tui_preferences();
            }
            SettingsItem::IconColor => {
                self.prefs.icon_color = self.prefs.icon_color.next();
                self.save_tui_preferences();
            }
            SettingsItem::Language => {
                self.prefs.language = self.prefs.language.next();
                self.prefs.locale = self.prefs.language.resolve();
                self.save_tui_preferences();
            }
            SettingsItem::Mouse => {
                self.prefs.mouse_enabled = !self.prefs.mouse_enabled;
                self.prefs.mouse_dirty = true;
                self.save_tui_preferences();
            }
            SettingsItem::GithubPatLogin => {
                modal.mode = SettingsSubMode::PatInput {
                    input: String::new(),
                };
            }
            SettingsItem::SyncLink => {
                modal.mode = SettingsSubMode::GistLink {
                    input: String::new(),
                    gists: Vec::new(),
                    cursor: 0,
                };
                if self.workers_enabled() {
                    worker::spawn_list_gists(self.tx.clone());
                }
            }
            SettingsItem::SyncDelete => {
                self.confirm = Some(ConfirmState {
                    prompt: "Delete the linked private Gist on GitHub permanently?".to_owned(),
                    action: PendingAction::DeleteGist,
                });
            }
            other => self.start_settings_worker(modal, other),
        }
    }

    /// Starts the background worker associated with a Settings action item.
    fn start_settings_worker(&mut self, modal: &mut SettingsModal, item: SettingsItem) {
        if modal.busy {
            return;
        }
        let (message, action) = match item {
            SettingsItem::GithubDeviceLogin => (
                "starting GitHub Device Flow...",
                SettingsWorker::GithubDeviceStart,
            ),
            SettingsItem::GithubLogout => {
                ("signing out of GitHub...", SettingsWorker::GithubLogout)
            }
            SettingsItem::SyncEnable => {
                ("enabling GitHub Gist sync...", SettingsWorker::SyncEnable)
            }
            SettingsItem::SyncNow => ("syncing profile with Gist...", SettingsWorker::SyncNow),
            SettingsItem::SyncDisconnect => {
                ("disconnecting Gist...", SettingsWorker::SyncDisconnect)
            }
            SettingsItem::ScheduleNotify => (
                "enabling daily scheduler...",
                SettingsWorker::Schedule(Some(ScheduleMode::Notify)),
            ),
            SettingsItem::ScheduleAuto => (
                "enabling daily scheduler...",
                SettingsWorker::Schedule(Some(ScheduleMode::Auto)),
            ),
            SettingsItem::ScheduleDisable => (
                "disabling daily scheduler...",
                SettingsWorker::Schedule(None),
            ),
            _ => return,
        };
        modal.busy = true;
        modal.message = Some(message.to_owned());
        if !self.workers_enabled() {
            return;
        }
        match action {
            SettingsWorker::GithubDeviceStart => {
                worker::spawn_github_device_start(self.tx.clone());
            }
            SettingsWorker::GithubLogout => worker::spawn_github_logout(self.tx.clone()),
            SettingsWorker::SyncEnable => {
                worker::spawn_sync_enable(self.profile_path.clone(), self.tx.clone());
            }
            SettingsWorker::SyncNow => {
                worker::spawn_sync_now(self.profile_path.clone(), self.tx.clone());
            }
            SettingsWorker::SyncDisconnect => worker::spawn_sync_remove(false, self.tx.clone()),
            SettingsWorker::Schedule(mode) => {
                worker::spawn_schedule_update(self.profile_path.clone(), mode, self.tx.clone());
            }
        }
    }

    /// Persists TUI theme, language and mouse settings into `gui-settings.json`.
    pub(super) fn save_tui_preferences(&self) {
        if self.workers_enabled() {
            self.prefs.save();
        }
    }
}

/// Background worker action triggered from the Settings list.
#[derive(Debug, Clone, Copy)]
enum SettingsWorker {
    GithubDeviceStart,
    GithubLogout,
    SyncEnable,
    SyncNow,
    SyncDisconnect,
    Schedule(Option<ScheduleMode>),
}

fn on_device_flow_key(key: KeyEvent, login: &DeviceLogin, modal: &mut SettingsModal) {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            if let Some(ctx) = modal.device_context.take() {
                ctx.cancel();
            }
            modal.busy = false;
            modal.mode = SettingsSubMode::List;
            modal.message = Some("GitHub login cancelled".to_owned());
        }
        KeyCode::Char('o') | KeyCode::Enter => {
            let _ = chipacabra_app::settings::open_browser(&login.verification_uri);
            modal.message = Some("opened GitHub verification page".to_owned());
        }
        KeyCode::Char('y') => {
            crate::tui::format::copy_osc52(&login.user_code);
            modal.message = Some(format!("copied code {}", login.user_code));
        }
        _ => {}
    }
}
