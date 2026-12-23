//! Worker event handlers for GitHub Auth, Gist Sync and Scheduler inside Settings.

use chipacabra_app::OperationContext;

use super::App;
use super::settings::SettingsSubMode;
use crate::tui::worker;

impl App {
    pub(super) fn on_github_device_started(
        &mut self,
        result: Result<chipacabra_core::github_device::DeviceLogin, String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        match result {
            Ok(login) => {
                let context = OperationContext::new();
                modal.device_context = Some(context.clone());
                modal.mode = SettingsSubMode::DeviceFlow {
                    login: login.clone(),
                };
                modal.message = Some("enter code in browser; waiting for approval...".to_owned());
                if self.workers_enabled() {
                    worker::spawn_github_device_poll(
                        login.device_code,
                        login.interval,
                        login.expires_in,
                        context,
                        self.tx.clone(),
                    );
                }
            }
            Err(error) => {
                modal.busy = false;
                modal.message = Some(format!("GitHub login error: {error}"));
            }
        }
    }

    pub(super) fn on_github_updated(
        &mut self,
        result: Result<chipacabra_core::github_device::GithubStatus, String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        modal.busy = false;
        modal.device_context = None;
        modal.mode = SettingsSubMode::List;
        match result {
            Ok(status) => {
                let msg = if status.authenticated {
                    format!(
                        "signed in as @{}",
                        status.login.as_deref().unwrap_or("github")
                    )
                } else {
                    "signed out of GitHub".to_owned()
                };
                modal.github = Some(status);
                modal.message = Some(msg);
            }
            Err(error) => {
                modal.message = Some(format!("GitHub error: {error}"));
            }
        }
    }

    pub(super) fn on_gists_loaded(
        &mut self,
        result: Result<Vec<chipacabra_core::gist_sync::GistSummary>, String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        if let SettingsSubMode::GistLink { input, .. } = &modal.mode {
            let input = input.clone();
            match result {
                Ok(gists) => {
                    modal.mode = SettingsSubMode::GistLink {
                        input,
                        gists,
                        cursor: 0,
                    };
                }
                Err(error) => {
                    modal.message = Some(format!("cannot list Gists: {error}"));
                }
            }
        }
    }

    pub(super) fn on_sync_completed(
        &mut self,
        result: Result<chipacabra_core::gist_sync::GistSyncReport, String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        modal.busy = false;
        match result {
            Ok(report) => {
                modal.sync = Some(chipacabra_app::settings::sync_info());
                modal.message = Some(format!(
                    "synced Gist {} (+{} ~{} -{}, {} rules)",
                    report.gist_id, report.added, report.updated, report.removed, report.rules
                ));
                self.results.sync_error = None;
            }
            Err(error) => {
                modal.message = Some(format!("sync error: {error}"));
            }
        }
    }

    pub(super) fn on_sync_info_updated(
        &mut self,
        result: Result<chipacabra_app::settings::SyncInfo, String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        modal.busy = false;
        match result {
            Ok(info) => {
                modal.sync = Some(info);
                modal.message = Some("Gist sync updated".to_owned());
            }
            Err(error) => {
                modal.message = Some(format!("sync error: {error}"));
            }
        }
    }

    pub(super) fn on_schedule_updated(
        &mut self,
        result: Result<(String, chipacabra_core::automation::ScheduleStatus), String>,
    ) {
        let Some(modal) = self.settings_modal.as_mut() else {
            return;
        };
        modal.busy = false;
        match result {
            Ok((message, status)) => {
                modal.schedule = Some(status);
                modal.message = Some(message);
            }
            Err(error) => {
                modal.message = Some(format!("scheduler error: {error}"));
            }
        }
    }
}
