//! Viewport pointer handlers for creative, scatter, path, raster brush, and text tools.

use super::super::{ActiveTool, CartoCraftApp};
use crate::creative_tools::{
    place_label_atomic, place_path_atomic, place_stamp_atomic, scatter_stamps_atomic,
    sync_cave_marching_squares_walls,
};
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn handle_creative_tool_input(&mut self, response: &egui::Response, world_pt: Vec2) {
        match self.tool {
            ActiveTool::Object => {
                if response.clicked_by(egui::PointerButton::Primary) {
                    let layer = self.effective_draw_layer();
                    let id = place_stamp_atomic(
                        &mut self.arena,
                        self.active_level,
                        layer,
                        world_pt,
                        &self.object_cfg,
                    );
                    self.selection.selected = vec![id];
                    self.status_message = "Placed stamp object (Ctrl+Z to undo)".to_string();
                }
            }
            ActiveTool::Scatter => {
                if response.clicked_by(egui::PointerButton::Primary)
                    || response.drag_started_by(egui::PointerButton::Primary)
                {
                    let layer = self.effective_draw_layer();
                    let created = scatter_stamps_atomic(
                        &mut self.arena,
                        self.active_level,
                        layer,
                        world_pt,
                        &mut self.scatter_cfg,
                    );
                    if !created.is_empty() {
                        self.selection.selected = created.clone();
                        self.status_message = format!(
                            "Scattered {} Poisson-disc stamps (Ctrl+Z to undo)",
                            created.len()
                        );
                    }
                }
            }
            ActiveTool::Path => {
                if response.double_clicked_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Secondary)
                {
                    if self.path_draft_pts.len() >= 2 {
                        let pts = std::mem::take(&mut self.path_draft_pts);
                        let layer = self.effective_floor_layer();
                        if let Some(id) = place_path_atomic(
                            &mut self.arena,
                            self.active_level,
                            layer,
                            pts,
                            &self.path_cfg,
                        ) {
                            self.selection.selected = vec![id];
                            self.status_message =
                                "Committed Chaikin + polar path (Ctrl+Z to undo)".to_string();
                        }
                    }
                } else if response.clicked_by(egui::PointerButton::Primary) {
                    self.path_draft_pts.push(world_pt);
                    self.status_message = format!(
                        "Path: {} control pts (double-click, Right-Click, or Enter to finish)",
                        self.path_draft_pts.len()
                    );
                }
            }
            ActiveTool::TerrainBrush => {
                let scene_sz = Vec2::new(
                    self.scene.dimensions.0 as f32,
                    self.scene.dimensions.1 as f32,
                );
                if response.drag_started_by(egui::PointerButton::Primary)
                    && let Some(terrain) = &self.scene.terrain
                {
                    self.terrain_stroke_before =
                        Some((terrain.weights_a.clone(), terrain.weights_b.clone()));
                }
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(terrain) = &mut self.scene.terrain
                {
                    let single_before = if self.terrain_stroke_before.is_none() {
                        Some((terrain.weights_a.clone(), terrain.weights_b.clone()))
                    } else {
                        None
                    };
                    if terrain.paint_disc(
                        world_pt,
                        scene_sz,
                        self.terrain_cfg.radius,
                        self.terrain_cfg.slot_index,
                        self.terrain_cfg.strength,
                    ) && let Some((ba, bb)) = single_before
                    {
                        self.raster_history.push_terrain(&ba, &bb, terrain);
                    }
                }
                if response.drag_stopped_by(egui::PointerButton::Primary)
                    && let Some((ba, bb)) = self.terrain_stroke_before.take()
                    && let Some(terrain) = &self.scene.terrain
                {
                    self.raster_history.push_terrain(&ba, &bb, terrain);
                    self.status_message = "Painted 8-slot GPU terrain splat".to_string();
                }
            }
            ActiveTool::CaveBrush => {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && let Some(cave) = &self.scene.cave
                {
                    self.cave_stroke_before = Some(cave.field.to_r8_bytes());
                }
                let mut cave_dirty = false;
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(cave) = &mut self.scene.cave
                {
                    let single_before = if self.cave_stroke_before.is_none() {
                        Some(cave.field.to_r8_bytes())
                    } else {
                        None
                    };
                    cave.auto_walls = self.cave_cfg.auto_walls;
                    let sign = if self.cave_cfg.carve { 1.0 } else { -1.0 };
                    if cave.field.paint_disc(
                        world_pt,
                        self.cave_cfg.radius,
                        sign * self.cave_cfg.strength,
                    ) {
                        cave.revision = cave.revision.saturating_add(1);
                        cave_dirty = true;
                        if let Some(before) = single_before {
                            self.raster_history.push_cave(&before, cave);
                        }
                    }
                }
                if response.drag_stopped_by(egui::PointerButton::Primary) {
                    if let Some(before) = self.cave_stroke_before.take()
                        && let Some(cave) = &self.scene.cave
                    {
                        self.raster_history.push_cave(&before, cave);
                    }
                    cave_dirty = true;
                }
                if cave_dirty && let Some(cave) = self.scene.cave.clone() {
                    let wl = self.effective_draw_layer();
                    let n = sync_cave_marching_squares_walls(
                        &mut self.arena,
                        self.active_level,
                        wl,
                        &cave,
                    );
                    self.status_message =
                        format!("CaveBrush Marching Squares synced ({n} LoS wall segments)");
                }
            }
            ActiveTool::WaterBrush => {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && let Some(water) = &self.scene.water
                {
                    self.water_stroke_before = Some(water.field.to_r8_bytes());
                }
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(water) = &mut self.scene.water
                {
                    let single_before = if self.water_stroke_before.is_none() {
                        Some(water.field.to_r8_bytes())
                    } else {
                        None
                    };
                    let sign = if self.water_cfg.add_water { 1.0 } else { -1.0 };
                    if water.field.paint_disc(
                        world_pt,
                        self.water_cfg.radius,
                        sign * self.water_cfg.strength,
                    ) {
                        water.revision = water.revision.saturating_add(1);
                        if let Some(before) = single_before {
                            self.raster_history.push_water(&before, water);
                        }
                    }
                }
                if response.drag_stopped_by(egui::PointerButton::Primary)
                    && let Some(before) = self.water_stroke_before.take()
                    && let Some(water) = &self.scene.water
                {
                    self.raster_history.push_water(&before, water);
                    self.status_message = "Updated animated UV water surface".to_string();
                }
            }
            ActiveTool::Text if response.clicked_by(egui::PointerButton::Primary) => {
                let layer = self.effective_draw_layer();
                if let Some(id) = place_label_atomic(
                    &mut self.arena,
                    self.active_level,
                    layer,
                    world_pt,
                    &self.text_cfg,
                ) {
                    self.selection.selected = vec![id];
                    self.status_message =
                        "Placed curved cartographic label (Ctrl+Z to undo)".to_string();
                }
            }
            _ => {}
        }
    }
}
