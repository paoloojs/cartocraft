//! Public configuration, tile planner, progress, output, and error types for tiled exports.

use super::encode::DEFAULT_WEBP_MAX_RAM_BYTES;
use core_schema::{LayerId, LevelId, SceneDocument};
use thiserror::Error;

/// A single output tile slice with padded GPU/CPU render bounds and exact crop offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportTile {
    /// Column index in the output tile grid.
    pub col: u32,
    /// Row index in the output tile grid.
    pub row: u32,
    /// Destination rectangle `(x, y, width, height)` in the final exported image.
    pub dst_rect: (u32, u32, u32, u32),
    /// Padded output-space render rectangle `(x, y, width, height)` including effect halo.
    pub render_rect: (i32, i32, u32, u32),
    /// Crop offset `(dx, dy)` inside the rendered tile buffer corresponding to `dst_rect`.
    pub crop_offset: (u32, u32),
}

/// Output format supported by [`super::TiledExportRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Streaming 8-bit RGBA PNG (supports 16K+ within `< 512 MB` peak RAM).
    Png,
    /// Lossless 8-bit RGBA WebP (guarded by WebP max dimension & RAM budget).
    Webp,
    /// One transparent RGBA8 PNG per visible layer (hidden layers skipped).
    MultiplanePng,
    /// Streaming 16-bit grayscale (`L16`) PNG heightmap.
    Heightmap16Png,
}

/// Target output resolution preset preserving scene aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResolutionPreset {
    /// Exact `scene.dimensions`.
    Native,
    /// Scale longest side to `4096` px.
    Preset4K,
    /// Scale longest side to `8192` px.
    Preset8K,
    /// Scale longest side to `16384` px.
    Preset16K,
    /// Scale scene so one grid cell equals `px_per_grid` output pixels.
    CustomPxPerGrid(f32),
    /// Explicit `(width, height)` output dimensions in pixels.
    CustomDimensions(u32, u32),
}

impl ResolutionPreset {
    /// Resolves final `(width, height)` output dimensions in pixels for a scene.
    #[must_use]
    pub fn resolve_dimensions(self, scene_dims: (u32, u32), cell_size: f32) -> (u32, u32) {
        let sw = scene_dims.0.max(1);
        let sh = scene_dims.1.max(1);
        match self {
            Self::Native => (sw, sh),
            Self::Preset4K => scale_max_side(sw, sh, 4_096),
            Self::Preset8K => scale_max_side(sw, sh, 8_192),
            Self::Preset16K => scale_max_side(sw, sh, 16_384),
            Self::CustomPxPerGrid(ppg) => {
                let ratio = ppg.clamp(8.0, 2048.0) / cell_size.max(1.0);
                (
                    ((sw as f32 * ratio).round() as u32).max(16),
                    ((sh as f32 * ratio).round() as u32).max(16),
                )
            }
            Self::CustomDimensions(w, h) => (w.max(16), h.max(16)),
        }
    }
}

/// Configuration for a streaming [`super::TiledExportRenderer`] job.
#[derive(Debug, Clone)]
pub struct TiledExportConfig {
    /// Vertical level to export.
    pub level: LevelId,
    /// Desired output format.
    pub format: ExportFormat,
    /// Output resolution preset.
    pub resolution: ResolutionPreset,
    /// Maximum inner tile dimension in pixels (clamped `>= 256`, default `2048`).
    pub tile_size: u32,
    /// Border halo padding in pixels around each tile (default `64`).
    pub halo_px: u32,
    /// Whether to include visible `Grid` layers in composite output.
    pub include_grid: bool,
    /// Whether to bake dynamic point lighting into composite output.
    pub include_lighting: bool,
    /// Whether to render VTT tokens onto the exported image (default `false`).
    pub include_tokens: bool,
    /// Deterministic animation timestamp for water caustics/foam (seconds).
    pub water_time_sec: f32,
    /// Maximum RGBA8 assembly RAM allowed for WebP exports.
    pub webp_max_ram_bytes: usize,
}

impl Default for TiledExportConfig {
    fn default() -> Self {
        Self {
            level: LevelId(0),
            format: ExportFormat::Png,
            resolution: ResolutionPreset::Native,
            tile_size: 2048,
            halo_px: 64,
            include_grid: true,
            include_lighting: true,
            include_tokens: false,
            water_time_sec: 0.0,
            webp_max_ram_bytes: DEFAULT_WEBP_MAX_RAM_BYTES,
        }
    }
}

impl TiledExportConfig {
    /// Computes resolved `(width, height)` output dimensions for `scene`.
    #[must_use]
    pub fn output_dimensions(&self, scene: &SceneDocument) -> (u32, u32) {
        self.resolution
            .resolve_dimensions(scene.dimensions, scene.grid.safe_cell_size())
    }

    /// Estimates peak streaming working-set RAM (tile buffer + single tile-row strip) in bytes.
    #[must_use]
    pub fn estimated_peak_ram_bytes(&self, scene: &SceneDocument) -> usize {
        let (w, h) = self.output_dimensions(scene);
        let step = self.tile_size.max(256);
        let padded = (step as usize).saturating_add(self.halo_px as usize * 2);
        let bpp = match self.format {
            ExportFormat::Heightmap16Png => 2usize,
            ExportFormat::Png | ExportFormat::Webp | ExportFormat::MultiplanePng => 4usize,
        };
        let tile_bytes = padded.saturating_mul(padded).saturating_mul(bpp);
        let strip_h = (step as usize).min(h as usize);
        let strip_bytes = (w as usize).saturating_mul(strip_h).saturating_mul(bpp);
        match self.format {
            ExportFormat::Webp => {
                tile_bytes.saturating_add((w as usize).saturating_mul(h as usize).saturating_mul(4))
            }
            _ => tile_bytes.saturating_add(strip_bytes),
        }
    }
}

/// Live progress snapshot emitted after each tile finishes.
#[derive(Debug, Clone)]
pub struct ExportProgress {
    /// Number of tiles completed so far.
    pub completed_tiles: usize,
    /// Total tiles scheduled across the export job.
    pub total_tiles: usize,
    /// Human-readable current stage (e.g., `"Composite"` or layer name).
    pub stage: String,
}

/// Single rendered transparent PNG produced by Multiplane export.
#[derive(Debug, Clone)]
pub struct MultiplaneLayerOutput {
    /// Source layer identifier.
    pub layer_id: LayerId,
    /// Human-readable layer name.
    pub layer_name: String,
    /// Filesystem-safe stem such as `01_Terrain_and_Floors`.
    pub file_stem: String,
    /// Encoded transparent RGBA8 PNG bytes.
    pub png_bytes: Vec<u8>,
}

/// Structured error type returned by [`super::TiledExportRenderer`].
#[derive(Debug, Error)]
pub enum ExportError {
    /// Output width or height evaluated to zero.
    #[error("export dimensions must be non-zero")]
    InvalidDimensions,
    /// WebP target exceeded WebP's 16,383 px cap or peak RAM budget.
    #[error(
        "WebP export ({width}x{height}, ~{} MB) exceeds limit ({} MB / 16383px); use streaming PNG for 16K+",
        estimated_bytes / (1024 * 1024),
        max_bytes / (1024 * 1024)
    )]
    WebpLimitExceeded {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Estimated RGBA buffer bytes.
        estimated_bytes: usize,
        /// Configured RAM limit in bytes.
        max_bytes: usize,
    },
    /// PNG encoding failure.
    #[error("PNG encoding failed: {0}")]
    PngEncode(String),
    /// WebP encoding failure.
    #[error("WebP encoding failed: {0}")]
    WebpEncode(String),
    /// Filesystem or stream I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Partitions an arbitrary `(total_width, total_height)` export (including 16K+ / gigapixel maps)
/// into bounded GPU/CPU tiles of at most `tile_size × tile_size` pixels plus `halo_px` border padding.
#[must_use]
pub fn plan_tiled_export(
    total_width: u32,
    total_height: u32,
    tile_size: u32,
    halo_px: u32,
) -> Vec<ExportTile> {
    if total_width == 0 || total_height == 0 {
        return Vec::new();
    }
    let step = tile_size.max(256);
    let cols = total_width.div_ceil(step);
    let rows = total_height.div_ceil(step);
    let mut tiles = Vec::with_capacity((cols * rows) as usize);

    for row in 0..rows {
        let y0 = row * step;
        let h = step.min(total_height - y0);
        for col in 0..cols {
            let x0 = col * step;
            let w = step.min(total_width - x0);
            tiles.push(ExportTile {
                col,
                row,
                dst_rect: (x0, y0, w, h),
                render_rect: (
                    x0 as i32 - halo_px as i32,
                    y0 as i32 - halo_px as i32,
                    w + halo_px * 2,
                    h + halo_px * 2,
                ),
                crop_offset: (halo_px, halo_px),
            });
        }
    }
    tiles
}

fn scale_max_side(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    if w >= h {
        let out_h = ((u64::from(h) * u64::from(max_side)) / u64::from(w.max(1))) as u32;
        (max_side, out_h.max(16))
    } else {
        let out_w = ((u64::from(w) * u64::from(max_side)) / u64::from(h.max(1))) as u32;
        (out_w.max(16), max_side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_schema::SceneId;

    #[test]
    fn tiled_export_covers_16k_image_exactly_without_gaps_or_overlaps() {
        let tiles = plan_tiled_export(16_384, 10_000, 2048, 64);
        assert_eq!(tiles.len(), 8 * 5);
        let covered_pixels: u64 = tiles
            .iter()
            .map(|t| u64::from(t.dst_rect.2) * u64::from(t.dst_rect.3))
            .sum();
        assert_eq!(covered_pixels, 16_384u64 * 10_000u64);
        assert_eq!(tiles[0].render_rect, (-64, -64, 2176, 2176));
        assert_eq!(tiles[0].crop_offset, (64, 64));
    }

    #[test]
    fn streaming_16k_peak_ram_estimate_stays_under_512_mb() {
        let scene = SceneDocument::new_tactical(SceneId(1), "MegaMap", 2048, 2048);
        let cfg = TiledExportConfig {
            format: ExportFormat::Png,
            resolution: ResolutionPreset::Preset16K,
            tile_size: 2048,
            halo_px: 64,
            ..TiledExportConfig::default()
        };
        let peak = cfg.estimated_peak_ram_bytes(&scene);
        assert!(peak < 512 * 1024 * 1024, "peak {peak} must be < 512 MiB");
    }
}
