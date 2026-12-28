//! Polygon, segment, and [`RegionShape`] geometric helpers for entity bounds, hit-testing, and transforms.

use crate::entities::RegionShape;
use core_geom::Polygon2D;
use core_math::Aabb2;
use glam::Vec2;

/// Minimum absolute scale factor allowed during interactive scaling to prevent degenerate collapse.
const MIN_SCALE_FACTOR: f32 = 0.05;

pub(super) fn clamp_non_zero_scale(v: f32) -> f32 {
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

pub(super) fn polygon_bounds(poly: &Polygon2D) -> Option<Aabb2> {
    Aabb2::from_points(poly.exterior.iter().copied())
}

pub(super) fn translate_polygon(poly: &mut Polygon2D, delta: Vec2) {
    for pt in &mut poly.exterior {
        *pt += delta;
    }
    for hole in &mut poly.holes {
        for pt in hole {
            *pt += delta;
        }
    }
}

pub(super) fn transform_polygon(poly: &mut Polygon2D, f: impl Fn(Vec2) -> Vec2) {
    for pt in &mut poly.exterior {
        *pt = f(*pt);
    }
    for hole in &mut poly.holes {
        for pt in hole {
            *pt = f(*pt);
        }
    }
}

pub(super) fn polygon_hit_test(poly: &Polygon2D, pt: Vec2, tol: f32) -> bool {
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

pub(super) fn region_shape_bounds(shape: &RegionShape) -> Option<Aabb2> {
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

pub(super) fn region_shape_hit_test(shape: &RegionShape, pt: Vec2, tol: f32) -> bool {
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

pub(super) fn translate_region_shape(shape: &mut RegionShape, delta: Vec2) {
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

pub(super) fn rotate_region_shape(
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

pub(super) fn scale_region_shape(shape: &mut RegionShape, sc: impl Fn(Vec2) -> Vec2, uniform: f32) {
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
