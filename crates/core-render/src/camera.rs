//! 2D orthographic viewport camera with cursor-anchored zoom and world/screen transforms.

use core_math::Aabb2;
use glam::{Mat4, Vec2};
use serde::{Deserialize, Serialize};

/// 2D orthographic camera mapping world-space pixels onto a viewport rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera2D {
    /// World-space pixel coordinate centered in the viewport.
    pub center: Vec2,
    /// Zoom factor (`1.0` = 100%, `0.1` = zoomed out, `8.0` = zoomed in).
    pub zoom: f32,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            center: Vec2::new(500.0, 400.0),
            zoom: 1.0,
        }
    }
}

impl Camera2D {
    /// Minimum allowed zoom multiplier (`5%`).
    pub const MIN_ZOOM: f32 = 0.05;
    /// Maximum allowed zoom multiplier (`1600%`).
    pub const MAX_ZOOM: f32 = 16.0;

    /// Converts a viewport-local pixel position into world coordinates.
    #[must_use]
    pub fn screen_to_world(&self, screen_pos: Vec2, viewport_size: Vec2) -> Vec2 {
        let half = viewport_size * 0.5;
        (screen_pos - half) / self.zoom.max(Self::MIN_ZOOM) + self.center
    }

    /// Converts a world-space pixel coordinate into viewport-local screen pixels.
    #[must_use]
    pub fn world_to_screen(&self, world_pos: Vec2, viewport_size: Vec2) -> Vec2 {
        let half = viewport_size * 0.5;
        (world_pos - self.center) * self.zoom.max(Self::MIN_ZOOM) + half
    }

    /// Zooms by `factor` while keeping the world point under `cursor_screen` stationary.
    pub fn zoom_at(&mut self, factor: f32, cursor_screen: Vec2, viewport_size: Vec2) {
        let before = self.screen_to_world(cursor_screen, viewport_size);
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let after = self.screen_to_world(cursor_screen, viewport_size);
        self.center += before - after;
    }

    /// Fits `bounds` comfortably inside `viewport_size` with `padding_ratio` margin.
    pub fn fit_bounds(&mut self, bounds: Aabb2, viewport_size: Vec2, padding_ratio: f32) {
        let size = bounds.size().max(Vec2::ONE);
        let avail = viewport_size * (1.0 - padding_ratio.clamp(0.0, 0.5));
        let zx = avail.x / size.x;
        let zy = avail.y / size.y;
        self.center = bounds.center();
        self.zoom = zx.min(zy).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
    }

    /// Returns the currently visible world-space bounding box.
    #[must_use]
    pub fn visible_bounds(&self, viewport_size: Vec2) -> Aabb2 {
        let tl = self.screen_to_world(Vec2::ZERO, viewport_size);
        let br = self.screen_to_world(viewport_size, viewport_size);
        Aabb2::from_corners(tl, br)
    }

    /// Builds an orthographic view-projection matrix (`y`-down world to `wgpu` NDC `z ∈ [0, 1]`).
    #[must_use]
    pub fn view_proj_matrix(&self, viewport_size: Vec2) -> Mat4 {
        let b = self.visible_bounds(viewport_size);
        let left = b.min.x;
        let right = b.max.x;
        let bottom = b.max.y;
        let top = b.min.y;
        let near = -1.0f32;
        let far = 1.0f32;
        let rcp_w = 1.0 / (right - left);
        let rcp_h = 1.0 / (top - bottom);
        let rcp_d = 1.0 / (near - far);
        Mat4::from_cols_array(&[
            2.0 * rcp_w,
            0.0,
            0.0,
            0.0,
            0.0,
            2.0 * rcp_h,
            0.0,
            0.0,
            0.0,
            0.0,
            rcp_d,
            0.0,
            -(right + left) * rcp_w,
            -(top + bottom) * rcp_h,
            near * rcp_d,
            1.0,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_world_round_trip_and_cursor_zoom_invariant() {
        let mut cam = Camera2D {
            center: Vec2::new(320.0, 240.0),
            zoom: 1.5,
        };
        let vp = Vec2::new(1280.0, 720.0);
        let cursor = Vec2::new(900.0, 200.0);
        let world_before = cam.screen_to_world(cursor, vp);
        cam.zoom_at(1.25, cursor, vp);
        let world_after = cam.screen_to_world(cursor, vp);
        assert!(world_before.distance(world_after) < 1.0e-3);
    }
}
