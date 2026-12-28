#![forbid(unsafe_code)]
//! Deterministic 2D math primitives, fixed-point integer coordinates, and
//! multi-geometry tabletop grid calculations shared across native and WASM builds.

pub mod aabb;
pub mod fixed;
pub mod grid;

pub use aabb::Aabb2;
pub use fixed::{FixedCoord, FixedPoint2, SUBPIXEL_SCALE};
pub use grid::{CellCoord, DistanceMetric, GridKind, GridSpec};
