//! Low-level 2D anti-aliased tile rasterization primitives (triangles, capsules, discs,
//! closed rings, and clean-room 5×7 bitmap glyph masks).

use super::raster_scene::{TileRenderTarget, blend_over_rgba};
use glam::Vec2;

/// Rasterizes a closed polygon perimeter ring with rounded capsule strokes.
pub fn raster_closed_ring(
    tile_rgba: &mut [u8],
    target: TileRenderTarget,
    ring: &[Vec2],
    radius_px: f32,
    col: [f32; 4],
) {
    if ring.len() < 3 {
        return;
    }
    for i in 0..ring.len() {
        raster_capsule(
            tile_rgba,
            target,
            ring[i],
            ring[(i + 1) % ring.len()],
            radius_px,
            col,
        );
    }
}

/// Rasterizes a solid-color world-space triangle onto `tile_rgba`.
pub fn raster_triangle_solid(
    tile_rgba: &mut [u8],
    target: TileRenderTarget,
    tri_world: [Vec2; 3],
    col: [f32; 4],
) {
    raster_triangle_gradient(tile_rgba, target, tri_world, [col, col, col]);
}

/// Rasterizes a vertex-color interpolated world-space triangle onto `tile_rgba`.
pub fn raster_triangle_gradient(
    tile_rgba: &mut [u8],
    target: TileRenderTarget,
    tri_world: [Vec2; 3],
    cols: [[f32; 4]; 3],
) {
    let p0 = target.world_to_tile_px(tri_world[0]);
    let p1 = target.world_to_tile_px(tri_world[1]);
    let p2 = target.world_to_tile_px(tri_world[2]);
    let area = edge_fn(p0, p1, p2);
    if area.abs() < 1e-5 {
        return;
    }
    let tw = target.render_rect.2;
    let th = target.render_rect.3;
    let min_x = (p0.x.min(p1.x).min(p2.x).floor() as i32).max(0) as u32;
    let min_y = (p0.y.min(p1.y).min(p2.y).floor() as i32).max(0) as u32;
    let max_x = (p0.x.max(p1.x).max(p2.x).ceil() as i32).min(tw as i32 - 1);
    let max_y = (p0.y.max(p1.y).max(p2.y).ceil() as i32).min(th as i32 - 1);
    if max_x < min_x as i32 || max_y < min_y as i32 {
        return;
    }

    let inv_area = 1.0 / area;
    let sign = if area > 0.0 { 1.0 } else { -1.0 };

    for py in min_y..=max_y as u32 {
        for px in min_x..=max_x as u32 {
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
            let w0 = edge_fn(p1, p2, p);
            let w1 = edge_fn(p2, p0, p);
            let w2 = edge_fn(p0, p1, p);
            if w0 * sign >= -1e-4 && w1 * sign >= -1e-4 && w2 * sign >= -1e-4 {
                let b0 = (w0 * inv_area).clamp(0.0, 1.0);
                let b1 = (w1 * inv_area).clamp(0.0, 1.0);
                let b2 = (w2 * inv_area).clamp(0.0, 1.0);
                let c = [
                    cols[0][0] * b0 + cols[1][0] * b1 + cols[2][0] * b2,
                    cols[0][1] * b0 + cols[1][1] * b1 + cols[2][1] * b2,
                    cols[0][2] * b0 + cols[1][2] * b1 + cols[2][2] * b2,
                    cols[0][3] * b0 + cols[1][3] * b1 + cols[2][3] * b2,
                ];
                let idx = ((py * tw + px) as usize) * 4;
                if idx + 3 < tile_rgba.len() {
                    blend_over_rgba(&mut tile_rgba[idx..idx + 4], c);
                }
            }
        }
    }
}

/// Rasterizes an anti-aliased SDF capsule segment between `a_world` and `b_world`.
pub fn raster_capsule(
    tile_rgba: &mut [u8],
    target: TileRenderTarget,
    a_world: Vec2,
    b_world: Vec2,
    radius_px: f32,
    col: [f32; 4],
) {
    let a = target.world_to_tile_px(a_world);
    let b = target.world_to_tile_px(b_world);
    let pad = radius_px + 1.0;
    let tw = target.render_rect.2;
    let th = target.render_rect.3;
    let min_x = ((a.x.min(b.x) - pad).floor() as i32).max(0) as u32;
    let min_y = ((a.y.min(b.y) - pad).floor() as i32).max(0) as u32;
    let max_x = ((a.x.max(b.x) + pad).ceil() as i32).min(tw as i32 - 1);
    let max_y = ((a.y.max(b.y) + pad).ceil() as i32).min(th as i32 - 1);
    if max_x < min_x as i32 || max_y < min_y as i32 {
        return;
    }

    let ab = b - a;
    let ab_len2 = ab.length_squared();
    for py in min_y..=max_y as u32 {
        for px in min_x..=max_x as u32 {
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
            let t = if ab_len2 > 1e-6 {
                ((p - a).dot(ab) / ab_len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dist = (p - (a + ab * t)).length();
            let cov = (radius_px + 0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.001 {
                let idx = ((py * tw + px) as usize) * 4;
                if idx + 3 < tile_rgba.len() {
                    blend_over_rgba(
                        &mut tile_rgba[idx..idx + 4],
                        [col[0], col[1], col[2], col[3] * cov],
                    );
                }
            }
        }
    }
}

/// Rasterizes a filled anti-aliased disc centered at `center_world`.
pub fn raster_disc(
    tile_rgba: &mut [u8],
    target: TileRenderTarget,
    center_world: Vec2,
    radius_px: f32,
    col: [f32; 4],
) {
    raster_capsule(
        tile_rgba,
        target,
        center_world,
        center_world,
        radius_px,
        col,
    );
}

#[inline]
fn edge_fn(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)
}

/// Minimal clean-room 5×7 uppercase bitmap font for export-safe label rendering.
#[must_use]
pub fn glyph_bitmap_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0'..='9' => digit_bitmap_5x7(ch),
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        _ => [0x00, 0x04, 0x0A, 0x0E, 0x0A, 0x04, 0x00],
    }
}

fn digit_bitmap_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        _ => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
    }
}
