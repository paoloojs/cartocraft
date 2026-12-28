//! Sprint 2A.3 Creative Battlemap Tools:
//! - `ObjectTool` (stamp placement with 3-channel RGB custom tinting)
//! - `ScatterTool` (Bridson Poisson-disc area/density scatter placement)
//! - `PathTool` (Chaikin corner-cutting + polar ribbon stroking)
//! - `TerrainBrush` (8-slot height-modulated splatting + biomes + LZ4 raster undo)
//! - `CaveBrush` & `WaterBrush` (Marching Squares contours + auto cave LoS walls + raster undo)
//! - `TextTool` (curved baseline typography + MSDF shader pipeline)
//! - `TraceImage` (non-exportable blueprint reference overlay)

mod brushes;
mod path;
mod raster_history;
mod stamps;
#[cfg(test)]
mod tests;
mod text;

pub use brushes::{
    CaveBrushConfig, TerrainBrushConfig, WaterBrushConfig, sync_cave_marching_squares_walls,
    synthesize_demo_blueprint_rgba,
};
pub use path::{PathToolConfig, place_path_atomic};
pub use raster_history::RasterSurfaceHistory;
pub use stamps::{ObjectToolConfig, ScatterToolConfig, place_stamp_atomic, scatter_stamps_atomic};
pub use text::{TextToolConfig, place_label_atomic};
