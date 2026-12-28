//! Scene layer painting (background, cave surface, ghost level, floors, paths, stamps, lights, LoS, grid, walls, portals, roofs, labels, TraceImage, tokens).

use super::super::CartoCraftApp;
use super::paint_helpers::{
    paint_curved_label, paint_evaluated_roof, paint_polar_path_mesh, paint_rotated_textured_quad,
    paint_star_fan_mesh, paint_triangles_mesh,
};
use core_geom::{DoorState, Polygon2D, triangulate_polygon};
use core_render::{EvaluatedScene, GhostLevelOverlay};
use core_schema::{LayerKind, PortalKind};
use egui::{Color32, Pos2, Rect, Stroke, Vec2 as EguiVec2};
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn paint_scene_layers(
        &mut self,
        painter: &egui::Painter,
        map_rect: Rect,
        eval: &EvaluatedScene,
        ghost: Option<&GhostLevelOverlay>,
        to_screen: &impl Fn(Vec2) -> Pos2,
    ) {
        if let Some(tex) = &self.background_tex {
            painter.image(
                tex.id(),
                map_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        // CaveBrush Marching Squares cavern surface (carved interior + organic rocky rim)
        if let Some(cave) = &self.scene.cave {
            let polylines = cave.field.contour_polylines(0.5);
            if !polylines.is_empty() {
                let fc = cave.floor_color;
                let cave_fill = Color32::from_rgba_unmultiplied(
                    (fc.r * 255.0) as u8,
                    (fc.g * 255.0) as u8,
                    (fc.b * 255.0) as u8,
                    (fc.a * 235.0) as u8,
                );
                let wc = cave.wall_color;
                let rim_stroke = Stroke::new(
                    (5.5 * self.camera.zoom).max(2.5),
                    Color32::from_rgba_unmultiplied(
                        (wc.r * 255.0) as u8,
                        (wc.g * 255.0) as u8,
                        (wc.b * 255.0) as u8,
                        255,
                    ),
                );
                for poly_pts in &polylines {
                    if poly_pts.len() >= 3 {
                        let poly = Polygon2D::from_exterior(poly_pts.clone());
                        let tris = triangulate_polygon(&poly);
                        paint_triangles_mesh(painter, &tris, to_screen, cave_fill);
                        let screen_pts: Vec<Pos2> =
                            poly_pts.iter().map(|&p| to_screen(p)).collect();
                        painter.add(egui::Shape::closed_line(screen_pts, rim_stroke));
                    }
                }
            }
        }

        // Dimmed Ghost Adjacent Level Overlay (for multi-level alignment)
        if let Some(g) = ghost {
            let ghost_fill = Color32::from_rgba_unmultiplied(90, 145, 210, 24);
            let ghost_stroke = Stroke::new(1.5, Color32::from_rgba_unmultiplied(110, 175, 240, 80));
            for fl in &g.floors {
                let tris = triangulate_polygon(&fl.polygon);
                paint_triangles_mesh(painter, &tris, to_screen, ghost_fill);
            }
            for &(a, b) in &g.walls {
                painter.line_segment([to_screen(a), to_screen(b)], ghost_stroke);
            }
            for &(a, b) in &g.portals {
                painter.line_segment([to_screen(a), to_screen(b)], ghost_stroke);
            }
            for roof in &g.roofs {
                let pts: Vec<Pos2> = roof.footprint.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::closed_line(pts, ghost_stroke));
            }
        }

        // Floors (concave & hole-aware triangulated mesh fill + subtle perimeter edge)
        for (_, opacity, fl) in &eval.floors {
            let c = fl.color;
            let fill = Color32::from_rgba_unmultiplied(
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8,
                (c.a * *opacity * 255.0) as u8,
            );
            let tris = triangulate_polygon(&fl.polygon);
            paint_triangles_mesh(painter, &tris, to_screen, fill);
            let edge_stroke = Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(180, 185, 200, (*opacity * 65.0) as u8),
            );
            if fl.polygon.exterior.len() >= 3 {
                let ring: Vec<Pos2> = fl.polygon.exterior.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::closed_line(ring, edge_stroke));
            }
            for hole in &fl.polygon.holes {
                if hole.len() >= 3 {
                    let ring: Vec<Pos2> = hole.iter().map(|&p| to_screen(p)).collect();
                    painter.add(egui::Shape::closed_line(ring, edge_stroke));
                }
            }
        }

        // Paths (Chaikin corner-cutting + Polar Ribbon Stroking mesh)
        for (_, opacity, path) in &eval.paths {
            if path.points.len() >= 2 {
                let c = path.color;
                let fill = Color32::from_rgba_unmultiplied(
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                    (c.a * *opacity * 255.0) as u8,
                );
                let edge_tint = Color32::from_rgba_unmultiplied(
                    (c.r * 200.0) as u8,
                    (c.g * 200.0) as u8,
                    (c.b * 200.0) as u8,
                    (c.a * *opacity * 220.0) as u8,
                );
                paint_polar_path_mesh(painter, path, to_screen, fill, edge_tint);
            }
        }

        // Placed Stamps / Props (asynchronously cached GPU textures with rotation & tinting)
        for (_, opacity, stamp) in &eval.stamps {
            let tex_id = self.ensure_asset_texture(stamp.asset, None);
            let tint = stamp.custom_tints[0];
            let col = Color32::from_rgba_unmultiplied(
                (tint.r * 255.0) as u8,
                (tint.g * 255.0) as u8,
                (tint.b * 255.0) as u8,
                (stamp.opacity * *opacity * 255.0) as u8,
            );
            let half = Vec2::new(32.0 * stamp.scale.x.abs(), 32.0 * stamp.scale.y.abs())
                .max(Vec2::splat(8.0));
            if let Some(tid) = tex_id {
                paint_rotated_textured_quad(
                    painter,
                    tid,
                    stamp.position,
                    half,
                    stamp.rotation_rad,
                    to_screen,
                    col,
                );
            } else {
                let c = to_screen(stamp.position);
                let r = (half.x * self.camera.zoom).max(6.0);
                painter.circle_filled(c, r, Color32::from_rgba_unmultiplied(120, 150, 180, 110));
            }
        }

        // Dynamic Lights (single mesh fan per light -> zero AA miter spikes, smooth radial falloff)
        if self.show_lighting {
            for light in &eval.lights {
                if light.polygon.len() >= 3 {
                    let c = light.light.color;
                    let r = (c.r * 255.0) as u8;
                    let g = (c.g * 255.0) as u8;
                    let b = (c.b * 255.0) as u8;
                    let peak_a =
                        (light.light.intensity.clamp(0.1, 1.0) * light.layer_opacity * 95.0) as u8;
                    let center_fill = Color32::from_rgba_unmultiplied(r, g, b, peak_a);
                    let edge_fill = Color32::from_rgba_unmultiplied(r, g, b, peak_a / 4);
                    paint_star_fan_mesh(
                        painter,
                        light.light.position,
                        &light.polygon,
                        to_screen,
                        center_fill,
                        edge_fill,
                    );
                    let origin_s = to_screen(light.light.position);
                    painter.circle_filled(origin_s, 6.0, Color32::from_rgb(255, 220, 120));
                }
            }
        }

        // Observer Line-of-Sight polygons (single mesh fan -> zero AA miter spikes)
        if self.show_vision {
            for vis in &eval.visions {
                if vis.polygon.len() >= 3 {
                    let fill = Color32::from_rgba_unmultiplied(90, 230, 175, 42);
                    paint_star_fan_mesh(
                        painter,
                        vis.token.position,
                        &vis.polygon,
                        to_screen,
                        fill,
                        fill,
                    );
                    let outline: Vec<Pos2> = vis.polygon.iter().map(|&p| to_screen(p)).collect();
                    painter.add(egui::Shape::closed_line(
                        outline,
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(90, 230, 175, 160)),
                    ));
                }
            }
        }

        // Grid Overlay
        if self.show_grid {
            let step = self.scene.grid.safe_cell_size();
            let grid_layer_alpha = self
                .scene
                .layers
                .iter()
                .find(|l| l.kind == LayerKind::Grid)
                .map_or(0.35, |l| if l.visible { l.opacity } else { 0.0 });
            if grid_layer_alpha > 0.01 {
                let grid_stroke = Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        (grid_layer_alpha * 110.0) as u8,
                    ),
                );
                let w = self.scene.dimensions.0 as f32;
                let h = self.scene.dimensions.1 as f32;
                let mut x = 0.0f32;
                while x <= w {
                    painter.line_segment(
                        [to_screen(Vec2::new(x, 0.0)), to_screen(Vec2::new(x, h))],
                        grid_stroke,
                    );
                    x += step;
                }
                let mut y = 0.0f32;
                while y <= h {
                    painter.line_segment(
                        [to_screen(Vec2::new(0.0, y)), to_screen(Vec2::new(w, y))],
                        grid_stroke,
                    );
                    y += step;
                }
            }
        }

        // Walls
        for (_, opacity, a, b) in &eval.walls {
            let stroke = Stroke::new(
                3.0,
                Color32::from_rgba_unmultiplied(235, 185, 95, (*opacity * 255.0) as u8),
            );
            painter.line_segment([to_screen(*a), to_screen(*b)], stroke);
        }

        // Portals / Doors & Windows
        for (_, opacity, portal) in &eval.portals {
            let a = (*opacity * 255.0) as u8;
            let color = match (portal.kind, portal.state) {
                (PortalKind::Window, DoorState::Open) => {
                    Color32::from_rgba_unmultiplied(130, 235, 255, a)
                }
                (PortalKind::Window, _) => Color32::from_rgba_unmultiplied(95, 190, 245, a),
                (PortalKind::Door, DoorState::Open) => {
                    Color32::from_rgba_unmultiplied(80, 215, 130, a)
                }
                (PortalKind::Door, DoorState::Locked) => {
                    Color32::from_rgba_unmultiplied(220, 140, 45, a)
                }
                (PortalKind::Door, DoorState::SecretClosed) => {
                    Color32::from_rgba_unmultiplied(175, 115, 235, a)
                }
                (PortalKind::Door, _) => Color32::from_rgba_unmultiplied(235, 90, 90, a),
            };
            let sa = to_screen(portal.a);
            let sb = to_screen(portal.b);
            painter.line_segment([sa, sb], Stroke::new(5.0, color));
            if portal.kind == PortalKind::Window {
                painter.line_segment(
                    [sa, sb],
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(235, 250, 255, a)),
                );
            }
            let mid = to_screen((portal.a + portal.b) * 0.5);
            painter.circle_filled(mid, 5.5, color);
        }

        // Architectural Roofs (directional cast shadow + Lambertian sunlit facets + ridges/creases)
        for item in &eval.roofs {
            paint_evaluated_roof(
                painter,
                to_screen,
                &item.evaluated,
                item.roof.color,
                item.layer_opacity,
            );
        }

        // Cartographic Text Labels (straight & curved arc baseline with MSDF-style crisp halo)
        for (_, opacity, label) in &eval.labels {
            paint_curved_label(painter, label, to_screen, self.camera.zoom, *opacity);
        }

        // Non-exportable TraceImage blueprint overlay (editor-only reference)
        if let Some(trace) = &self.scene.trace_image
            && trace.visible
            && let Some(tex) = &self.trace_tex
        {
            let sz = tex.resolution_vec2();
            let tl = to_screen(trace.offset);
            let br = to_screen(trace.offset + Vec2::new(sz.x, sz.y) * trace.scale.max(0.1));
            let tint = Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                (trace.opacity.clamp(0.05, 1.0) * 255.0) as u8,
            );
            painter.image(
                tex.id(),
                Rect::from_two_pos(tl, br),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        }

        // Tokens
        for vis in &eval.visions {
            let center = to_screen(vis.token.position);
            let r = (vis.token.radius * self.camera.zoom).max(8.0);
            let c = vis.token.color;
            let fill = Color32::from_rgba_unmultiplied(
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8,
                (vis.layer_opacity * 255.0) as u8,
            );
            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, Stroke::new(2.0, Color32::WHITE));
            painter.text(
                center + EguiVec2::new(0.0, r + 10.0),
                egui::Align2::CENTER_TOP,
                &vis.token.name,
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
        }
    }
}
