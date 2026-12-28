//! Clipboard and selection manipulation commands.

use super::CartoCraftApp;
use crate::selection::{
    build_clipboard_bundle, delete_selection, flip_selection, group_selection,
    paste_clipboard_bundle, ungroup_selection,
};
use core_schema::ClipboardBundle;
use glam::Vec2;

impl CartoCraftApp {
    pub(crate) fn copy_selection(&mut self, ctx: &egui::Context) {
        if self.selection.selected.is_empty() {
            return;
        }
        let bundle = build_clipboard_bundle(&self.arena, &self.selection.selected);
        if bundle.entries.is_empty() {
            return;
        }
        if let Ok(json) = bundle.to_json() {
            ctx.copy_text(json.clone());
            self.selection.clipboard_json = Some(json);
            self.selection.paste_counter = 0;
            self.status_message = format!(
                "Copied {} entity(ies) to JSON clipboard",
                bundle.entries.len()
            );
        }
    }

    pub(crate) fn paste_clipboard(&mut self) {
        let Some(raw) = self.selection.clipboard_json.clone() else {
            self.status_message = "Clipboard is empty".to_string();
            return;
        };
        let Ok(bundle) = ClipboardBundle::from_json(&raw) else {
            self.status_message = "Clipboard JSON could not be parsed".to_string();
            return;
        };
        self.selection.paste_counter = self.selection.paste_counter.saturating_add(1);
        let step = (self.scene.grid.safe_cell_size() * 0.5).clamp(16.0, 64.0);
        let offset = Vec2::splat(step * self.selection.paste_counter as f32);
        let created = paste_clipboard_bundle(&mut self.arena, &bundle, offset, self.active_level);
        if !created.is_empty() {
            self.selection.selected = created;
            self.status_message = format!("Pasted {} item(s)", self.selection.selected.len());
        }
    }

    pub(crate) fn duplicate_selection(&mut self) {
        if self.selection.selected.is_empty() {
            return;
        }
        let bundle = build_clipboard_bundle(&self.arena, &self.selection.selected);
        let offset = Vec2::splat((self.scene.grid.safe_cell_size() * 0.5).clamp(16.0, 64.0));
        let created = paste_clipboard_bundle(&mut self.arena, &bundle, offset, self.active_level);
        if !created.is_empty() {
            self.selection.selected = created;
            self.status_message = format!("Duplicated {} item(s)", self.selection.selected.len());
        }
    }

    pub(crate) fn group_current_selection(&mut self) {
        let layer = self.effective_draw_layer();
        let count = self.selection.selected.len();
        if let Some(gid) = group_selection(
            &mut self.arena,
            &self.selection.selected,
            layer,
            self.active_level.bit(),
            format!("Group ({count} items)"),
        ) {
            self.selection.selected = vec![gid];
            self.status_message = format!("Grouped {count} items into {:?}", gid);
        } else {
            self.status_message = "Select at least 2 items to group (Ctrl+G)".to_string();
        }
    }

    pub(crate) fn ungroup_current_selection(&mut self) {
        let unpacked = ungroup_selection(&mut self.arena, &self.selection.selected);
        if unpacked != self.selection.selected {
            self.selection.selected = unpacked;
            self.status_message = "Ungrouped selection".to_string();
        }
    }

    pub(crate) fn delete_current_selection(&mut self) {
        let count = delete_selection(&mut self.arena, &self.selection.selected);
        if count > 0 {
            self.selection.clear();
            self.status_message = format!("Deleted {count} entity(ies) (Ctrl+Z to undo)");
        }
    }

    pub(crate) fn flip_current_selection(&mut self, horizontal: bool) {
        if flip_selection(&mut self.arena, &self.selection.selected, horizontal) {
            self.status_message = if horizontal {
                "Flipped selection horizontally".to_string()
            } else {
                "Flipped selection vertically".to_string()
            };
        }
    }
}
