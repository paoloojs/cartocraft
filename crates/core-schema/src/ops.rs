//! Pure-Rust geometric hit-testing, bounding boxes, affine transforms, vertex editing,
//! and JSON clipboard serialization for [`EntityPayload`].

use crate::atlas::SCHEMA_VERSION;
use crate::entities::{EntityPayload, RegionShape};
use crate::ids::LayerId;
use core_geom::Polygon2D;
use core_math::Aabb2;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Minimum absolute scale factor allowed during interactive scaling to prevent degenerate collapse.
const MIN_SCALE_FACTOR: f32 = 0.05;

/// A single entity entry serialized into the JSON clipboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    /// Owning compositing layer identifier.
    pub layer_id: LayerId,
    /// Bitmask of vertical levels on which this entity appears.
    pub levels_mask: u64,
    /// Cloned leaf entity payload (never a raw `Group` referencing stale IDs).
    pub payload: EntityPayload,
}

/// Group definition preserved across clipboard copy/paste using indices into [`ClipboardBundle::entries`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardGroup {
    /// Group display name.
    pub name: String,
    /// Owning layer identifier for the group container.
    pub layer_id: LayerId,
    /// Bitmask of vertical levels for the group container.
    pub levels_mask: u64,
    /// Indices into [`ClipboardBundle::entries`] that belong to this group.
    pub member_indices: Vec<usize>,
}

/// Self-contained JSON clipboard payload for Copy / Paste / Duplicate workflows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipboardBundle {
    /// Schema version matching [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Copied leaf entities.
    pub entries: Vec<ClipboardEntry>,
    /// Preserved top-level group memberships over `entries`.
    #[serde(default)]
    pub groups: Vec<ClipboardGroup>,
}

impl ClipboardBundle {
    /// Creates a new clipboard bundle stamped with the current [`SCHEMA_VERSION`].
    #[must_use]
    pub const fn new(entries: Vec<ClipboardEntry>, groups: Vec<ClipboardGroup>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            entries,
            groups,
        }
    }

    /// Serializes this clipboard bundle into compact JSON text.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if serialization fails.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Deserializes a clipboard bundle from JSON text.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if the text is not a valid [`ClipboardBundle`].
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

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

fn clamp_non_zero_scale(v: f32) -> f32 {
    if v.abs() < MIN_SCALE_FACTOR {
        if v.is_sign_negative() {
            -MIN_SCALE_FACTOR
        } else {
            MIN_SCALE_FACTOR
        }
    } else {
        v
    }
}

fn polygon_bounds(poly: &Polygon2D) -> Option<Aabb2> {
    Aabb2::from_points(poly.exterior.iter().copied())
}

fn translate_polygon(poly: &mut Polygon2D, delta: Vec2) {
    for pt in &mut poly.exterior {
        *pt += delta;
    }
    for hole in &mut poly.holes {
        for pt in hole {
            *pt += delta;
        }
    }
}

fn transform_polygon(poly: &mut Polygon2D, f: impl Fn(Vec2) -> Vec2) {
    for pt in &mut poly.exterior {
        *pt = f(*pt);
    }
    for hole in &mut poly.holes {
        for pt in hole {
            *pt = f(*pt);
        }
    }
}

fn polygon_hit_test(poly: &Polygon2D, pt: Vec2, tol: f32) -> bool {
    if poly.exterior.len() < 3 {
        return false;
    }
    if point_in_ring(&poly.exterior, pt) && !poly.holes.iter().any(|h| point_in_ring(h, pt)) {
        return true;
    }
    ring_edge_distance(&poly.exterior, pt) <= tol
}

fn point_in_ring(ring: &[Vec2], pt: Vec2) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let pi = ring[i];
        let pj = ring[j];
        let intersects = ((pi.y > pt.y) != (pj.y > pt.y))
            && (pt.x < (pj.x - pi.x) * (pt.y - pi.y) / (pj.y - pi.y + f32::EPSILON) + pi.x);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn ring_edge_distance(ring: &[Vec2], pt: Vec2) -> f32 {
    if ring.len() < 2 {
        return f32::INFINITY;
    }
    let mut best = f32::INFINITY;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        best = best.min(point_to_segment_distance(pt, a, b));
    }
    best
}

/// Computes the Euclidean distance from `pt` to line segment `a..b`.
#[must_use]
pub fn point_to_segment_distance(pt: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= 1e-6 {
        return pt.distance(a);
    }
    let t = ((pt - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    pt.distance(proj)
}

fn region_shape_bounds(shape: &RegionShape) -> Option<Aabb2> {
    match shape {
        RegionShape::Rectangle { min, max } => Some(Aabb2::from_corners(*min, *max)),
        RegionShape::Circle { center, radius } => {
            let r = Vec2::splat(radius.abs());
            Some(Aabb2::from_corners(*center - r, *center + r))
        }
        RegionShape::Cone {
            origin,
            length,
            direction_rad,
            angle_rad,
        } => {
            let half = angle_rad * 0.5;
            let p1 = *origin
                + Vec2::new((direction_rad - half).cos(), (direction_rad - half).sin()) * *length;
            let p2 = *origin
                + Vec2::new((direction_rad + half).cos(), (direction_rad + half).sin()) * *length;
            let p3 = *origin + Vec2::new(direction_rad.cos(), direction_rad.sin()) * *length;
            Aabb2::from_points([*origin, p1, p2, p3])
        }
        RegionShape::Polygon(poly) => polygon_bounds(poly),
    }
}

fn region_shape_hit_test(shape: &RegionShape, pt: Vec2, tol: f32) -> bool {
    match shape {
        RegionShape::Rectangle { min, max } => {
            Aabb2::from_corners(*min, *max).expand(tol).contains(pt)
        }
        RegionShape::Circle { center, radius } => pt.distance(*center) <= radius.abs() + tol,
        RegionShape::Cone {
            origin,
            length,
            direction_rad,
            angle_rad,
        } => {
            let d = pt - *origin;
            let dist = d.length();
            if dist > *length + tol {
                return false;
            }
            if dist <= tol {
                return true;
            }
            let ang = d.y.atan2(d.x);
            let mut diff = (ang - *direction_rad) % std::f32::consts::TAU;
            if diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            if diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            diff.abs() <= angle_rad * 0.5 + 0.05
        }
        RegionShape::Polygon(poly) => polygon_hit_test(poly, pt, tol),
    }
}

fn translate_region_shape(shape: &mut RegionShape, delta: Vec2) {
    match shape {
        RegionShape::Rectangle { min, max } => {
            *min += delta;
            *max += delta;
        }
        RegionShape::Circle { center, .. } => *center += delta,
        RegionShape::Cone { origin, .. } => *origin += delta,
        RegionShape::Polygon(poly) => translate_polygon(poly, delta),
    }
}

fn rotate_region_shape(
    shape: &mut RegionShape,
    _pivot: Vec2,
    angle_rad: f32,
    rot: impl Fn(Vec2) -> Vec2,
) {
    match shape {
        RegionShape::Rectangle { min, max } => {
            let corners = [
                rot(*min),
                rot(Vec2::new(max.x, min.y)),
                rot(*max),
                rot(Vec2::new(min.x, max.y)),
            ];
            if let Some(b) = Aabb2::from_points(corners) {
                *min = b.min;
                *max = b.max;
            }
        }
        RegionShape::Circle { center, .. } => *center = rot(*center),
        RegionShape::Cone {
            origin,
            direction_rad,
            ..
        } => {
            *origin = rot(*origin);
            *direction_rad += angle_rad;
        }
        RegionShape::Polygon(poly) => transform_polygon(poly, rot),
    }
}

fn scale_region_shape(shape: &mut RegionShape, sc: impl Fn(Vec2) -> Vec2, uniform: f32) {
    match shape {
        RegionShape::Rectangle { min, max } => {
            let a = sc(*min);
            let b = sc(*max);
            let bounds = Aabb2::from_corners(a, b);
            *min = bounds.min;
            *max = bounds.max;
        }
        RegionShape::Circle { center, radius } => {
            *center = sc(*center);
            *radius = (*radius * uniform).max(4.0);
        }
        RegionShape::Cone { origin, length, .. } => {
            *origin = sc(*origin);
            *length = (*length * uniform).max(8.0);
        }
        RegionShape::Polygon(poly) => transform_polygon(poly, sc),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{ColorRgba, FloorPolyEntity, RoofEntity, WallEntity};
    use core_geom::RoofStyle;

    #[test]
    fn wall_translate_rotate_scale_and_vertex_edit() {
        let mut wall = EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
        ));

        assert!(wall.hit_test(Vec2::new(50.0, 3.0), 5.0));
        assert!(!wall.hit_test(Vec2::new(50.0, 20.0), 5.0));

        wall.translate(Vec2::new(10.0, 20.0));
        assert_eq!(
            wall.editable_vertices(),
            vec![Vec2::new(10.0, 20.0), Vec2::new(110.0, 20.0)]
        );

        wall.rotate_around(Vec2::new(10.0, 20.0), std::f32::consts::FRAC_PI_2);
        let verts = wall.editable_vertices();
        assert!((verts[1].x - 10.0).abs() < 1e-3);
        assert!((verts[1].y - 120.0).abs() < 1e-3);

        assert!(wall.set_vertex(1, Vec2::new(10.0, 220.0)));
        assert_eq!(wall.editable_vertices()[1], Vec2::new(10.0, 220.0));
    }

    #[test]
    fn floor_polygon_hit_test_respects_holes_and_clipboard_round_trip() {
        let poly = Polygon2D {
            exterior: vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(200.0, 0.0),
                Vec2::new(200.0, 200.0),
                Vec2::new(0.0, 200.0),
            ],
            holes: vec![vec![
                Vec2::new(60.0, 60.0),
                Vec2::new(140.0, 60.0),
                Vec2::new(140.0, 140.0),
                Vec2::new(60.0, 140.0),
            ]],
        };
        let floor = EntityPayload::Floor(FloorPolyEntity {
            polygon: poly,
            color: ColorRgba::WHITE,
            fill_asset: None,
        });

        assert!(floor.hit_test(Vec2::new(20.0, 20.0), 4.0));
        assert!(!floor.hit_test(Vec2::new(100.0, 100.0), 4.0));

        let bundle = ClipboardBundle::new(
            vec![ClipboardEntry {
                layer_id: LayerId(2),
                levels_mask: 1,
                payload: floor,
            }],
            vec![ClipboardGroup {
                name: "Hall".to_string(),
                layer_id: LayerId(3),
                levels_mask: 1,
                member_indices: vec![0],
            }],
        );
        let json = bundle.to_json().expect("serialize clipboard");
        let parsed = ClipboardBundle::from_json(&json).expect("deserialize clipboard");
        assert_eq!(parsed, bundle);
    }

    #[test]
    fn roof_entity_hit_test_transform_and_corner_resize() {
        let mut roof = EntityPayload::Roof(RoofEntity {
            center: Vec2::new(200.0, 200.0),
            size: Vec2::new(160.0, 100.0),
            rotation_rad: 0.0,
            style: RoofStyle::Dormer,
            pitch_deg: 35.0,
            overhang: 10.0,
            dormer_count: 2,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
            color: ColorRgba::new(0.65, 0.30, 0.22, 1.0),
            fill_asset: None,
        });

        assert_eq!(roof.kind_label(), "Roof");
        assert!(roof.hit_test(Vec2::new(200.0, 200.0), 4.0));
        assert!(!roof.hit_test(Vec2::new(400.0, 400.0), 4.0));
        assert_eq!(roof.editable_vertices().len(), 4);

        roof.translate(Vec2::new(50.0, -20.0));
        assert!(roof.hit_test(Vec2::new(250.0, 180.0), 4.0));

        // Dragging bottom-right corner keeps top-left corner anchored
        let before_tl = roof.editable_vertices()[0];
        assert!(roof.set_vertex(2, Vec2::new(400.0, 300.0)));
        let after_tl = roof.editable_vertices()[0];
        assert!((before_tl - after_tl).length() < 1e-2);
    }
}
