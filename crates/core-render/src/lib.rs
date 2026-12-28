#![forbid(unsafe_code)]
//! Platform-agnostic 2D/2.5D rendering math, orthographic camera, visibility/light
//! frame evaluator, WGSL shader sources, and gigapixel tiled-export planner.

pub mod camera;
pub mod scene_eval;
pub mod tiled_export;

pub use camera::Camera2D;
pub use scene_eval::{
    EvaluatedLight, EvaluatedRoofItem, EvaluatedScene, EvaluatedVision, GhostLevelOverlay,
    RenderVertex2D, evaluate_ghost_level, evaluate_scene, evaluate_scene_filtered,
    shade_roof_color,
};
pub use tiled_export::{ExportTile, plan_tiled_export};

/// Embedded WGSL source for flat 2D geometry rendering (WebGPU + WebGL2 compatible).
pub const FLAT_COLOR_2D_WGSL: &str = include_str!("../../../shaders/flat_color_2d.wgsl");

/// Embedded WGSL source for radial 2D illumination falloff.
pub const DEFERRED_LIGHT_2D_WGSL: &str = include_str!("../../../shaders/deferred_light_2d.wgsl");

/// Embedded WGSL source for O(1) SDF coastline & ripple rendering.
pub const COASTLINE_SDF_WGSL: &str = include_str!("../../../shaders/coastline_sdf.wgsl");
