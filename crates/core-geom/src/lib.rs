#![forbid(unsafe_code)]
//! Deterministic 2D computational geometry for CartoCraft:
//! - Exact fixed-point polygon boolean operations (`booleans`)
//! - Spatial R-Tree wall indexing and angular Line-of-Sight sweep (`visibility`)
//! - Exact linear-time 2D Euclidean Distance Transform / SDF & Marching Squares (`sdf`)
//! - Chordal Catmull-Rom, Chaikin subdivision, and stroke ribbon tessellation (`splines`)

pub mod booleans;
pub mod sdf;
pub mod splines;
pub mod visibility;

pub use booleans::{BooleanOp, Polygon2D, point_in_ring, ring_signed_area};
pub use sdf::{DistanceField, marching_squares_segments};
pub use splines::{chaikin_smooth, chordal_catmull_rom, tessellate_polyline_ribbon};
pub use visibility::{
    DoorState, SenseBlock, SenseKind, WallDirection, WallSegment, WallSpatialIndex,
    compute_visibility_polygon,
};
