//! Gigapixel-capable tiled export planner with halo padding to eliminate blur/glow seams
//! and avoid single-texture GPU memory limits (such as 16,384 px WebP/VRAM caps).

/// A single output tile slice with padded GPU render bounds and exact crop offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportTile {
    /// Column index in the output tile grid.
    pub col: u32,
    /// Row index in the output tile grid.
    pub row: u32,
    /// Destination rectangle `(x, y, width, height)` in the final exported image.
    pub dst_rect: (u32, u32, u32, u32),
    /// Padded world-space render rectangle `(x, y, width, height)` including effect halo.
    pub render_rect: (i32, i32, u32, u32),
    /// Crop offset `(dx, dy)` inside the rendered tile buffer corresponding to `dst_rect`.
    pub crop_offset: (u32, u32),
}

/// Partitions an arbitrary `(total_width, total_height)` export (including 16K+ / gigapixel maps)
/// into bounded GPU tiles of at most `tile_size × tile_size` pixels plus `halo_px` border padding.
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

            let rx = x0 as i32 - halo_px as i32;
            let ry = y0 as i32 - halo_px as i32;
            let rw = w + halo_px * 2;
            let rh = h + halo_px * 2;

            tiles.push(ExportTile {
                col,
                row,
                dst_rect: (x0, y0, w, h),
                render_rect: (rx, ry, rw, rh),
                crop_offset: (halo_px, halo_px),
            });
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
