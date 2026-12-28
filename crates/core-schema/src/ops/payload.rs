//! Inherent geometric operations on [`EntityPayload`]: bounds, hit-testing, affine transforms, and vertex editing.

use super::geometry::{
    clamp_non_zero_scale, point_to_segment_distance, polygon_bounds, polygon_hit_test,
    region_shape_bounds, region_shape_hit_test, rotate_region_shape, scale_region_shape,
    transform_polygon, translate_polygon, translate_region_shape,
};
use crate::entities::EntityPayload;
use core_math::Aabb2;
use glam::Vec2;

impl EntityPayload {
    /// Returns a short human-readable type label for UI inspectors and status readouts.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::Wall(_) => "Wall",
            Self::Portal(_) => "Portal",
            Self::Light(_) => "Light",
            Self::Floor(_) => "Floor",
            Self::Path(_) => "Path",
            Self::Stamp(_) => "Stamp",
            Self::Territory(_) => "Territory",
            Self::Label(_) => "Label",
            Self::Region(_) => "Region",
            Self::Token(_) => "Token",
            Self::Roof(_) => "Roof",
            Self::Group(_) => "Group",
        }
    }

    /// Computes the world-space axis-aligned bounding box of this entity, or `None` for empty/group payloads.
    #[must_use]
    pub fn world_bounds(&self) -> Option<Aabb2> {
        match self {
            Self::Wall(w) => Some(Aabb2::from_corners(w.a, w.b)),
            Self::Portal(p) => Some(Aabb2::from_corners(p.a, p.b)),
            Self::Light(l) => {
                let half = Vec2::splat(16.0);
                Some(Aabb2::from_corners(l.position - half, l.position + half))
            }
            Self::Floor(f) => polygon_bounds(&f.polygon),
            Self::Path(p) => Aabb2::from_points(p.points.iter().copied()),
            Self::Stamp(s) => {
                let half =
                    Vec2::new(32.0 * s.scale.x.abs(), 32.0 * s.scale.y.abs()).max(Vec2::splat(8.0));
                Some(Aabb2::from_corners(s.position - half, s.position + half))
            }
            Self::Territory(t) => polygon_bounds(&t.polygon),
            Self::Label(lb) => {
                let w = (lb.text.len().max(1) as f32) * lb.font_size * 0.35;
                let h = lb.font_size * 0.65;
                let half = Vec2::new(w.max(16.0), h.max(10.0));
                Some(Aabb2::from_corners(lb.position - half, lb.position + half))
            }
            Self::Region(r) => {
                let mut acc: Option<Aabb2> = None;
                for shape in &r.shapes {
                    if let Some(b) = region_shape_bounds(shape) {
                        acc = Some(acc.map_or(b, |prev| prev.union(&b)));
                    }
                }
                acc
            }
            Self::Token(t) => {
                let half = Vec2::splat(t.radius.max(8.0));
                Some(Aabb2::from_corners(t.position - half, t.position + half))
            }
            Self::Roof(r) => Aabb2::from_points(r.outer_corners()),
            Self::Group(_) => None,
        }
    }

    /// Returns `true` if `world_pt` hits this entity within `tolerance` world pixels.
    #[must_use]
    pub fn hit_test(&self, world_pt: Vec2, tolerance: f32) -> bool {
        let tol = tolerance.max(2.0);
        match self {
            Self::Wall(w) => point_to_segment_distance(world_pt, w.a, w.b) <= tol,
            Self::Portal(p) => point_to_segment_distance(world_pt, p.a, p.b) <= tol * 1.25,
            Self::Light(l) => world_pt.distance(l.position) <= tol.max(14.0),
            Self::Floor(f) => polygon_hit_test(&f.polygon, world_pt, tol),
            Self::Path(p) => {
                let threshold = (p.width * 0.5).max(tol);
                p.points
                    .windows(2)
                    .any(|seg| point_to_segment_distance(world_pt, seg[0], seg[1]) <= threshold)
            }
            Self::Stamp(_) | Self::Label(_) => self
                .world_bounds()
                .is_some_and(|b| b.expand(tol).contains(world_pt)),
            Self::Territory(t) => polygon_hit_test(&t.polygon, world_pt, tol),
            Self::Region(r) => r
                .shapes
                .iter()
                .any(|s| region_shape_hit_test(s, world_pt, tol)),
            Self::Token(t) => world_pt.distance(t.position) <= t.radius.max(tol),
            Self::Roof(r) => {
                let (sin, cos) = (-r.rotation_rad).sin_cos();
                let d = world_pt - r.center;
                let local = Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
                let pad = r.overhang.max(0.0) + tol;
                local.x.abs() <= r.size.x.abs().max(16.0) * 0.5 + pad
                    && local.y.abs() <= r.size.y.abs().max(16.0) * 0.5 + pad
            }
            Self::Group(_) => false,
        }
    }

    /// Translates this entity by `delta` in world pixels.
    pub fn translate(&mut self, delta: Vec2) {
        match self {
            Self::Wall(w) => {
                w.a += delta;
                w.b += delta;
            }
            Self::Portal(p) => {
                p.a += delta;
                p.b += delta;
            }
            Self::Light(l) => l.position += delta,
            Self::Floor(f) => translate_polygon(&mut f.polygon, delta),
            Self::Path(p) => {
                for pt in &mut p.points {
                    *pt += delta;
                }
            }
            Self::Stamp(s) => s.position += delta,
            Self::Territory(t) => translate_polygon(&mut t.polygon, delta),
            Self::Label(lb) => lb.position += delta,
            Self::Region(r) => {
                for shape in &mut r.shapes {
                    translate_region_shape(shape, delta);
                }
            }
            Self::Token(t) => t.position += delta,
            Self::Roof(r) => r.center += delta,
            Self::Group(_) => {}
        }
    }

    /// Rotates this entity around `pivot` by `angle_rad` radians.
    pub fn rotate_around(&mut self, pivot: Vec2, angle_rad: f32) {
        let (sin, cos) = angle_rad.sin_cos();
        let rot = |pt: Vec2| -> Vec2 {
            let d = pt - pivot;
            pivot + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
        };
        match self {
            Self::Wall(w) => {
                w.a = rot(w.a);
                w.b = rot(w.b);
            }
            Self::Portal(p) => {
                p.a = rot(p.a);
                p.b = rot(p.b);
            }
            Self::Light(l) => l.position = rot(l.position),
            Self::Floor(f) => transform_polygon(&mut f.polygon, rot),
            Self::Path(p) => {
                for pt in &mut p.points {
                    *pt = rot(*pt);
                }
            }
            Self::Stamp(s) => {
                s.position = rot(s.position);
                s.rotation_rad += angle_rad;
            }
            Self::Territory(t) => transform_polygon(&mut t.polygon, rot),
            Self::Label(lb) => {
                lb.position = rot(lb.position);
                lb.rotation_rad += angle_rad;
            }
            Self::Region(r) => {
                for shape in &mut r.shapes {
                    rotate_region_shape(shape, pivot, angle_rad, rot);
                }
            }
            Self::Token(t) => t.position = rot(t.position),
            Self::Roof(r) => {
                r.center = rot(r.center);
                r.rotation_rad += angle_rad;
            }
            Self::Group(_) => {}
        }
    }

    /// Scales this entity around `pivot` by `(scale.x, scale.y)` (clamping near-zero factors safely).
    pub fn scale_around(&mut self, pivot: Vec2, scale: Vec2) {
        let sx = clamp_non_zero_scale(scale.x);
        let sy = clamp_non_zero_scale(scale.y);
        let uniform = (sx.abs() + sy.abs()) * 0.5;
        let sc = |pt: Vec2| -> Vec2 {
            let d = pt - pivot;
            pivot + Vec2::new(d.x * sx, d.y * sy)
        };
        match self {
            Self::Wall(w) => {
                w.a = sc(w.a);
                w.b = sc(w.b);
            }
            Self::Portal(p) => {
                p.a = sc(p.a);
                p.b = sc(p.b);
            }
            Self::Light(l) => {
                l.position = sc(l.position);
                l.bright_radius = (l.bright_radius * uniform).max(4.0);
                l.dim_radius = (l.dim_radius * uniform).max(l.bright_radius);
            }
            Self::Floor(f) => transform_polygon(&mut f.polygon, sc),
            Self::Path(p) => {
                for pt in &mut p.points {
                    *pt = sc(*pt);
                }
                p.width = (p.width * uniform).max(1.0);
            }
            Self::Stamp(s) => {
                s.position = sc(s.position);
                s.scale = Vec2::new(s.scale.x * sx, s.scale.y * sy);
            }
            Self::Territory(t) => transform_polygon(&mut t.polygon, sc),
            Self::Label(lb) => {
                lb.position = sc(lb.position);
                lb.font_size = (lb.font_size * uniform).clamp(6.0, 256.0);
            }
            Self::Region(r) => {
                for shape in &mut r.shapes {
                    scale_region_shape(shape, sc, uniform);
                }
            }
            Self::Token(t) => {
                t.position = sc(t.position);
                t.radius = (t.radius * uniform).clamp(8.0, 512.0);
            }
            Self::Roof(r) => {
                r.center = sc(r.center);
                r.size = Vec2::new(
                    (r.size.x * sx.abs()).max(24.0),
                    (r.size.y * sy.abs()).max(24.0),
                );
            }
            Self::Group(_) => {}
        }
    }

    /// Mirrors this entity horizontally across the vertical axis `x = pivot_x`.
    pub fn flip_horizontal(&mut self, pivot_x: f32) {
        self.scale_around(Vec2::new(pivot_x, 0.0), Vec2::new(-1.0, 1.0));
    }

    /// Mirrors this entity vertically across the horizontal axis `y = pivot_y`.
    pub fn flip_vertical(&mut self, pivot_y: f32) {
        self.scale_around(Vec2::new(0.0, pivot_y), Vec2::new(1.0, -1.0));
    }

    /// Returns directly editable vertex handles for single-entity vertex manipulation.
    #[must_use]
    pub fn editable_vertices(&self) -> Vec<Vec2> {
        match self {
            Self::Wall(w) => vec![w.a, w.b],
            Self::Portal(p) => vec![p.a, p.b],
            Self::Floor(f) => f.polygon.exterior.clone(),
            Self::Path(p) => p.points.clone(),
            Self::Territory(t) => t.polygon.exterior.clone(),
            Self::Roof(r) => r.base_corners().to_vec(),
            _ => Vec::new(),
        }
    }

    /// Moves editable vertex `index` to `pos`; returns `true` if the index was valid.
    pub fn set_vertex(&mut self, index: usize, pos: Vec2) -> bool {
        match self {
            Self::Wall(w) => match index {
                0 => {
                    w.a = pos;
                    true
                }
                1 => {
                    w.b = pos;
                    true
                }
                _ => false,
            },
            Self::Portal(p) => match index {
                0 => {
                    p.a = pos;
                    true
                }
                1 => {
                    p.b = pos;
                    true
                }
                _ => false,
            },
            Self::Floor(f) => {
                if let Some(v) = f.polygon.exterior.get_mut(index) {
                    *v = pos;
                    true
                } else {
                    false
                }
            }
            Self::Path(p) => {
                if let Some(v) = p.points.get_mut(index) {
                    *v = pos;
                    true
                } else {
                    false
                }
            }
            Self::Territory(t) => {
                if let Some(v) = t.polygon.exterior.get_mut(index) {
                    *v = pos;
                    true
                } else {
                    false
                }
            }
            Self::Roof(r) => {
                if index >= 4 {
                    return false;
                }
                let corners = r.base_corners();
                let opposite = corners[(index + 2) % 4];
                let new_center = (pos + opposite) * 0.5;
                let (sin, cos) = (-r.rotation_rad).sin_cos();
                let diff = pos - opposite;
                let local = Vec2::new(diff.x * cos - diff.y * sin, diff.x * sin + diff.y * cos);
                r.center = new_center;
                r.size = Vec2::new(local.x.abs().max(24.0), local.y.abs().max(24.0));
                true
            }
            _ => false,
        }
    }
}
