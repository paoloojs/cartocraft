//! Viewport pointer input dispatch and architectural, light, and ruler tool handlers.

use super::super::{ActiveTool, CartoCraftApp};
use crate::arch_tools::{
    FloorShapeKind, PortalPreview, WallToolMode, build_roof_entity, compute_portal_preview,
    insert_wall_with_topology, make_floor_circle, make_floor_rect, place_portal_atomic,
    place_roof_atomic, snap_wall_point, split_wall_at_point,
};
use core_geom::{Polygon2D, snap_to_grid_point};
use core_schema::{ColorRgba, EntityPayload, LightEntity};
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn handle_tool_pointer_input(
        &mut self,
        response: &egui::Response,
        world_pt: Vec2,
        modifiers: egui::Modifiers,
        hit_tol: f32,
        handle_tol: f32,
        zoom: f32,
    ) {
        let shift = modifiers.shift;
        let alt = modifiers.alt;
        match self.tool {
            ActiveTool::Select => {
                self.handle_select_tool(response, world_pt, shift, hit_tol, handle_tol, zoom);
            }
            ActiveTool::FloorShape => {
                let pt = if self.floor_cfg.snap_to_grid && !alt {
                    snap_to_grid_point(world_pt, self.scene.grid.safe_cell_size(), 2)
                } else {
                    world_pt
                };
                match self.floor_cfg.shape {
                    FloorShapeKind::Rectangle | FloorShapeKind::Circle => {
                        if response.drag_started_by(egui::PointerButton::Primary) {
                            self.floor_drag = Some((pt, pt));
                        } else if response.dragged_by(egui::PointerButton::Primary)
                            && let Some((start, _)) = self.floor_drag
                        {
                            self.floor_drag = Some((start, pt));
                        } else if response.drag_stopped_by(egui::PointerButton::Primary)
                            && let Some((start, end)) = self.floor_drag.take()
                        {
                            let maybe_poly = match self.floor_cfg.shape {
                                FloorShapeKind::Rectangle => make_floor_rect(start, end, shift),
                                FloorShapeKind::Circle => make_floor_circle(start, end),
                                FloorShapeKind::Polygon => None,
                            };
                            if let Some(poly) = maybe_poly {
                                self.commit_floor_polygon(poly);
                            }
                        }
                    }
                    FloorShapeKind::Polygon => {
                        if response.double_clicked_by(egui::PointerButton::Primary) {
                            if self.floor_poly_pts.len() >= 3 {
                                let pts = std::mem::take(&mut self.floor_poly_pts);
                                self.commit_floor_polygon(Polygon2D::from_exterior(pts));
                            }
                        } else if response.clicked_by(egui::PointerButton::Primary) {
                            // Closing by clicking back onto the first vertex
                            if self.floor_poly_pts.len() >= 3
                                && self.floor_poly_pts[0].distance(pt) <= hit_tol * 1.4
                            {
                                let pts = std::mem::take(&mut self.floor_poly_pts);
                                self.commit_floor_polygon(Polygon2D::from_exterior(pts));
                            } else {
                                self.floor_poly_pts.push(pt);
                                self.status_message = format!(
                                    "Floor polygon: {} vertices (click first point, double-click, or Enter to finish)",
                                    self.floor_poly_pts.len()
                                );
                            }
                        }
                    }
                }
            }
            ActiveTool::DrawWall => {
                if response.clicked_by(egui::PointerButton::Secondary)
                    && self.pending_wall_start.take().is_some()
                {
                    self.status_message = "Finished wall chain".to_string();
                }
                match self.wall_cfg.mode {
                    WallToolMode::DrawChain => {
                        if response.clicked_by(egui::PointerButton::Primary) {
                            let (snapped, _) = snap_wall_point(
                                &self.arena,
                                &self.scene,
                                self.active_level,
                                world_pt,
                                self.wall_cfg.snap_endpoints && !alt,
                                self.wall_cfg.snap_grid && !alt,
                                14.0 / zoom,
                            );
                            if let Some(start) = self.pending_wall_start {
                                let layer = self.effective_draw_layer();
                                let res = insert_wall_with_topology(
                                    &mut self.arena,
                                    &self.scene,
                                    self.active_level,
                                    layer,
                                    (start, snapped),
                                    &self.wall_cfg,
                                );
                                if !res.resulting_walls.is_empty() {
                                    self.selection.selected = res.resulting_walls.clone();
                                    self.pending_wall_start =
                                        if shift { None } else { Some(snapped) };
                                    self.status_message = format!(
                                        "Wall added (split: {}, merged: {}) — click next point or Esc/Right-Click to end chain",
                                        res.split_existing, res.merged_count
                                    );
                                }
                            } else {
                                self.pending_wall_start = Some(snapped);
                                self.status_message =
                                    "Wall chain started — click next vertex (Esc or Right-Click to finish)"
                                        .to_string();
                            }
                        }
                    }
                    WallToolMode::SplitSegment => {
                        if response.clicked_by(egui::PointerButton::Primary) {
                            if let Some((id1, id2)) = split_wall_at_point(
                                &mut self.arena,
                                &self.scene,
                                self.active_level,
                                world_pt,
                                hit_tol * 1.4,
                            ) {
                                self.selection.selected = vec![id1, id2];
                                self.status_message =
                                    "Split wall segment into 2 clean walls (Ctrl+Z to undo)"
                                        .to_string();
                            } else {
                                self.status_message =
                                    "Click the interior of a wall segment to split it".to_string();
                            }
                        }
                    }
                }
            }
            ActiveTool::Portal => {
                let snap_radius = 22.0 / zoom;
                // Drag creates a custom-angle freestanding portal; click snaps to wall or places freestanding
                if response.drag_started_by(egui::PointerButton::Primary) {
                    self.portal_free_drag = Some((world_pt, world_pt));
                } else if response.dragged_by(egui::PointerButton::Primary)
                    && let Some((start, _)) = self.portal_free_drag
                {
                    self.portal_free_drag = Some((start, world_pt));
                } else if response.drag_stopped_by(egui::PointerButton::Primary)
                    && let Some((start, end)) = self.portal_free_drag.take()
                {
                    if start.distance(end) >= 16.0 {
                        let layer = self.effective_draw_layer();
                        let preview = PortalPreview::Freestanding { a: start, b: end };
                        let pid = place_portal_atomic(
                            &mut self.arena,
                            self.active_level,
                            layer,
                            &preview,
                            self.portal_cfg.kind,
                            self.portal_cfg.initial_state,
                        );
                        self.selection.selected = vec![pid];
                        self.status_message =
                            "Placed freestanding portal (Ctrl+Z to undo)".to_string();
                    }
                } else if response.clicked_by(egui::PointerButton::Primary) {
                    let preview = compute_portal_preview(
                        &self.arena,
                        &self.scene,
                        self.active_level,
                        world_pt,
                        &self.portal_cfg,
                        snap_radius,
                    );
                    let snapped = matches!(preview, PortalPreview::Snapped { .. });
                    let layer = self.effective_draw_layer();
                    let pid = place_portal_atomic(
                        &mut self.arena,
                        self.active_level,
                        layer,
                        &preview,
                        self.portal_cfg.kind,
                        self.portal_cfg.initial_state,
                    );
                    self.selection.selected = vec![pid];
                    self.status_message = if snapped {
                        format!(
                            "Snapped {:?} onto wall and carved opening (Ctrl+Z to undo)",
                            self.portal_cfg.kind
                        )
                    } else {
                        format!(
                            "Placed freestanding {:?} (Ctrl+Z to undo)",
                            self.portal_cfg.kind
                        )
                    };
                }
            }
            ActiveTool::Roof => {
                let pt = if self.roof_cfg.snap_to_grid && !alt {
                    snap_to_grid_point(world_pt, self.scene.grid.safe_cell_size(), 2)
                } else {
                    world_pt
                };
                if response.drag_started_by(egui::PointerButton::Primary) {
                    self.roof_drag = Some((pt, pt));
                } else if response.dragged_by(egui::PointerButton::Primary)
                    && let Some((start, _)) = self.roof_drag
                {
                    self.roof_drag = Some((start, pt));
                } else if response.drag_stopped_by(egui::PointerButton::Primary)
                    && let Some((start, end)) = self.roof_drag.take()
                    && let Some(roof) = build_roof_entity(start, end, &self.roof_cfg)
                {
                    let layer = self.effective_draw_layer();
                    let rid = place_roof_atomic(&mut self.arena, self.active_level, layer, roof);
                    self.selection.selected = vec![rid];
                    self.status_message = format!(
                        "Placed {:?} roof with directional sunlight (Ctrl+Z to undo)",
                        self.roof_cfg.style
                    );
                }
            }
            ActiveTool::PlaceLight => {
                if response.clicked_by(egui::PointerButton::Primary) {
                    let layer = self.effective_draw_layer();
                    let id = self.arena.insert(
                        layer,
                        self.active_level.bit(),
                        EntityPayload::Light(LightEntity {
                            position: world_pt,
                            bright_radius: 220.0,
                            dim_radius: 420.0,
                            color: ColorRgba::new(1.0, 0.80, 0.45, 1.0),
                            intensity: 0.75,
                            casts_shadows: true,
                        }),
                        true,
                    );
                    self.selection.selected = vec![id];
                    self.status_message = "Placed dynamic shadow-casting light".to_string();
                }
            }
            ActiveTool::MeasureRuler => {
                if response.drag_started_by(egui::PointerButton::Primary) {
                    self.ruler_points = Some((world_pt, world_pt));
                } else if response.dragged_by(egui::PointerButton::Primary)
                    && let Some((start, _)) = self.ruler_points
                {
                    self.ruler_points = Some((start, world_pt));
                }
            }
            _ => self.handle_creative_tool_input(response, world_pt),
        }
    }
}
