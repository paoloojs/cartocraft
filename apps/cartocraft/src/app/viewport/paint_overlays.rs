//! Editor-only overlay pass (selection gizmos, TransformBox, marquee, active ruler).

use super::super::CartoCraftApp;
use crate::selection::{
    ActiveDrag, ScaleCorner, entity_bounds, rotate_handle_pos, selection_bounds,
};
use egui::{Color32, Pos2, Rect, Stroke, Vec2 as EguiVec2};
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn paint_selection_gizmos(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(Vec2) -> Pos2,
        zoom: f32,
    ) {
        let cyan = Color32::from_rgb(70, 215, 255);
        let gold = Color32::from_rgb(255, 215, 70);

        // Highlight individual selected items
        for &id in &self.selection.selected {
            if let Some(b) = entity_bounds(&self.arena, id) {
                let r = Rect::from_two_pos(to_screen(b.min), to_screen(b.max));
                painter.rect_stroke(
                    r.expand(2.0),
                    0.0,
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(70, 215, 255, 160)),
                    egui::StrokeKind::Outside,
                );
            }
        }

        // Combined TransformBox gizmo
        if let Some(bounds) = selection_bounds(&self.arena, &self.selection.selected) {
            let box_rect = Rect::from_two_pos(to_screen(bounds.min), to_screen(bounds.max));
            painter.rect_stroke(
                box_rect,
                0.0,
                Stroke::new(1.8, cyan),
                egui::StrokeKind::Outside,
            );

            // 4 corner scale handles
            for corner in ScaleCorner::ALL {
                let p = to_screen(corner.position(bounds));
                let handle = Rect::from_center_size(p, EguiVec2::splat(9.0));
                painter.rect_filled(handle, 1.5, Color32::from_rgb(22, 26, 34));
                painter.rect_stroke(
                    handle,
                    1.5,
                    Stroke::new(1.8, cyan),
                    egui::StrokeKind::Inside,
                );
            }

            // Rotation handle above top center
            let top_mid = to_screen(Vec2::new(bounds.center().x, bounds.min.y));
            let rot_pos = to_screen(rotate_handle_pos(bounds, zoom));
            painter.line_segment([top_mid, rot_pos], Stroke::new(1.5, cyan));
            painter.circle_filled(rot_pos, 5.5, Color32::from_rgb(22, 26, 34));
            painter.circle_stroke(rot_pos, 5.5, Stroke::new(1.8, cyan));

            // Direct vertex handles when exactly 1 leaf entity is selected
            if self.selection.selected.len() == 1
                && let Some(rec) = self.arena.get(self.selection.selected[0])
            {
                for v in rec.payload.editable_vertices() {
                    let sp = to_screen(v);
                    painter.circle_filled(sp, 5.0, gold);
                    painter.circle_stroke(sp, 5.0, Stroke::new(1.5, Color32::BLACK));
                }
            }
        }

        // Marquee selection rectangle
        if let Some(ActiveDrag::BoxSelect { start, current, .. }) = &self.selection.drag {
            let r = Rect::from_two_pos(to_screen(*start), to_screen(*current));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(70, 215, 255, 35));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, cyan), egui::StrokeKind::Inside);
        }
    }

    pub(super) fn paint_ruler_overlay(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(Vec2) -> Pos2,
    ) {
        if let Some((a, b)) = self.ruler_points {
            let dist = self.scene.grid.measure_world_units(a, b);
            let sa = to_screen(a);
            let sb = to_screen(b);
            painter.line_segment([sa, sb], Stroke::new(2.0, Color32::YELLOW));
            painter.text(
                sb + EguiVec2::new(8.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{dist:.1} ft"),
                egui::FontId::proportional(14.0),
                Color32::YELLOW,
            );
        }
    }
}
