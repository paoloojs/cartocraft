#![forbid(unsafe_code)]
//! Deterministic 2D computational geometry for CartoCraft:
//! - Exact fixed-point polygon boolean operations (`booleans`)
//! - Concave & hole-aware polygon triangulation (`triangulate`)
//! - Architectural segment snapping, splitting, and collinear merging (`segments`)
//! - Parametric gable/hip/dormer roof geometry & directional sunlight (`roof`)
//! - Spatial R-Tree wall indexing and angular Line-of-Sight sweep (`visibility`)
//! - Exact linear-time 2D Euclidean Distance Transform / SDF & Marching Squares (`sdf`)
//! - Chordal Catmull-Rom, Chaikin subdivision, and stroke ribbon tessellation (`splines`)

pub mod booleans;
pub mod roof;
pub mod sdf;
pub mod segments;
pub mod splines;
pub mod triangulate;
pub mod visibility;

pub use booleans::{BooleanOp, Polygon2D, point_in_ring, ring_signed_area};
pub use roof::{EvaluatedRoof, RoofFacet, RoofParams, RoofStyle, evaluate_roof, sun_direction_3d};
pub use sdf::{DistanceField, marching_squares_segments};
pub use segments::{
    PortalSnapResult, SegmentIntersection, SegmentProjection, merge_collinear_segment_list,
    polygon_perimeter_edges, project_point_on_segment, segment_covered_by_existing,
    segment_intersection, snap_portal_to_walls, snap_to_grid_point, split_segment_at_params,
    try_merge_collinear_segments,
};
pub use splines::{chaikin_smooth, chordal_catmull_rom, tessellate_polyline_ribbon};
pub use triangulate::triangulate_polygon;
pub use visibility::{
    DoorState, SenseBlock, SenseKind, WallDirection, WallSegment, WallSpatialIndex,
    compute_visibility_polygon,
};
