//! Spatial wall indexing (`rstar::RTree`) and angular Line-of-Sight visibility sweep.

use glam::Vec2;
use rstar::{AABB, RTree, RTreeObject};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Sensory channel evaluated during visibility or collision queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SenseKind {
    /// Visual line-of-sight.
    Sight,
    /// Light propagation.
    Light,
    /// Acoustic propagation.
    Sound,
    /// Physical token movement collision.
    Move,
}

/// Blocking policy for a sensory channel on a wall segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SenseBlock {
    /// Does not block the sense.
    None,
    /// Completely blocks the sense.
    #[default]
    Opaque,
    /// Allows seeing *into* the terrain feature but not *through* a second terrain wall.
    Terrain,
}

/// Interactive door/portal state attached to a wall segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DoorState {
    /// Solid wall (not a portal).
    #[default]
    None,
    /// Closed passable door (blocks sight/light/move until opened).
    Closed,
    /// Open door (transparent & passable).
    Open,
    /// Locked door (blocks until unlocked & opened).
    Locked,
    /// Secret door (indistinguishable from a wall to players until opened).
    SecretClosed,
}

/// Directional blocking rule (supports one-way cliffs/balconies).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WallDirection {
    /// Blocks equally from both sides.
    #[default]
    Both,
    /// Blocks only rays approaching from the left normal of `a -> b`.
    LeftOnly,
    /// Blocks only rays approaching from the right normal of `a -> b`.
    RightOnly,
}

/// A single 2D barrier segment stored in the spatial visibility index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallSegment {
    /// Unique identifier matching the owning `WallEntity` or `PortalEntity`.
    pub id: u64,
    /// Segment start endpoint (world pixels).
    pub a: Vec2,
    /// Segment end endpoint (world pixels).
    pub b: Vec2,
    /// Sight blocking policy.
    pub sight: SenseBlock,
    /// Light blocking policy.
    pub light: SenseBlock,
    /// Sound blocking policy.
    pub sound: SenseBlock,
    /// Whether physical movement is blocked.
    pub blocks_move: bool,
    /// Portal state (`Open` bypasses opaque blocking).
    pub door_state: DoorState,
    /// One-way vs. two-way blocking direction.
    pub direction: WallDirection,
    /// Bitmask of vertical scene levels to which this wall belongs.
    pub levels_mask: u64,
}

impl WallSegment {
    /// Creates a standard opaque wall on level bit `1` (level 0).
    #[must_use]
    pub const fn opaque(id: u64, a: Vec2, b: Vec2) -> Self {
        Self {
            id,
            a,
            b,
            sight: SenseBlock::Opaque,
            light: SenseBlock::Opaque,
            sound: SenseBlock::Opaque,
            blocks_move: true,
            door_state: DoorState::None,
            direction: WallDirection::Both,
            levels_mask: 1,
        }
    }

    /// Returns `true` if this segment actively blocks `sense` from `origin` on `level_bit`.
    #[must_use]
    pub fn blocks_from(&self, origin: Vec2, sense: SenseKind, level_bit: u64) -> bool {
        if (self.levels_mask & level_bit) == 0 {
            return false;
        }
        if matches!(self.door_state, DoorState::Open) {
            return false;
        }
        let blocks_sense = match sense {
            SenseKind::Sight => !matches!(self.sight, SenseBlock::None),
            SenseKind::Light => !matches!(self.light, SenseBlock::None),
            SenseKind::Sound => !matches!(self.sound, SenseBlock::None),
            SenseKind::Move => self.blocks_move,
        };
        if !blocks_sense {
            return false;
        }
        match self.direction {
            WallDirection::Both => true,
            WallDirection::LeftOnly | WallDirection::RightOnly => {
                let ab = self.b - self.a;
                let ao = origin - self.a;
                let cross = ab.x * ao.y - ab.y * ao.x;
                match self.direction {
                    WallDirection::LeftOnly => cross > 0.0,
                    WallDirection::RightOnly => cross < 0.0,
                    WallDirection::Both => true,
                }
            }
        }
    }
}

impl RTreeObject for WallSegment {
    type Envelope = AABB<[f32; 2]>;

    fn envelope(&self) -> Self::Envelope {
        let min = self.a.min(self.b);
        let max = self.a.max(self.b);
        AABB::from_corners([min.x, min.y], [max.x, max.y])
    }
}

/// R*-Tree spatial index accelerating visibility, lighting, and collision queries.
#[derive(Debug, Clone, Default)]
pub struct WallSpatialIndex {
    tree: RTree<WallSegment>,
}

impl WallSpatialIndex {
    /// Bulk-loads wall segments into an optimized R*-Tree.
    #[must_use]
    pub fn bulk_load(segments: Vec<WallSegment>) -> Self {
        Self {
            tree: RTree::bulk_load(segments),
        }
    }

    /// Returns the number of indexed wall segments.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tree.size()
    }

    /// Returns `true` if no wall segments are indexed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tree.size() == 0
    }

    /// Queries all wall segments whose bounding box intersects `[min, max]`.
    pub fn query_aabb(&self, min: Vec2, max: Vec2) -> impl Iterator<Item = &WallSegment> {
        let env = AABB::from_corners([min.x, min.y], [max.x, max.y]);
        self.tree.locate_in_envelope_intersecting(env)
    }
}

/// Computes a closed visibility/light polygon around `origin` up to `radius`.
///
/// Casts angular rays toward all nearby blocking wall endpoints (with `±ε` jitter
/// to peek past corners) plus a uniform bounding circle ring, returning vertices
/// ordered counter-clockwise by angle.
#[must_use]
pub fn compute_visibility_polygon(
    origin: Vec2,
    radius: f32,
    sense: SenseKind,
    level_bit: u64,
    index: &WallSpatialIndex,
) -> Vec<Vec2> {
    let r = radius.max(1.0);
    let min = origin - Vec2::splat(r);
    let max = origin + Vec2::splat(r);

    let active_walls: Vec<WallSegment> = index
        .query_aabb(min, max)
        .copied()
        .filter(|w| w.blocks_from(origin, sense, level_bit))
        .collect();

    const CIRCLE_SEGMENTS: usize = 64;
    const ANGLE_EPS: f32 = 1.0e-4;

    let mut angles = Vec::with_capacity(CIRCLE_SEGMENTS + active_walls.len() * 6);
    for i in 0..CIRCLE_SEGMENTS {
        let a = -PI + (i as f32) * (TAU / CIRCLE_SEGMENTS as f32);
        angles.push(a);
    }

    for wall in &active_walls {
        for endpoint in [wall.a, wall.b] {
            let delta = endpoint - origin;
            if delta.length_squared() > 1.0e-6 {
                let base = delta.y.atan2(delta.x);
                angles.push(normalize_angle(base - ANGLE_EPS));
                angles.push(base);
                angles.push(normalize_angle(base + ANGLE_EPS));
            }
        }
    }

    angles.sort_by(f32::total_cmp);
    angles.dedup_by(|a, b| (*a - *b).abs() < 1.0e-5);

    let mut polygon = Vec::with_capacity(angles.len());
    for angle in angles {
        let dir = Vec2::new(angle.cos(), angle.sin());
        let mut closest_t = r;
        for wall in &active_walls {
            if let Some(t) = ray_segment_intersection(origin, dir, wall.a, wall.b)
                && t < closest_t
            {
                closest_t = t;
            }
        }
        polygon.push(origin + dir * closest_t);
    }

    polygon
}

fn normalize_angle(a: f32) -> f32 {
    let mut x = a;
    while x <= -PI {
        x += TAU;
    }
    while x > PI {
        x -= TAU;
    }
    x
}

fn ray_segment_intersection(origin: Vec2, dir: Vec2, a: Vec2, b: Vec2) -> Option<f32> {
    let seg = b - a;
    let denom = dir.x * seg.y - dir.y * seg.x;
    if denom.abs() < 1.0e-7 {
        return None;
    }
    let diff = a - origin;
    let t = (diff.x * seg.y - diff.y * seg.x) / denom;
    let u = (diff.x * dir.y - diff.y * dir.x) / denom;
    if t >= 0.0 && (-1.0e-5..=1.0 + 1.0e-5).contains(&u) {
        Some(t)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::booleans::point_in_ring;

    #[test]
    fn wall_blocks_visibility_and_open_door_reveals_it() {
        let mut wall = WallSegment::opaque(1, Vec2::new(50.0, -50.0), Vec2::new(50.0, 50.0));
        let idx_closed = WallSpatialIndex::bulk_load(vec![wall]);
        let poly_closed =
            compute_visibility_polygon(Vec2::ZERO, 200.0, SenseKind::Sight, 1, &idx_closed);
        assert!(point_in_ring(Vec2::new(25.0, 0.0), &poly_closed));
        assert!(!point_in_ring(Vec2::new(100.0, 0.0), &poly_closed));

        wall.door_state = DoorState::Open;
        let idx_open = WallSpatialIndex::bulk_load(vec![wall]);
        let poly_open =
            compute_visibility_polygon(Vec2::ZERO, 200.0, SenseKind::Sight, 1, &idx_open);
        assert!(point_in_ring(Vec2::new(100.0, 0.0), &poly_open));
    }

    #[test]
    fn level_bitmask_isolates_multi_level_walls() {
        let mut wall_upper =
            WallSegment::opaque(2, Vec2::new(40.0, -100.0), Vec2::new(40.0, 100.0));
        wall_upper.levels_mask = 0b10; // Level 1 only
        let idx = WallSpatialIndex::bulk_load(vec![wall_upper]);

        let poly_level0 =
            compute_visibility_polygon(Vec2::ZERO, 200.0, SenseKind::Sight, 0b01, &idx);
        let poly_level1 =
            compute_visibility_polygon(Vec2::ZERO, 200.0, SenseKind::Sight, 0b10, &idx);
        assert!(point_in_ring(Vec2::new(100.0, 0.0), &poly_level0));
        assert!(!point_in_ring(Vec2::new(100.0, 0.0), &poly_level1));
    }
}
