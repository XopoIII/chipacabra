//! Mouse event handling using the frame-rendered [`HitMap`].

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::App;
use crate::tui::model::{HitTarget, Section, contains};

impl App {
    /// Handles one terminal mouse event (clicks and scroll wheel).
    pub(in crate::tui) fn on_mouse(&mut self, event: MouseEvent) {
        if !self.prefs.mouse_enabled {
            return;
        }
        // When a modal is open, only allow scrolling or dismissing outside;
        // keep keyboard modal interaction predictable.
        if self.has_modal_open() {
            match event.kind {
                MouseEventKind::ScrollUp => {
                    if let Some(detail) = self.detail.as_mut() {
                        detail.scroll = detail.scroll.saturating_sub(3);
                    }
                }
                MouseEventKind::ScrollDown => {
                    if let Some(detail) = self.detail.as_mut() {
                        detail.scroll = detail.scroll.saturating_add(3);
                    }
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

    /// Dispatches one left-click [`HitTarget`].
    fn handle_hit(&mut self, target: HitTarget) {
        match target {
            HitTarget::Nav(section) => self.switch_section(section),
            HitTarget::Undo => self.open_quarantine_modal(),
            HitTarget::Doctor => self.open_doctor(),
            HitTarget::Settings => self.open_settings(),
            HitTarget::Search => self.start_filter(),
            HitTarget::ProviderFilter => self.cycle_provider_filter(),
            HitTarget::GroupToggle => self.toggle_group_mode(),
            HitTarget::Refresh => self.refresh_current_section(),
            HitTarget::AppsSubTab(tab) => {
                if self.section == Section::Apps {
                    self.apps_sub_tab = tab;
                    self.clamp_cursor();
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
        }
    }
}
