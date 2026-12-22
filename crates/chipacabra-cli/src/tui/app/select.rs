//! Navigation, selection and filtering helpers for the TUI.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::rows::UpdateRow;
use super::{App, action_key};
use crate::tui::model::Section;

impl App {
    /// Number of visible rows in the current section.
    pub(super) fn visible_len(&self) -> usize {
        self.visible_len_state()
    }

    /// Implementation of [`App::visible_len`] used by child modules.
    pub(super) fn visible_len_state(&self) -> usize {
        match self.section {
            Section::Updates => self.updates_visible().len(),
            Section::Apps => self.apps_visible().len(),
            Section::Cleanup => self.leftovers_visible().len(),
            Section::Maintenance => self.actions_visible().len(),
            Section::Activity => self.history_visible().len(),
            Section::Doctor => self.doctor_visible().len(),
        }
    }

    /// Number of selected rows in the current section.
    pub(in crate::tui) fn selected_count(&self) -> usize {
        match self.section {
            Section::Updates => self.active_selected_keys().len(),
            Section::Apps => self.selected_apps.len(),
            Section::Cleanup => self.leftover_selected.len(),
            Section::Maintenance => self.action_selected.len(),
            Section::Activity | Section::Doctor => 0,
        }
    }

    /// Selected active update keys.
    pub(super) fn active_selected_keys(&self) -> Vec<String> {
        self.update_selected
            .iter()
            .filter(|key| {
                self.results
                    .updates
                    .iter()
                    .any(|update| chipacabra_app::update_key(update) == **key)
            })
            .cloned()
            .collect()
    }

    /// Whether a key is selected in the given section.
    pub(in crate::tui) fn is_selected(&self, section: Section, key: &str) -> bool {
        match section {
            Section::Updates => self.update_selected.contains(key),
            Section::Apps => self.selected_apps.contains(key),
            Section::Cleanup => self.leftover_selected.contains(key),
            Section::Maintenance => self.action_selected.contains(key),
            Section::Activity | Section::Doctor => false,
        }
    }

    /// Moves the current section cursor.
    pub(super) fn move_cursor(&mut self, delta: isize) {
        let len = self.visible_len();
        let Some(last) = len.checked_sub(1) else {
            self.cursors[self.section_index()] = 0;
            return;
        };
        let cursor = self.cursors[self.section_index()];
        self.cursors[self.section_index()] = cursor.saturating_add_signed(delta).min(last);
    }

    /// Clamps the current cursor after rows change.
    pub(super) fn clamp_cursor(&mut self) {
        let len = self.visible_len();
        let index = self.section_index();
        if len == 0 {
            self.cursors[index] = 0;
        } else {
            self.cursors[index] = self.cursors[index].min(len - 1);
        }
    }

    /// Toggles the row under the cursor.
    pub(super) fn toggle_current(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        let cursor = self.cursor();
        match self.section {
            Section::Updates => {
                if let Some(UpdateRow::Active(index)) = self.updates_visible().get(cursor).copied()
                    && let Some(update) = self.results.updates.get(index)
                {
                    let key = chipacabra_app::update_key(update);
                    if !self.update_selected.remove(&key) {
                        self.update_selected.insert(key);
                    }
                }
            }
            Section::Apps => {
                if let Some(row) = self.apps_visible().get(cursor)
                    && let Some(key) = &row.key
                    && !self.selected_apps.remove(key)
                {
                    self.selected_apps.insert(key.clone());
                }
            }
            Section::Cleanup => {
                let id = self
                    .leftovers_visible()
                    .get(cursor)
                    .map(|item| item.id.clone());
                if let Some(id) = id
                    && !self.leftover_selected.remove(&id)
                {
                    self.leftover_selected.insert(id);
                }
            }
            Section::Maintenance => {
                if let Some(action) = self.actions_visible().get(cursor).copied() {
                    let key = action_key(action);
                    if !self.action_selected.remove(&key) {
                        self.action_selected.insert(key);
                    }
                }
            }
            Section::Activity | Section::Doctor => {}
        }
    }

    /// Toggles all visible selectable rows.
    pub(super) fn toggle_all_visible(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        match self.section {
            Section::Updates => {
                let keys: Vec<String> = self
                    .updates_visible()
                    .into_iter()
                    .filter_map(|row| match row {
                        UpdateRow::Active(index) => self
                            .results
                            .updates
                            .get(index)
                            .map(chipacabra_app::update_key),
                        UpdateRow::Skipped(_) => None,
                    })
                    .collect();
                let all =
                    !keys.is_empty() && keys.iter().all(|key| self.update_selected.contains(key));
                if all {
                    for key in keys {
                        self.update_selected.remove(&key);
                    }
                } else {
                    self.update_selected.extend(keys);
                }
            }
            Section::Apps => {
                let keys: Vec<String> = self
                    .apps_visible()
                    .into_iter()
                    .filter_map(|row| row.key)
                    .collect();
                let all =
                    !keys.is_empty() && keys.iter().all(|key| self.selected_apps.contains(key));
                if all {
                    for key in keys {
                        self.selected_apps.remove(&key);
                    }
                } else {
                    self.selected_apps.extend(keys);
                }
            }
            Section::Cleanup => {
                let items = self.leftovers_visible();
                let keys: Vec<String> = items
                    .iter()
                    .filter(|item| item.risk != chipacabra_core::leftovers::LeftoverRisk::Risky)
                    .map(|item| item.id.clone())
                    .collect();
                let all =
                    !keys.is_empty() && keys.iter().all(|key| self.leftover_selected.contains(key));
                if all {
                    for key in keys {
                        self.leftover_selected.remove(&key);
                    }
                } else {
                    self.leftover_selected.extend(keys);
                }
            }
            Section::Maintenance => {
                let keys: Vec<String> = self
                    .actions_visible()
                    .iter()
                    .map(|action| action_key(action))
                    .collect();
                let all =
                    !keys.is_empty() && keys.iter().all(|key| self.action_selected.contains(key));
                if all {
                    for key in keys {
                        self.action_selected.remove(&key);
                    }
                } else {
                    self.action_selected.extend(keys);
                }
            }
            Section::Activity | Section::Doctor => {}
        }
    }

    /// Enters filter editing mode.
    pub(super) fn start_filter(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        self.filter_editing = true;
    }

    /// Handles keys while the filter is being edited.
    pub(super) fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.filter_editing = false,
            KeyCode::Esc => {
                self.filter.clear();
                self.filter_editing = false;
                self.clamp_cursor();
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.clamp_cursor();
            }
            KeyCode::Char(character) => {
                self.filter.push(character);
                self.clamp_cursor();
            }
            _ => {}
        }
    }
}
