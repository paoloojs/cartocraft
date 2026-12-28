//! Live cursor and active-drag tool previews (editor-only overlay pass).

use super::super::{ActiveTool, CartoCraftApp};
use super::paint_helpers::{
    paint_curved_label, paint_evaluated_roof, paint_polar_path_mesh, paint_rotated_textured_quad,
    paint_triangles_mesh,
};
use crate::arch_tools::{
    FloorBoolMode, FloorShapeKind, PortalPreview, WallToolMode, build_roof_entity,
    compute_portal_preview, make_floor_circle, make_floor_rect, snap_wall_point,
};
use core_geom::{evaluate_roof, project_point_on_segment, snap_to_grid_point, triangulate_polygon};
use core_schema::EntityPayload;
use egui::{Color32, Pos2, Stroke};
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn paint_tool_previews(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(Vec2) -> Pos2,
        to_world: &impl Fn(Pos2) -> Vec2,
        hover_pos: Option<Pos2>,
        modifiers: egui::Modifiers,
        zoom: f32,
    ) {
        let shift = modifiers.shift;
        let alt = modifiers.alt;
        let hover_world = hover_pos.map(to_world);
        match self.tool {
            ActiveTool::FloorShape => {
                let (fill, stroke_col) = match self.floor_cfg.mode {
                    FloorBoolMode::Union => (
                        Color32::from_rgba_unmultiplied(80, 220, 145, 55),
                        Color32::from_rgb(95, 235, 160),
                    ),
                    FloorBoolMode::Subtract => (
                        Color32::from_rgba_unmultiplied(235, 85, 85, 55),
                        Color32::from_rgb(245, 105, 105),
                    ),
                };
                if let Some((start, cur)) = self.floor_drag {
                    let preview_poly = match self.floor_cfg.shape {
                        FloorShapeKind::Rectangle => make_floor_rect(start, cur, shift),
                        FloorShapeKind::Circle => make_floor_circle(start, cur),
                        FloorShapeKind::Polygon => None,
                    };
                    if let Some(poly) = preview_poly {
                        let tris = triangulate_polygon(&poly);
                        paint_triangles_mesh(painter, &tris, to_screen, fill);
                        let ring: Vec<Pos2> = poly.exterior.iter().map(|&p| to_screen(p)).collect();
                        painter.add(egui::Shape::closed_line(ring, Stroke::new(2.0, stroke_col)));
                    }
                } else if self.floor_cfg.shape == FloorShapeKind::Polygon
                    && !self.floor_poly_pts.is_empty()
                {
                    let mut pts: Vec<Pos2> =
                        self.floor_poly_pts.iter().map(|&p| to_screen(p)).collect();
                    if let Some(hw) = hover_world {
                        let pt = if self.floor_cfg.snap_to_grid && !alt {
                            snap_to_grid_point(hw, self.scene.grid.safe_cell_size(), 2)
                        } else {
                            hw
                        };
                        pts.push(to_screen(pt));
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(2.0, stroke_col)));
                    for &p in &self.floor_poly_pts {
                        painter.circle_filled(to_screen(p), 4.5, stroke_col);
                    }
                }
            }
            ActiveTool::DrawWall => {
                if let Some(hw) = hover_world {
                    match self.wall_cfg.mode {
                        WallToolMode::DrawChain => {
                            let (snapped, is_ep) = snap_wall_point(
                                &self.arena,
                                &self.scene,
                                self.active_level,
                                hw,
                                self.wall_cfg.snap_endpoints && !alt,
                                self.wall_cfg.snap_grid && !alt,
                                14.0 / zoom,
                            );
                            let sp = to_screen(snapped);
                            if let Some(start) = self.pending_wall_start {
                                painter.line_segment(
                                    [to_screen(start), sp],
                                    Stroke::new(2.5, Color32::from_rgb(255, 220, 110)),
                                );
                            }
                            if is_ep {
                                painter.circle_stroke(
                                    sp,
                                    7.5,
                                    Stroke::new(2.0, Color32::from_rgb(255, 215, 70)),
                                );
                            } else if self.wall_cfg.snap_grid && !alt {
                                painter.circle_filled(sp, 3.5, Color32::from_rgb(90, 220, 255));
                            }
                        }
                        WallToolMode::SplitSegment => {
                            let tol = 14.0 / zoom;
                            let mut best: Option<(f32, Vec2)> = None;
                            for rec in self.arena.active_on_level(self.active_level.bit()) {
                                if !self
                                    .scene
                                    .is_layer_editable(rec.layer_id, self.active_level)
                                {
                                    continue;
                                }
                                if let EntityPayload::Wall(w) = &rec.payload {
                                    let len = w.a.distance(w.b);
                                    let proj = project_point_on_segment(hw, w.a, w.b);
                                    if proj.distance <= tol
                                        && proj.t * len >= 6.0
                                        && (1.0 - proj.t) * len >= 6.0
                                        && best.is_none_or(|(bd, _)| proj.distance < bd)
                                    {
                                        best = Some((proj.distance, proj.point));
                                    }
                                }
                            }
                            if let Some((_, pt)) = best {
                                let sp = to_screen(pt);
                                painter.circle_stroke(
                                    sp,
                                    7.0,
                                    Stroke::new(2.0, Color32::from_rgb(255, 110, 90)),
                                );
                                painter.circle_filled(sp, 3.0, Color32::from_rgb(255, 220, 120));
                            }
                        }
                    }
                }
            }
            ActiveTool::Portal => {
                if let Some((a, b)) = self.portal_free_drag {
                    painter.line_segment(
                        [to_screen(a), to_screen(b)],
                        Stroke::new(5.0, Color32::from_rgba_unmultiplied(120, 220, 255, 210)),
                    );
                } else if let Some(hw) = hover_world {
                    let preview = compute_portal_preview(
                        &self.arena,
                        &self.scene,
                        self.active_level,
                        hw,
                        &self.portal_cfg,
                        22.0 / zoom,
                    );
                    let (pa, pb) = preview.endpoints();
                    let col = match &preview {
                        PortalPreview::Snapped { .. } => {
                            Color32::from_rgba_unmultiplied(95, 240, 165, 220)
                        }
                        PortalPreview::Freestanding { .. } => {
                            Color32::from_rgba_unmultiplied(110, 200, 255, 200)
                        }
                    };
                    painter.line_segment([to_screen(pa), to_screen(pb)], Stroke::new(5.5, col));
                    painter.circle_filled(to_screen((pa + pb) * 0.5), 5.0, col);
                }
            }
            ActiveTool::Roof => {
                if let Some((start, end)) = self.roof_drag
                    && let Some(roof) = build_roof_entity(start, end, &self.roof_cfg)
                {
                    let eval_roof = evaluate_roof(roof.to_params());
                    paint_evaluated_roof(painter, to_screen, &eval_roof, roof.color, 0.72);
                }
            }
            ActiveTool::Object => {
                if let Some(hw) = hover_world {
                    let half = Vec2::splat(32.0 * self.object_cfg.scale.clamp(0.25, 4.0));
                    if let Some(handle) = self.gpu_textures.get(&self.object_cfg.asset) {
                        paint_rotated_textured_quad(
                            painter,
                            handle.id(),
                            hw,
                            half,
                            self.object_cfg.rotation_deg.to_radians(),
                            to_screen,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 175),
                        );
                    } else {
                        painter.circle_stroke(
                            to_screen(hw),
                            (half.x * zoom).max(10.0),
                            Stroke::new(1.5, Color32::from_rgb(100, 225, 255)),
                        );
                    }
                }
            }
            ActiveTool::Scatter => {
                if let Some(hw) = hover_world {
                    let r_screen = self.scatter_cfg.brush_radius * zoom;
                    painter.circle_stroke(
                        to_screen(hw),
                        r_screen,
                        Stroke::new(1.8, Color32::from_rgb(110, 235, 145)),
                    );
                }
            }
            ActiveTool::Path => {
                if !self.path_draft_pts.is_empty() {
                    let mut preview_pts = self.path_draft_pts.clone();
                    if let Some(hw) = hover_world {
                        preview_pts.push(hw);
                    }
                    let dummy = core_schema::PathEntity {
                        points: preview_pts,
                        width: self.path_cfg.width,
                        color: self.path_cfg.color,
                        is_river: self.path_cfg.is_river,
                        smooth_iterations: self.path_cfg.smooth_iterations,
                        taper: self.path_cfg.taper,
                        closed: self.path_cfg.closed,
                    };
                    let fill = Color32::from_rgba_unmultiplied(255, 220, 120, 110);
                    let edge = Color32::from_rgba_unmultiplied(255, 220, 120, 165);
                    paint_polar_path_mesh(painter, &dummy, to_screen, fill, edge);
                    for &p in &self.path_draft_pts {
                        painter.circle_filled(to_screen(p), 4.5, Color32::from_rgb(255, 220, 110));
                    }
                }
            }
            ActiveTool::TerrainBrush => {
                if let Some(hw) = hover_world {
                    painter.circle_stroke(
                        to_screen(hw),
                        self.terrain_cfg.radius * zoom,
                        Stroke::new(1.8, Color32::from_rgb(240, 200, 110)),
                    );
                }
            }
            ActiveTool::CaveBrush => {
                if let Some(hw) = hover_world {
                    let col = if self.cave_cfg.carve {
                        Color32::from_rgb(235, 175, 115)
                    } else {
                        Color32::from_rgb(220, 95, 95)
                    };
                    painter.circle_stroke(
                        to_screen(hw),
                        self.cave_cfg.radius * zoom,
                        Stroke::new(1.8, col),
                    );
                }
            }
            ActiveTool::WaterBrush => {
                if let Some(hw) = hover_world {
                    let col = if self.water_cfg.add_water {
                        Color32::from_rgb(80, 205, 255)
                    } else {
                        Color32::from_rgb(235, 130, 90)
                    };
                    painter.circle_stroke(
                        to_screen(hw),
                        self.water_cfg.radius * zoom,
                        Stroke::new(1.8, col),
                    );
                }
            }
            ActiveTool::Text => {
                if let Some(hw) = hover_world
                    && !self.text_cfg.text.trim().is_empty()
                {
                    let dummy = core_schema::LabelEntity {
                        text: self.text_cfg.text.clone(),
                        position: hw,
                        font_size: self.text_cfg.font_size,
                        curvature: self.text_cfg.curvature,
                        rotation_rad: self.text_cfg.rotation_deg.to_radians(),
                        color: self.text_cfg.color,
                        outline_color: self.text_cfg.outline_color,
                    };
                    paint_curved_label(painter, &dummy, to_screen, zoom, 0.72);
                }
            }
            _ => {}
        }
    }
}
