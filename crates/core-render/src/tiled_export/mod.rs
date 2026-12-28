//! Streaming, export-safe gigapixel tiled map renderer (`4K`/`8K`/`16K+` PNG/WebP,
//! Multiplane separate layer PNGs, and 16-bit Heightmaps).
//!
//! Enforces strict memory bounds (`< 512 MB` peak RAM for 16K PNG/Multiplane/Heightmap)
//! by rendering bounded `2048×2048` tiles with halo padding one tile-row band at a time
//! directly into a streaming PNG encoder, and structurally excludes editor-only overlays
//! and [`core_schema::TraceImageDoc`].

pub mod encode;
pub mod heightmap;
#[cfg(not(target_arch = "wasm32"))]
mod native_io;
pub mod raster_details;
pub mod raster_primitives;
pub mod raster_scene;
pub mod raster_vectors;
pub mod renderer;
pub mod tile_composite;
pub mod types;

pub use encode::{DEFAULT_WEBP_MAX_RAM_BYTES, WEBP_MAX_DIMENSION};
pub use raster_scene::{SoftwareSurfaceBackend, SurfaceTileBackend, TileRenderTarget};
pub use renderer::TiledExportRenderer;
pub use types::{
    ExportError, ExportFormat, ExportProgress, ExportTile, MultiplaneLayerOutput, ResolutionPreset,
    TiledExportConfig, plan_tiled_export,
};
