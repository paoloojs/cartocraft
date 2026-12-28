//! Axis-aligned 2D bounding boxes in world-space floating-point coordinates.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// An axis-aligned 2D bounding box defined by inclusive `min` and `max` corners.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb2 {
    /// Minimum corner `(min_x, min_y)`.
    pub min: Vec2,
    /// Maximum corner `(max_x, max_y)`.
    pub max: Vec2,
}

impl Aabb2 {
    /// Creates an AABB normalized so `min <= max` component-wise.
    #[must_use]
    pub fn from_corners(a: Vec2, b: Vec2) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Creates an AABB centered at `center` with half-extents `half_size`.
    #[must_use]
    pub fn from_center_half_size(center: Vec2, half_size: Vec2) -> Self {
        let h = half_size.abs();
        Self {
            min: center - h,
            max: center + h,
        }
    }

    /// Computes the bounding box enclosing an iterator of points, returning `None` if empty.
    #[must_use]
    pub fn from_points(points: impl IntoIterator<Item = Vec2>) -> Option<Self> {
        let mut iter = points.into_iter();
        let first = iter.next()?;
        let mut min = first;
        let mut max = first;
        for p in iter {
            min = min.min(p);
            max = max.max(p);
        }
        Some(Self { min, max })
    }

    /// Returns the width and height of the bounding box.
    #[must_use]
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// Returns the geometric center of the bounding box.
    #[must_use]
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Returns `true` if `point` lies inside or on the boundary of this AABB.
    #[must_use]
    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    /// Returns `true` if this AABB overlaps or touches `other`.
    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    /// Returns the smallest AABB containing both `self` and `other`.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Expands all sides outward by `margin`.
    #[must_use]
    pub fn expand(&self, margin: f32) -> Self {
        let m = Vec2::splat(margin.max(0.0));
        Self {
            min: self.min - m,
            max: self.max + m,
        }
    }
}
