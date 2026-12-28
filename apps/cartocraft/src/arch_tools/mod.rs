//! Architectural Battlemap Tools (Sprint 2A.2):
//! - `FloorShapeTool`: exact integer boolean union/subtract with automatic perimeter walls
//! - `WallTool`: endpoint/grid snapping, collinear auto-merge, and crossing/click segment split
//! - `PortalTool`: angular wall snapping with automatic wall carving + freestanding placement
//! - `RoofTool`: Gable, Hip, and Dormer roofs with live directional sunlight shading
//!
//! Every operation mutates the scene strictly inside a single atomic `MvccArena::transaction`.

mod floor;
mod portal;
mod roof;
#[cfg(test)]
mod tests;
mod wall;

pub use floor::{
    FloorBoolMode, FloorShapeKind, FloorToolConfig, apply_floor_boolean_op, make_floor_circle,
    make_floor_rect,
};
pub use portal::{PortalPreview, PortalToolConfig, compute_portal_preview, place_portal_atomic};
pub use roof::{RoofToolConfig, build_roof_entity, place_roof_atomic};
pub use wall::{
    WallToolConfig, WallToolMode, insert_wall_with_topology, snap_wall_point, split_wall_at_point,
};
