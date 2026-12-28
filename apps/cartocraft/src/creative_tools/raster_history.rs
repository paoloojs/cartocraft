//! LZ4-backed undo/redo history wrapper for `TerrainBrush`, `WaterBrush`, and `CaveBrush` strokes.

use core_history::{DirtyRectHistory, TileCoord};
use core_schema::{CaveSurfaceDoc, TerrainSplatMap, WaterSurfaceDoc};

/// LZ4-backed undo/redo history wrapper for `TerrainBrush`, `WaterBrush`, and `CaveBrush` strokes.
#[derive(Debug)]
pub struct RasterSurfaceHistory {
    /// Tile coord `tx = 0`: Terrain A, `tx = 1`: Terrain B, `tx = 2`: Water field, `tx = 3`: Cave field.
    history: DirtyRectHistory,
}

impl Default for RasterSurfaceHistory {
    fn default() -> Self {
        Self {
            history: DirtyRectHistory::new(32 * 1024 * 1024),
        }
    }
}

impl RasterSurfaceHistory {
    /// Records an undoable terrain splat stroke.
    pub fn push_terrain(&mut self, before_a: &[u8], before_b: &[u8], splat: &TerrainSplatMap) {
        self.history.push_stroke(
            "terrain_brush",
            &[
                (TileCoord { tx: 0, ty: 0 }, before_a, &splat.weights_a),
                (TileCoord { tx: 1, ty: 0 }, before_b, &splat.weights_b),
            ],
        );
    }

    /// Records an undoable water scalar field stroke.
    pub fn push_water(&mut self, before_r8: &[u8], water: &WaterSurfaceDoc) {
        let after = water.field.to_r8_bytes();
        self.history.push_stroke(
            "water_brush",
            &[(TileCoord { tx: 2, ty: 0 }, before_r8, &after)],
        );
    }

    /// Records an undoable cave scalar field stroke.
    pub fn push_cave(&mut self, before_r8: &[u8], cave: &CaveSurfaceDoc) {
        let after = cave.field.to_r8_bytes();
        self.history.push_stroke(
            "cave_brush",
            &[(TileCoord { tx: 3, ty: 0 }, before_r8, &after)],
        );
    }

    /// Undoes the latest raster brush stroke onto the active scene surfaces.
    pub fn undo(
        &mut self,
        terrain: Option<&mut TerrainSplatMap>,
        water: Option<&mut WaterSurfaceDoc>,
        cave: Option<&mut CaveSurfaceDoc>,
    ) -> bool {
        let Ok(Some(tiles)) = self.history.undo() else {
            return false;
        };
        apply_restored_tiles(tiles, terrain, water, cave);
        true
    }

    /// Redoes the latest undone raster brush stroke.
    pub fn redo(
        &mut self,
        terrain: Option<&mut TerrainSplatMap>,
        water: Option<&mut WaterSurfaceDoc>,
        cave: Option<&mut CaveSurfaceDoc>,
    ) -> bool {
        let Ok(Some(tiles)) = self.history.redo() else {
            return false;
        };
        apply_restored_tiles(tiles, terrain, water, cave);
        true
    }

    /// Returns total compressed bytes currently held in raster undo storage.
    #[must_use]
    pub const fn compressed_bytes(&self) -> usize {
        self.history.compressed_bytes()
    }
}

fn apply_restored_tiles(
    tiles: Vec<(TileCoord, Vec<u8>)>,
    mut terrain: Option<&mut TerrainSplatMap>,
    mut water: Option<&mut WaterSurfaceDoc>,
    mut cave: Option<&mut CaveSurfaceDoc>,
) {
    for (coord, bytes) in tiles {
        match coord.tx {
            0 => {
                if let Some(t) = terrain.as_deref_mut()
                    && bytes.len() == t.weights_a.len()
                {
                    t.weights_a = bytes;
                    t.revision = t.revision.saturating_add(1);
                }
            }
            1 => {
                if let Some(t) = terrain.as_deref_mut()
                    && bytes.len() == t.weights_b.len()
                {
                    t.weights_b = bytes;
                    t.revision = t.revision.saturating_add(1);
                }
            }
            2 => {
                if let Some(w) = water.as_deref_mut()
                    && bytes.len() == w.field.values.len()
                {
                    for (dst, &b) in w.field.values.iter_mut().zip(bytes.iter()) {
                        *dst = f32::from(b) / 255.0;
                    }
                    w.revision = w.revision.saturating_add(1);
                }
            }
            3 => {
                if let Some(c) = cave.as_deref_mut()
                    && bytes.len() == c.field.values.len()
                {
                    for (dst, &b) in c.field.values.iter_mut().zip(bytes.iter()) {
                        *dst = f32::from(b) / 255.0;
                    }
                    c.revision = c.revision.saturating_add(1);
                }
            }
            _ => {}
        }
    }
}
