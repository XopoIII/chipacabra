//! Environment diagnostics (Doctor) modal state and key handling.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{ConfirmState, DoctorModal, PendingAction};
use crate::tui::worker;

/// Aggregate health of environment diagnostics for the Rail status dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tui) enum DoctorHealth {
    /// No checks loaded yet.
    Unknown,
    /// All checks passed.
    Ok,
    /// At least one warning, no failures.
    Warn,
    /// At least one failing check.
    Fail,
}

impl App {
    /// Aggregate health computed from loaded doctor checks.
    pub(in crate::tui) fn doctor_health(&self) -> DoctorHealth {
        if self.doctor_checks.is_empty() {
            return DoctorHealth::Unknown;
        }
        if self.doctor_checks.iter().any(|c| c.status == "fail") {
            DoctorHealth::Fail
        } else if self.doctor_checks.iter().any(|c| c.status == "warn") {
            DoctorHealth::Warn
        } else {
            DoctorHealth::Ok
        }
    }

    /// Opens the Doctor modal and refreshes checks if not loaded yet.
    pub(super) fn open_doctor(&mut self) {
        self.settings_modal = None;
        self.quarantine_modal = None;
        self.detail = None;
        self.doctor_modal = Some(DoctorModal {
            cursor: 0,
            last_report: None,
        });
        if self.doctor_checks.is_empty() && self.workers_enabled() {
            worker::spawn_doctor(self.tx.clone());
        }
    }

    /// Handles keys while the Doctor modal is open.
    pub(super) fn on_doctor_modal_key(&mut self, key: KeyEvent) {
        let Some(mut modal) = self.doctor_modal.take() else {
            return;
        };
        let len = self.doctor_checks.len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'd') => {
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                modal.cursor = modal.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    modal.cursor = (modal.cursor + 1).min(len - 1);
                }
            }
            KeyCode::Char('r') => {
                if self.workers_enabled() {
                    worker::spawn_doctor(self.tx.clone());
                    self.set_status("rechecking environment diagnostics...");
                }
            }
            KeyCode::Char('f') => {
                if self.busy() {
                    self.set_status("wait for the current operation to finish");
                } else {
                    self.confirm = Some(ConfirmState {
                        prompt: "Apply safe automatic fixes for failing checks?".to_owned(),
                        action: PendingAction::DoctorFix,
                    });
                }
            }
            _ => {}
        }
        self.doctor_modal = Some(modal);
    }
}
