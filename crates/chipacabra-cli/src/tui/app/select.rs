//! Navigation, selection, provider filtering, grouping and search helpers.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::rows::UpdateRow;
use super::{App, action_key};
use crate::tui::model::{CleanupSubTab, Section};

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
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.leftovers_visible().len(),
                CleanupSubTab::Maintenance => self.actions_visible().len(),
            },
            Section::Activity => self.history_visible().len(),
        }
    }

    /// Number of selected rows in the current section.
    pub(in crate::tui) fn selected_count(&self) -> usize {
        match self.section {
            Section::Updates => self.active_selected_keys().len(),
            Section::Apps => self.selected_apps.len(),
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.leftover_selected.len(),
                CleanupSubTab::Maintenance => self.action_selected.len(),
            },
            Section::Activity => 0,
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
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => self.leftover_selected.contains(key),
                CleanupSubTab::Maintenance => self.action_selected.contains(key),
            },
            Section::Activity => false,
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
        let next = cursor.saturating_add_signed(delta).min(last);
        if next != cursor {
            self.cursors[self.section_index()] = next;
            self.inspector.scroll = 0;
        }
    }

    /// Sets the current section cursor directly (used by mouse clicks).
    pub(super) fn set_cursor(&mut self, index: usize) {
        let len = self.visible_len();
        if len == 0 {
            self.cursors[self.section_index()] = 0;
        } else {
            self.cursors[self.section_index()] = index.min(len - 1);
        }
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

    /// Cycles the provider filter across available providers in the active section.
    pub(super) fn cycle_provider_filter(&mut self) {
        if !matches!(self.section, Section::Updates | Section::Apps) {
            return;
        }
        let providers = self.available_providers();
        if providers.is_empty() {
            self.provider_filter = None;
            return;
        }
        let next = match &self.provider_filter {
            None => providers.first().map(|(p, _)| p.clone()),
            Some(current) => {
                let pos = providers.iter().position(|(p, _)| p == current);
                pos.and_then(|idx| providers.get(idx + 1).map(|(p, _)| p.clone()))
            }
        };
        self.provider_filter = next;
        self.clamp_cursor();
    }

    /// Toggles Flat vs By-provider grouping in Updates.
    pub(super) fn toggle_group_mode(&mut self) {
        if self.section == Section::Updates {
            self.group_mode = self.group_mode.toggle();
            self.clamp_cursor();
        }
    }

    /// Toggles collapse state if the current Updates row is a group header.
    pub(super) fn toggle_current_group(&mut self) -> bool {
        if self.section != Section::Updates {
            return false;
        }
        let visible = self.updates_visible();
        let Some(row) = visible.get(self.cursor()) else {
            return false;
        };
        let Some(key) = row.group_key() else {
            return false;
        };
        if !self.collapsed_groups.remove(&key) {
            self.collapsed_groups.insert(key);
        }
        self.clamp_cursor();
        true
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
                if self.toggle_current_group() {
                    return;
                }
                let visible = self.updates_visible();
                let index = match visible.get(cursor) {
                    Some(UpdateRow::Active(index) | UpdateRow::WslUpdate(index)) => Some(*index),
                    _ => None,
                };
                if let Some(index) = index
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
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => {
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
                CleanupSubTab::Maintenance => {
                    if let Some(action) = self.actions_visible().get(cursor).copied() {
                        let key = action_key(action);
                        if !self.action_selected.remove(&key) {
                            self.action_selected.insert(key);
                        }
                    }
                }
            },
            Section::Activity => {}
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
                        _ => None,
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
            Section::Cleanup => match self.cleanup_sub_tab {
                CleanupSubTab::Leftovers => {
                    let items = self.leftovers_visible();
                    let keys: Vec<String> = items
                        .iter()
                        .filter(|item| item.risk != chipacabra_core::leftovers::LeftoverRisk::Risky)
                        .map(|item| item.id.clone())
                        .collect();
                    let all = !keys.is_empty()
                        && keys.iter().all(|key| self.leftover_selected.contains(key));
                    if all {
                        for key in keys {
                            self.leftover_selected.remove(&key);
                        }
                    } else {
                        self.leftover_selected.extend(keys);
                    }
                }
                CleanupSubTab::Maintenance => {
                    let keys: Vec<String> = self
                        .actions_visible()
                        .iter()
                        .map(|action| action_key(action))
                        .collect();
                    let all = !keys.is_empty()
                        && keys.iter().all(|key| self.action_selected.contains(key));
                    if all {
                        for key in keys {
                            self.action_selected.remove(&key);
                        }
                    } else {
                        self.action_selected.extend(keys);
                    }
                }
            },
            Section::Activity => {}
        }
    }

    /// Enters filter editing mode.
    pub(super) fn start_filter(&mut self) {
        if self.busy() {
            self.set_status("wait for the current operation to finish");
            return;
        }
        self.filter.editing = true;
    }

    /// Handles keys while the filter is being edited.
    pub(super) fn on_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.filter.editing = false,
            KeyCode::Esc => {
                self.filter.text.clear();
                self.filter.editing = false;
                self.clamp_cursor();
            }
            KeyCode::Backspace => {
                self.filter.text.pop();
                self.clamp_cursor();
            }
            KeyCode::Char(character) => {
                self.filter.text.push(character);
                self.clamp_cursor();
            }
            _ => {}
        }
    }
}
