//! Fixed-point integer coordinates for exact 2D boolean geometry.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Sub-pixel quantization factor (`1024` units per world pixel).
///
/// Using `i64` with a scale of `1024` gives sub-millipixel precision while
/// covering coordinates well beyond `±1e15` without overflow.
pub const SUBPIXEL_SCALE: f64 = 1024.0;

/// Single fixed-point integer coordinate in sub-pixel units.
pub type FixedCoord = i64;

/// Exact 2D integer point used by deterministic polygon boolean kernels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct FixedPoint2 {
    /// Quantized X coordinate (`world_x * SUBPIXEL_SCALE`).
    pub x: FixedCoord,
    /// Quantized Y coordinate (`world_y * SUBPIXEL_SCALE`).
    pub y: FixedCoord,
}

impl FixedPoint2 {
    /// Creates a fixed-point coordinate directly from integer sub-pixel units.
    #[must_use]
    pub const fn new(x: FixedCoord, y: FixedCoord) -> Self {
        Self { x, y }
    }

    /// Quantizes a world-space `Vec2` into exact fixed-point integer units.
    #[must_use]
    pub fn from_vec2(v: Vec2) -> Self {
        Self {
            x: (f64::from(v.x) * SUBPIXEL_SCALE).round() as FixedCoord,
            y: (f64::from(v.y) * SUBPIXEL_SCALE).round() as FixedCoord,
        }
    }

    /// Converts back to a world-space `Vec2`.
    #[must_use]
    pub fn to_vec2(self) -> Vec2 {
        Vec2::new(
            (self.x as f64 / SUBPIXEL_SCALE) as f32,
            (self.y as f64 / SUBPIXEL_SCALE) as f32,
        )
    }
}
