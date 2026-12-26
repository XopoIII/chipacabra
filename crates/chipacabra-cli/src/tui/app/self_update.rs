//! TUI self-update modal state, worker events and key handling.

use chipacabra_core::self_update::AvailableUpdate;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::worker;

/// State of the modal that checks and installs updates for `cpc` itself.
#[derive(Debug, Clone)]
pub(in crate::tui) enum SelfUpdateModal {
    /// A release manifest check is running.
    Checking,
    /// A newer release is available and ready to install.
    Available {
        /// Verified update selected for this platform.
        update: AvailableUpdate,
    },
    /// The running version is already the newest release.
    UpToDate,
    /// The update archive is being downloaded.
    Downloading {
        /// Bytes downloaded so far.
        downloaded: u64,
        /// Total archive size when known.
        total: Option<u64>,
        /// Target release version.
        version: String,
    },
    /// The downloaded binary is being verified and installed.
    Installing {
        /// Target release version.
        version: String,
    },
    /// The new binary was installed and will be used after a restart.
    Installed {
        /// Installed release version.
        version: String,
    },
    /// Check or install failed with a user-facing message.
    Error(String),
}

impl SelfUpdateModal {
    /// Whether a download or installation is currently running.
    pub(in crate::tui) fn is_busy(&self) -> bool {
        matches!(self, Self::Downloading { .. } | Self::Installing { .. })
    }

    /// Target version carried by this state, when known.
    fn version(&self) -> Option<&str> {
        match self {
            Self::Available { update } => Some(update.version()),
            Self::Downloading { version, .. }
            | Self::Installing { version }
            | Self::Installed { version } => Some(version),
            Self::Checking | Self::UpToDate | Self::Error(_) => None,
        }
    }
}

impl App {
    /// Current self-update modal state, when open.
    pub(in crate::tui) fn self_update_modal(&self) -> Option<&SelfUpdateModal> {
        self.self_update_modal.as_ref()
    }

    /// Cached self-update found by the last successful check.
    pub(in crate::tui) fn available_self_update(&self) -> Option<&AvailableUpdate> {
        self.self_update_available.as_ref()
    }

    /// Whether the self-update modal is downloading or installing.
    pub(in crate::tui) fn self_update_modal_is_busy(&self) -> bool {
        self.self_update_modal
            .as_ref()
            .is_some_and(SelfUpdateModal::is_busy)
    }

    /// Spawns the startup self-update check once, without blocking the UI.
    pub(in crate::tui) fn ensure_self_update_auto_check(&mut self) {
        if self.self_update_auto_checked_at.is_some() {
            return;
        }
        self.self_update_auto_checked_at = Some(std::time::Instant::now());
        if self.workers_enabled() {
            worker::spawn_self_update_check(self.tx.clone());
        }
    }

    /// Opens the self-update modal, reusing a cached update or checking again.
    pub(in crate::tui) fn open_self_update_modal(&mut self) {
        self.settings_modal = None;
        self.doctor_modal = None;
        self.quarantine_modal = None;
        self.detail = None;
        if let Some(update) = self.self_update_available.clone() {
            self.self_update_modal = Some(SelfUpdateModal::Available { update });
        } else {
            self.start_self_update_check();
        }
    }

    /// Starts a background release manifest check for the self-update modal.
    fn start_self_update_check(&mut self) {
        self.self_update_modal = Some(SelfUpdateModal::Checking);
        if self.workers_enabled() {
            worker::spawn_self_update_check(self.tx.clone());
        }
    }

    /// Starts downloading and installing the selected self-update.
    fn start_self_update_install(&mut self, update: AvailableUpdate) {
        let version = update.version().to_owned();
        let total = update.asset.size;
        self.self_update_modal = Some(SelfUpdateModal::Downloading {
            downloaded: 0,
            total,
            version,
        });
        if self.workers_enabled() {
            worker::spawn_self_update_install(update, self.tx.clone());
        }
    }

    /// Key handling while the self-update modal is open.
    pub(super) fn on_self_update_key(&mut self, key: KeyEvent) {
        let Some(modal) = self.self_update_modal.clone() else {
            return;
        };
        if modal.is_busy() {
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.self_update_modal = None,
            KeyCode::Char('r') => self.start_self_update_check(),
            KeyCode::Enter | KeyCode::Char('i') => match modal {
                SelfUpdateModal::Available { update } => self.start_self_update_install(update),
                SelfUpdateModal::UpToDate => self.start_self_update_check(),
                _ => {}
            },
            _ => {}
        }
    }

    /// Applies a completed background self-update check.
    pub(super) fn on_self_update_checked(
        &mut self,
        result: Result<Option<AvailableUpdate>, String>,
    ) {
        match result {
            Ok(Some(update)) => {
                self.self_update_available = Some(update.clone());
                if let Some(modal) = self.self_update_modal.as_mut()
                    && !modal.is_busy()
                {
                    *modal = SelfUpdateModal::Available { update };
                }
            }
            Ok(None) => {
                self.self_update_available = None;
                if let Some(modal) = self.self_update_modal.as_mut()
                    && !modal.is_busy()
                {
                    *modal = SelfUpdateModal::UpToDate;
                }
            }
            Err(error) => {
                if let Some(modal) = self.self_update_modal.as_mut()
                    && !modal.is_busy()
                {
                    *modal = SelfUpdateModal::Error(error);
                } else {
                    self.push_log(format!("self-update check failed: {error}"));
                }
            }
        }
    }

    /// Applies one self-update download progress report.
    pub(super) fn on_self_update_progress(&mut self, downloaded: u64, total: Option<u64>) {
        let mut installing_version = None;
        if let Some(SelfUpdateModal::Downloading {
            downloaded: current,
            total: current_total,
            version,
        }) = self.self_update_modal.as_mut()
        {
            *current = downloaded;
            if total.is_some() {
                *current_total = total;
            }
            if current_total.is_some_and(|size| size > 0 && downloaded >= size) {
                installing_version = Some(version.clone());
            }
        }
        if let Some(version) = installing_version {
            self.self_update_modal = Some(SelfUpdateModal::Installing { version });
        }
    }

    /// Applies the result of a background self-update installation.
    pub(super) fn on_self_update_installed(&mut self, result: Result<(), String>) {
        let version = self
            .self_update_modal
            .as_ref()
            .and_then(SelfUpdateModal::version)
            .map(str::to_owned)
            .or_else(|| {
                self.self_update_available
                    .as_ref()
                    .map(|update| update.version().to_owned())
            })
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        match result {
            Ok(()) => {
                self.self_update_available = None;
                if self.self_update_modal.is_some() {
                    self.self_update_modal = Some(SelfUpdateModal::Installed {
                        version: version.clone(),
                    });
                }
                let message = format!("installed cpc {version}; restart to use the new binary");
                self.push_log(message.clone());
                self.set_status(message);
            }
            Err(error) => {
                if self.self_update_modal.is_some() {
                    self.self_update_modal = Some(SelfUpdateModal::Error(error));
                } else {
                    self.push_log(format!("self-update install failed: {error}"));
                }
            }
        }
    }
}
