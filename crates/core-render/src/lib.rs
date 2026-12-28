#![forbid(unsafe_code)]
//! Platform-agnostic 2D/2.5D rendering math, orthographic camera, visibility/light
//! frame evaluator, GPU uniform payloads, WGSL shader sources, and gigapixel tiled-export planner.

pub mod camera;
pub mod gpu_uniforms;
pub mod scene_eval;
pub mod tiled_export;

pub use camera::Camera2D;
pub use gpu_uniforms::{TerrainSplatUniform, WaterAnimatedUniform};
pub use scene_eval::{
    EvaluatedLight, EvaluatedRoofItem, EvaluatedScene, EvaluatedVision, GhostLevelOverlay,
    RenderVertex2D, evaluate_ghost_level, evaluate_scene, evaluate_scene_filtered,
    shade_roof_color,
};
pub use tiled_export::{
    DEFAULT_WEBP_MAX_RAM_BYTES, ExportError, ExportFormat, ExportProgress, ExportTile,
    MultiplaneLayerOutput, ResolutionPreset, SoftwareSurfaceBackend, SurfaceTileBackend,
    TileRenderTarget, TiledExportConfig, TiledExportRenderer, WEBP_MAX_DIMENSION,
    plan_tiled_export,
};

/// Embedded WGSL source for flat 2D geometry rendering (WebGPU + WebGL2 compatible).
pub const FLAT_COLOR_2D_WGSL: &str = include_str!("../../../shaders/flat_color_2d.wgsl");

/// Embedded WGSL source for radial 2D illumination falloff.
pub const DEFERRED_LIGHT_2D_WGSL: &str = include_str!("../../../shaders/deferred_light_2d.wgsl");

/// Embedded WGSL source for O(1) SDF coastline & ripple rendering.
pub const COASTLINE_SDF_WGSL: &str = include_str!("../../../shaders/coastline_sdf.wgsl");

/// Embedded WGSL source for 8-slot height-modulated terrain splatting (WebGPU + WebGL2 compatible).
pub const TERRAIN_SPLAT_2D_WGSL: &str = include_str!("../../../shaders/terrain_splat_2d.wgsl");

/// Embedded WGSL source for animated UV water & shoreline foam rendering (WebGPU + WebGL2 compatible).
pub const WATER_ANIMATED_2D_WGSL: &str = include_str!("../../../shaders/water_animated_2d.wgsl");

/// Embedded WGSL source for crisp multi-channel SDF (`MSDF`) typography.
pub const MSDF_TEXT_2D_WGSL: &str = include_str!("../../../shaders/msdf_text_2d.wgsl");
