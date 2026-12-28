//! Interactive 2D viewport orchestration (camera, input dispatch, GPU pass, scene & overlays).

mod gpu_pass;
mod input_brushes;
mod input_select;
mod input_tools;
mod paint_helpers;
mod paint_overlays;
mod paint_previews;
mod paint_scene;

use super::CartoCraftApp;
use core_math::Aabb2;
use core_render::{evaluate_ghost_level, evaluate_scene_filtered};
use egui::{Color32, Pos2, Rect, Sense};
use glam::Vec2;

impl CartoCraftApp {
    pub(crate) fn draw_viewport(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let vp_size = Vec2::new(rect.width().max(1.0), rect.height().max(1.0));

        if !self.camera_initialized {
            let bounds = Aabb2::from_corners(
                Vec2::ZERO,
                Vec2::new(
                    self.scene.dimensions.0 as f32,
                    self.scene.dimensions.1 as f32,
                ),
            );
            self.camera.fit_bounds(bounds, vp_size, 0.12);
            self.camera_initialized = true;
        }

        // Scroll zoom at cursor
        if response.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1
                && let Some(pointer) = response.hover_pos()
            {
                let local = Vec2::new(pointer.x - rect.min.x, pointer.y - rect.min.y);
                let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                self.camera.zoom_at(factor, local, vp_size);
            }
        }

        // Middle or right mouse drag pans camera
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta();
            self.camera.center -= Vec2::new(d.x, d.y) / self.camera.zoom;
        }

        let camera = self.camera;
        let to_screen = |world: Vec2| -> Pos2 {
            let s = camera.world_to_screen(world, vp_size);
            Pos2::new(rect.min.x + s.x, rect.min.y + s.y)
        };
        let to_world = |screen: Pos2| -> Vec2 {
            let local = Vec2::new(screen.x - rect.min.x, screen.y - rect.min.y);
            camera.screen_to_world(local, vp_size)
        };

        let zoom = self.camera.zoom.max(0.25);
        let hit_tol = 10.0 / zoom;
        let handle_tol = 11.0 / zoom;

        // Primary mouse interaction depending on tool
        if let Some(pos) = response.interact_pointer_pos() {
            let world_pt = to_world(pos);
            let modifiers = ui.input(|i| i.modifiers);
            self.handle_tool_pointer_input(
                &response, world_pt, modifiers, hit_tol, handle_tol, zoom,
            );
        }

        // Evaluate MVCC scene + optional Ghost Level overlay AFTER input mutations for 0-frame lag!
        let eval = evaluate_scene_filtered(&self.arena, self.active_level, &self.scene.layers);
        let ghost = if self.show_ghost_level {
            self.adjacent_ghost_level()
                .map(|gl| evaluate_ghost_level(&self.arena, gl, &self.scene.layers))
        } else {
            None
        };

        // Paint scene
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 22, 28));

        let map_tl = to_screen(Vec2::ZERO);
        let map_br = to_screen(Vec2::new(
            self.scene.dimensions.0 as f32,
            self.scene.dimensions.1 as f32,
        ));
        let map_rect = Rect::from_two_pos(map_tl, map_br);
        painter.rect_filled(map_rect, 0.0, Color32::from_rgb(32, 34, 42));

        // --- REAL WGPU VIEWPORT PASS (8-Slot Terrain Splatting + Animated UV Water) ---
        let time_sec = ui.input(|i| i.time as f32);
        self.paint_gpu_viewport_pass(&painter, rect, &camera, vp_size, time_sec);

        // --- SCENE LAYERS ---
        self.paint_scene_layers(&painter, map_rect, &eval, ghost.as_ref(), &to_screen);

        // --- EDITOR OVERLAY PASS (structurally isolated from exports) ---
        self.paint_tool_previews(
            &painter,
            &to_screen,
            &to_world,
            response.hover_pos(),
            ui.input(|i| i.modifiers),
            zoom,
        );
        self.paint_selection_gizmos(&painter, &to_screen, zoom);
        self.paint_ruler_overlay(&painter, &to_screen);
    }
}
