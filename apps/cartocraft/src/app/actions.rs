//! Clipboard, selection, floor boolean commit, and asset search commands.

use super::CartoCraftApp;
use crate::arch_tools::{FloorBoolMode, apply_floor_boolean_op};
use crate::selection::{
    build_clipboard_bundle, delete_selection, flip_selection, group_selection,
    paste_clipboard_bundle, ungroup_selection,
};
use core_assets::AssetEntry;
use core_geom::Polygon2D;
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

    pub(crate) fn commit_floor_polygon(&mut self, poly: Polygon2D) {
        let floor_layer = self.effective_floor_layer();
        let wall_layer = self.effective_draw_layer();
        let res = apply_floor_boolean_op(
            &mut self.arena,
            &self.scene,
            self.active_level,
            (floor_layer, wall_layer),
            poly,
            &self.floor_cfg,
        );
        if !res.created_floors.is_empty() || res.replaced_floors > 0 {
            self.selection.selected = res.created_floors.clone();
            let op_name = match self.floor_cfg.mode {
                FloorBoolMode::Union => "Unioned",
                FloorBoolMode::Subtract => "Subtracted",
            };
            self.status_message = format!(
                "{op_name} floor -> {} floor(s), {} auto-wall(s) (Ctrl+Z to undo)",
                res.created_floors.len(),
                res.created_walls.len()
            );
        } else {
            self.status_message = "Floor boolean produced no changes".to_string();
        }
    }

    pub(crate) fn refresh_asset_search(&mut self) {
        let base: Vec<AssetEntry> = self
            .memory_catalog
            .search(&self.asset_search_query, 100)
            .into_iter()
            .filter(|e| {
                self.asset_category_filter
                    .is_none_or(|cat| e.category == cat)
            })
            .collect();

        #[cfg(not(target_arch = "wasm32"))]
        let results = {
            let mut combined = base;
            if let Some(idx) = &self.native_index
                && let Ok(hits) =
                    idx.search(&self.asset_search_query, self.asset_category_filter, 100)
            {
                combined.extend(hits);
            }
            combined
        };
        #[cfg(target_arch = "wasm32")]
        let results = base;

        self.asset_results = results;
    }
}
