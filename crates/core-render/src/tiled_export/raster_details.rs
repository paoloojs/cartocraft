//! Deterministic world-space stamp, grid, label, and optional token rasterization.

use super::raster_primitives::{glyph_bitmap_5x7, raster_capsule, raster_disc};
use super::raster_scene::{TileRenderTarget, blend_over_rgba, sample_rgba_bilinear};
use crate::scene_eval::EvaluatedVision;
use core_assets::DecodedImage;
use core_geom::curved_text_glyph_transforms;
use core_schema::{AssetId, ColorRgba, LabelEntity, SceneDocument, StampEntity};
use glam::Vec2;
use std::collections::HashMap;

/// Renders a rotated, scaled, custom-tinted stamp sprite into `tile_rgba`.
pub fn render_stamp_tile(
    stamp: &StampEntity,
    opacity: f32,
    stamps: &HashMap<AssetId, DecodedImage>,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let half =
        Vec2::new(32.0 * stamp.scale.x.abs(), 32.0 * stamp.scale.y.abs()).max(Vec2::splat(8.0));
    let tint = stamp.custom_tints[0];
    let alpha = (stamp.opacity * opacity).clamp(0.0, 1.0);
    if alpha <= 1e-4 {
        return;
    }
    let (sin_r, cos_r) = stamp.rotation_rad.sin_cos();
    let corners = [
        Vec2::new(-half.x, -half.y),
        Vec2::new(half.x, -half.y),
        Vec2::new(half.x, half.y),
        Vec2::new(-half.x, half.y),
    ];
    let mut min_px = Vec2::splat(f32::INFINITY);
    let mut max_px = Vec2::splat(f32::NEG_INFINITY);
    for c in corners {
        let w = stamp.position + Vec2::new(c.x * cos_r - c.y * sin_r, c.x * sin_r + c.y * cos_r);
        let p = target.world_to_tile_px(w);
        min_px = min_px.min(p);
        max_px = max_px.max(p);
    }
    let tw = target.render_rect.2;
    let th = target.render_rect.3;
    let x0 = (min_px.x.floor() as i32).max(0) as u32;
    let y0 = (min_px.y.floor() as i32).max(0) as u32;
    let x1 = (max_px.x.ceil() as i32).min(tw as i32 - 1);
    let y1 = (max_px.y.ceil() as i32).min(th as i32 - 1);
    if x1 < x0 as i32 || y1 < y0 as i32 {
        return;
    }

    let tex = stamps.get(&stamp.asset);
    for py in y0..=y1 as u32 {
        for px in x0..=x1 as u32 {
            let world = target.tile_px_to_world(px, py) - stamp.position;
            let lx = world.x * cos_r + world.y * sin_r;
            let ly = -world.x * sin_r + world.y * cos_r;
            if lx.abs() > half.x || ly.abs() > half.y {
                continue;
            }
            let u = (lx / (half.x * 2.0)) + 0.5;
            let v = (ly / (half.y * 2.0)) + 0.5;
            let sample = if let Some(img) = tex {
                sample_rgba_bilinear(&img.rgba, img.width as usize, img.height as usize, u, v)
            } else if Vec2::new(u - 0.5, v - 0.5).length() <= 0.48 {
                [0.55, 0.65, 0.78, 0.75]
            } else {
                continue;
            };
            let src = [
                sample[0] * tint.r,
                sample[1] * tint.g,
                sample[2] * tint.b,
                sample[3] * alpha,
            ];
            let idx = ((py * tw + px) as usize) * 4;
            if idx + 3 < tile_rgba.len() {
                blend_over_rgba(&mut tile_rgba[idx..idx + 4], src);
            }
        }
    }
}

/// Renders the map grid overlay respecting `Grid` layer opacity.
pub fn render_grid_tile(
    scene: &SceneDocument,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let alpha = (opacity * 0.43).clamp(0.0, 1.0);
    if alpha <= 1e-4 {
        return;
    }
    let step = scene.grid.safe_cell_size();
    let w = scene.dimensions.0 as f32;
    let h = scene.dimensions.1 as f32;
    let col = [1.0, 1.0, 1.0, alpha];
    let half_w = (0.5 * target.world_to_export_scale().x).max(0.5);

    let world_min = target.tile_px_to_world(0, 0);
    let world_max = target.tile_px_to_world(target.render_rect.2, target.render_rect.3);

    let mut x = ((world_min.x / step).floor().max(0.0)) * step;
    while x <= world_max.x.min(w) + 0.01 {
        raster_capsule(
            tile_rgba,
            target,
            Vec2::new(x, 0.0),
            Vec2::new(x, h),
            half_w,
            col,
        );
        x += step;
    }

    let mut y = ((world_min.y / step).floor().max(0.0)) * step;
    while y <= world_max.y.min(h) + 0.01 {
        raster_capsule(
            tile_rgba,
            target,
            Vec2::new(0.0, y),
            Vec2::new(w, y),
            half_w,
            col,
        );
        y += step;
    }
}

/// Renders a cartographic label along its straight or curved baseline using clean-room glyphs.
pub fn render_label_tile(
    label: &LabelEntity,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let chars: Vec<char> = label.text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let placements = curved_text_glyph_transforms(
        chars.len(),
        label.position,
        label.font_size,
        label.curvature,
        label.rotation_rad,
    );
    let fill = rgba_with_opacity(label.color, opacity);
    let outline = rgba_with_opacity(label.outline_color, opacity);
    let cell = (label.font_size / 7.0).max(1.2);
    let dot_r = (cell * 0.65 * target.world_to_export_scale().x).max(0.75);

    for (ch, place) in chars.iter().zip(placements.iter()) {
        if ch.is_whitespace() {
            continue;
        }
        let rows = glyph_bitmap_5x7(*ch);
        let (sin_a, cos_a) = place.angle_rad.sin_cos();
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5u8 {
                if (bits & (1 << (4 - rx))) == 0 {
                    continue;
                }
                let lx = (f32::from(rx) - 2.0) * cell;
                let ly = (ry as f32 - 3.0) * cell;
                let pos = place.pos + Vec2::new(lx * cos_a - ly * sin_a, lx * sin_a + ly * cos_a);
                raster_disc(tile_rgba, target, pos, dot_r * 1.45, outline);
                raster_disc(tile_rgba, target, pos, dot_r, fill);
            }
        }
    }
}

/// Optionally renders a token disc when `include_tokens` is enabled.
pub fn render_token_tile(vis: &EvaluatedVision, target: TileRenderTarget, tile_rgba: &mut [u8]) {
    let s = target.world_to_export_scale().x;
    let r = (vis.token.radius * s).max(3.0);
    let fill = rgba_with_opacity(vis.token.color, vis.layer_opacity);
    raster_disc(
        tile_rgba,
        target,
        vis.token.position,
        r + 1.5,
        [1.0, 1.0, 1.0, vis.layer_opacity],
    );
    raster_disc(tile_rgba, target, vis.token.position, r, fill);
}

fn rgba_with_opacity(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [c.r, c.g, c.b, (c.a * opacity).clamp(0.0, 1.0)]
}
