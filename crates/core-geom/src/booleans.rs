//! Exact integer-backed 2D polygon boolean operations and winding utilities.

use core_math::FixedPoint2;
use glam::Vec2;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use serde::{Deserialize, Serialize};

/// A 2D polygon consisting of an outer boundary ring and zero or more interior hole rings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Polygon2D {
    /// Outer perimeter ring (world-space pixels).
    pub exterior: Vec<Vec2>,
    /// Interior cutout hole rings (world-space pixels).
    pub holes: Vec<Vec<Vec2>>,
}

impl Polygon2D {
    /// Creates a simple hole-free polygon from an outer ring.
    #[must_use]
    pub fn from_exterior(exterior: Vec<Vec2>) -> Self {
        Self {
            exterior,
            holes: Vec::new(),
        }
    }

    /// Creates an axis-aligned rectangle polygon.
    #[must_use]
    pub fn rect(min: Vec2, max: Vec2) -> Self {
        Self::from_exterior(vec![
            Vec2::new(min.x, min.y),
            Vec2::new(max.x, min.y),
            Vec2::new(max.x, max.y),
            Vec2::new(min.x, max.y),
        ])
    }

    /// Computes total net area (exterior minus holes) in squared world pixels.
    #[must_use]
    pub fn area(&self) -> f64 {
        let outer = ring_signed_area(&self.exterior).abs();
        let holes: f64 = self.holes.iter().map(|h| ring_signed_area(h).abs()).sum();
        (outer - holes).max(0.0)
    }

    /// Returns `true` if `point` lies inside the exterior ring and outside all hole rings.
    #[must_use]
    pub fn contains_point(&self, point: Vec2) -> bool {
        if !point_in_ring(point, &self.exterior) {
            return false;
        }
        !self.holes.iter().any(|hole| point_in_ring(point, hole))
    }
}

/// Supported 2D polygon boolean set operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BooleanOp {
    /// Set union (`A ∪ B`).
    Union,
    /// Set difference (`A \ B`).
    Difference,
    /// Set intersection (`A ∩ B`).
    Intersection,
    /// Symmetric difference (`A ⊕ B`).
    Xor,
}

/// Executes an exact integer-coordinate boolean operation between two polygon sets.
///
/// Coordinates are quantized via [`FixedPoint2`] (`1024` sub-pixel units per pixel)
/// prior to clipping and converted back to `Vec2` on output.
#[must_use]
pub fn boolean_op(subject: &[Polygon2D], clip: &[Polygon2D], op: BooleanOp) -> Vec<Polygon2D> {
    let subj_shapes = to_int_shapes(subject);
    let clip_shapes = to_int_shapes(clip);

    let rule = match op {
        BooleanOp::Union => OverlayRule::Union,
        BooleanOp::Difference => OverlayRule::Difference,
        BooleanOp::Intersection => OverlayRule::Intersect,
        BooleanOp::Xor => OverlayRule::Xor,
    };

    let mut overlay = Overlay::from_subj_and_clip(&subj_shapes, &clip_shapes);
    let shapes = overlay.overlay(rule, FillRule::NonZero);

    shapes
        .into_iter()
        .filter_map(|shape| {
            let mut contours = shape.into_iter();
            let outer = contours.next()?;
            let exterior = from_int_ring(&outer);
            if exterior.len() < 3 {
                return None;
            }
            let holes = contours
                .map(|c| from_int_ring(&c))
                .filter(|r| r.len() >= 3)
                .collect();
            Some(Polygon2D { exterior, holes })
        })
        .collect()
}

/// Computes the signed Shoelace area of a closed 2D ring.
#[must_use]
pub fn ring_signed_area(ring: &[Vec2]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        sum += f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y);
    }
    sum * 0.5
}

/// Ray-casting point-in-ring test (even-odd rule).
#[must_use]
pub fn point_in_ring(point: Vec2, ring: &[Vec2]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let pi = ring[i];
        let pj = ring[j];
        let intersects = ((pi.y > point.y) != (pj.y > point.y))
            && (point.x < (pj.x - pi.x) * (point.y - pi.y) / (pj.y - pi.y) + pi.x);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn to_int_shapes(polys: &[Polygon2D]) -> Vec<Vec<Vec<IntPoint>>> {
    polys
        .iter()
        .filter(|p| p.exterior.len() >= 3)
        .map(|p| {
            let mut shape = Vec::with_capacity(1 + p.holes.len());
            shape.push(to_int_ring(&p.exterior));
            for hole in &p.holes {
                if hole.len() >= 3 {
                    shape.push(to_int_ring(hole));
                }
            }
            shape
        })
        .collect()
}

fn to_int_ring(ring: &[Vec2]) -> Vec<IntPoint> {
    ring.iter()
        .map(|&v| {
            let fp = FixedPoint2::from_vec2(v);
            IntPoint::new(
                fp.x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                fp.y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            )
        })
        .collect()
}

fn from_int_ring(ring: &[IntPoint]) -> Vec<Vec2> {
    ring.iter()
        .map(|p| FixedPoint2::new(i64::from(p.x), i64::from(p.y)).to_vec2())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_and_difference_of_overlapping_rects() {
        let a = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(100.0, 100.0));
        let b = Polygon2D::rect(Vec2::new(50.0, 0.0), Vec2::new(150.0, 100.0));

        let united = boolean_op(
            std::slice::from_ref(&a),
            std::slice::from_ref(&b),
            BooleanOp::Union,
        );
        let total_union_area: f64 = united.iter().map(Polygon2D::area).sum();
        assert!((total_union_area - 15_000.0).abs() < 1.0);

        let diff = boolean_op(&[a], &[b], BooleanOp::Difference);
        let total_diff_area: f64 = diff.iter().map(Polygon2D::area).sum();
        assert!((total_diff_area - 5_000.0).abs() < 1.0);
    }

    #[test]
    fn difference_carves_interior_hole() {
        let outer = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(100.0, 100.0));
        let inner = Polygon2D::rect(Vec2::new(25.0, 25.0), Vec2::new(75.0, 75.0));
        let result = boolean_op(&[outer], &[inner], BooleanOp::Difference);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].holes.len(), 1);
        assert!((result[0].area() - 7_500.0).abs() < 1.0);
        assert!(!result[0].contains_point(Vec2::new(50.0, 50.0)));
        assert!(result[0].contains_point(Vec2::new(10.0, 10.0)));
    }
}
