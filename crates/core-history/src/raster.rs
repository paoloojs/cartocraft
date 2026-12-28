//! LZ4-compressed `256×256` tile dirty-rect undo/redo history for large raster layers
//! (landmass masks, terrain splat maps, brush layers).

use lz4_flex::block::{compress_prepend_size, decompress_size_prepended};
use std::collections::VecDeque;
use thiserror::Error;

/// Standard square raster tile dimension (`256×256` RGBA8 = `256 KiB` uncompressed).
pub const TILE_SIZE: u32 = 256;

/// Discrete tile grid coordinate `(tx, ty)` inside a raster layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileCoord {
    /// Horizontal tile index.
    pub tx: u32,
    /// Vertical tile index.
    pub ty: u32,
}

/// Errors encountered during raster delta decompression.
#[derive(Debug, Error)]
pub enum RasterHistoryError {
    /// LZ4 decompression failed.
    #[error("failed to decompress raster tile delta: {0}")]
    Decompress(String),
}

/// Decompressed `(TileCoord, rgba_bytes)` patches returned by `undo` / `redo`.
pub type RestoredTiles = Vec<(TileCoord, Vec<u8>)>;

/// A compressed before/after patch for a single `256×256` tile.
#[derive(Debug, Clone)]
pub struct TilePatch {
    /// Tile coordinates.
    pub coord: TileCoord,
    /// LZ4-compressed RGBA8 bytes prior to the stroke.
    before_lz4: Vec<u8>,
    /// LZ4-compressed RGBA8 bytes after the stroke.
    after_lz4: Vec<u8>,
}

/// A single undoable raster stroke affecting one or more tiles.
#[derive(Debug, Clone)]
pub struct RasterDelta {
    /// Human-readable operation label.
    pub label: String,
    /// Affected tile patches.
    patches: Vec<TilePatch>,
}

impl RasterDelta {
    /// Returns the total compressed memory footprint of this delta in bytes.
    #[must_use]
    pub fn compressed_bytes(&self) -> usize {
        self.patches
            .iter()
            .map(|p| p.before_lz4.len() + p.after_lz4.len())
            .sum()
    }
}

/// Bounded-memory undo/redo stack for raster strokes storing only LZ4-compressed dirty tiles.
#[derive(Debug, Clone)]
pub struct DirtyRectHistory {
    undo_stack: VecDeque<RasterDelta>,
    redo_stack: Vec<RasterDelta>,
    max_bytes: usize,
    used_bytes: usize,
}

impl DirtyRectHistory {
    /// Creates a new raster history stack capped at `max_bytes` of compressed delta storage.
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            max_bytes: max_bytes.max(1024 * 1024),
            used_bytes: 0,
        }
    }

    /// Records a new raster stroke from raw `(coord, before_rgba, after_rgba)` tile pairs.
    pub fn push_stroke(&mut self, label: impl Into<String>, tiles: &[(TileCoord, &[u8], &[u8])]) {
        let patches: Vec<TilePatch> = tiles
            .iter()
            .filter(|(_, before, after)| before != after)
            .map(|(coord, before, after)| TilePatch {
                coord: *coord,
                before_lz4: compress_prepend_size(before),
                after_lz4: compress_prepend_size(after),
            })
            .collect();

        if patches.is_empty() {
            return;
        }

        let delta = RasterDelta {
            label: label.into(),
            patches,
        };
        let bytes = delta.compressed_bytes();
        self.redo_stack.clear();
        self.undo_stack.push_back(delta);
        self.used_bytes += bytes;

        while self.used_bytes > self.max_bytes && self.undo_stack.len() > 1 {
            if let Some(evicted) = self.undo_stack.pop_front() {
                self.used_bytes = self.used_bytes.saturating_sub(evicted.compressed_bytes());
            }
        }
    }

    /// Pops the latest stroke for undo and returns decompressed `(coord, before_rgba)` tiles.
    ///
    /// # Errors
    /// Returns [`RasterHistoryError::Decompress`] if a tile payload is corrupted.
    pub fn undo(&mut self) -> Result<Option<RestoredTiles>, RasterHistoryError> {
        let Some(delta) = self.undo_stack.pop_back() else {
            return Ok(None);
        };
        self.used_bytes = self.used_bytes.saturating_sub(delta.compressed_bytes());
        let mut restored = Vec::with_capacity(delta.patches.len());
        for p in &delta.patches {
            let bytes = decompress_size_prepended(&p.before_lz4)
                .map_err(|e| RasterHistoryError::Decompress(e.to_string()))?;
            restored.push((p.coord, bytes));
        }
        self.redo_stack.push(delta);
        Ok(Some(restored))
    }

    /// Re-applies the latest undone stroke and returns decompressed `(coord, after_rgba)` tiles.
    ///
    /// # Errors
    /// Returns [`RasterHistoryError::Decompress`] if a tile payload is corrupted.
    pub fn redo(&mut self) -> Result<Option<RestoredTiles>, RasterHistoryError> {
        let Some(delta) = self.redo_stack.pop() else {
            return Ok(None);
        };
        let mut restored = Vec::with_capacity(delta.patches.len());
        for p in &delta.patches {
            let bytes = decompress_size_prepended(&p.after_lz4)
                .map_err(|e| RasterHistoryError::Decompress(e.to_string()))?;
            restored.push((p.coord, bytes));
        }
        self.used_bytes += delta.compressed_bytes();
        self.undo_stack.push_back(delta);
        Ok(Some(restored))
    }

    /// Returns total compressed bytes currently held in the undo stack.
    #[must_use]
    pub const fn compressed_bytes(&self) -> usize {
        self.used_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_rect_round_trip_compresses_and_restores() {
        let mut hist = DirtyRectHistory::new(4 * 1024 * 1024);
        let tile_len = (TILE_SIZE * TILE_SIZE * 4) as usize;
        let before = vec![0u8; tile_len];
        let mut after = before.clone();
        after[0..1024].fill(255);

        let coord = TileCoord { tx: 2, ty: 3 };
        hist.push_stroke("paint_land", &[(coord, &before, &after)]);
        // 512 KiB of raw tiles compresses to just a few KiB with LZ4
        assert!(hist.compressed_bytes() < 8192);

        let undone = hist.undo().expect("ok").expect("some");
        assert_eq!(undone[0].0, coord);
        assert_eq!(undone[0].1, before);

        let redone = hist.redo().expect("ok").expect("some");
        assert_eq!(redone[0].0, coord);
        assert_eq!(redone[0].1, after);
    }
}
