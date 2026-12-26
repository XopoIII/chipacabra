//! Mouse event handling using the frame-rendered [`HitMap`].

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use super::App;
use crate::tui::model::{HitTarget, Section, contains};

impl App {
    /// Handles one terminal mouse event (clicks and scroll wheel).
    pub(in crate::tui) fn on_mouse(&mut self, event: MouseEvent) {
        if !self.prefs.mouse_enabled {
            return;
        }
        if self.has_modal_open() {
            let inside_modal = contains(self.hit_map.modal_area, event.column, event.row);
            match event.kind {
                MouseEventKind::ScrollUp if inside_modal => {
                    self.repeat_modal_key(KeyCode::Up);
                }
                MouseEventKind::ScrollDown if inside_modal => {
                    self.repeat_modal_key(KeyCode::Down);
                }
                MouseEventKind::Down(MouseButton::Left) if !inside_modal => {
                    self.dismiss_modal_on_outside_click();
                }
                _ => {}
            }
            return;
        }

        match event.kind {
            MouseEventKind::ScrollUp => {
                if contains(self.hit_map.inspector_area, event.column, event.row) {
                    self.inspector.scroll = self.inspector.scroll.saturating_sub(3);
                } else if contains(self.hit_map.list_area, event.column, event.row) {
                    self.move_cursor(-3);
                }
            }
            MouseEventKind::ScrollDown => {
                if contains(self.hit_map.inspector_area, event.column, event.row) {
                    self.inspector.scroll = self.inspector.scroll.saturating_add(3);
                } else if contains(self.hit_map.list_area, event.column, event.row) {
                    self.move_cursor(3);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(target) = self.hit_map.hit(event.column, event.row).cloned() else {
                    return;
                };
                self.handle_hit(target);
            }
            _ => {}
        }
    }

    /// Sends a few up/down key presses to the active modal for wheel scrolling.
    fn repeat_modal_key(&mut self, code: KeyCode) {
        for _ in 0..3 {
            self.on_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    /// Closes dismissible overlays when the user clicks outside their popup.
    fn dismiss_modal_on_outside_click(&mut self) {
        if self.confirm.is_some()
            || self.uninstall_modal.is_some()
            || self.self_update_modal_is_busy()
        {
            return;
        }
        if self.has_modal_open() {
            self.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        }
    }

    /// Dispatches one left-click [`HitTarget`].
    fn handle_hit(&mut self, target: HitTarget) {
        match target {
            HitTarget::Nav(section) => self.switch_section(section),
            HitTarget::Undo => self.open_quarantine_modal(),
            HitTarget::Doctor => self.open_doctor(),
            HitTarget::Settings => self.open_settings(),
            HitTarget::SelfUpdate => self.open_self_update_modal(),
            HitTarget::Search => self.start_filter(),
            HitTarget::ProviderFilter => self.cycle_provider_filter(),
            HitTarget::GroupToggle => self.toggle_group_mode(),
            HitTarget::Refresh => self.refresh_current_section(),
            HitTarget::AppsSubTab(tab) => {
                if self.section == Section::Apps {
                    self.set_apps_sub_tab(tab);
                }
            }
            HitTarget::CleanupSubTab(tab) => {
                if self.section == Section::Cleanup {
                    self.cleanup_sub_tab = tab;
                    self.ensure_maintenance_loaded();
                    self.clamp_cursor();
                }
            }
            HitTarget::Row(index) => {
                self.set_cursor(index);
                self.inspector.scroll = 0;
            }
            HitTarget::RowCheck(index) => {
                self.set_cursor(index);
                self.toggle_current();
            }
            HitTarget::PrimaryAction => self.trigger_primary_action(),
            HitTarget::SecondaryAction => self.trigger_secondary_action(),
            HitTarget::TertiaryAction => self.trigger_tertiary_action(),
        }
    }
}
