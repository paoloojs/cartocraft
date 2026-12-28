//! 8-slot height-modulated terrain splatting, biome presets, Marching Squares cave/water
//! surfaces, and non-exportable `TraceImage` blueprint reference configuration.

mod biomes;
mod splat;
mod surfaces;
#[cfg(test)]
mod tests;

pub use biomes::{BiomePreset, TerrainSlot};
pub use splat::TerrainSplatMap;
pub use surfaces::{CaveSurfaceDoc, TraceImageDoc, WaterSurfaceDoc};

/// Number of simultaneous terrain splat slots (`2 × RGBA8` weight textures for WebGL2 parity).
pub const TERRAIN_SLOT_COUNT: usize = 8;

pub(super) const fn default_revision() -> u64 {
    1
}
