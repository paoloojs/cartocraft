//! Deterministic 16-bit grayscale heightmap evaluation from terrain splat elevation,
//! water bathymetry, cave relief, floor plinths, and pitched architectural roofs.
//!
//! Strictly export-safe: never reads editor overlays or `SceneDocument::trace_image`.

use super::raster_scene::{
    TileRenderTarget, fbm2, sample_rgba_bilinear, sample_scalar_field_world, smoothstep,
};
use crate::scene_eval::{EvaluatedRoofItem, EvaluatedScene};
use core_geom::triangulate_polygon;
use core_schema::{SceneDocument, TERRAIN_SLOT_COUNT, TerrainSplatMap};
use glam::Vec2;

/// Renders a single padded tile of 16-bit normalized height values (`0..=65535`)
/// into `tile_u16` (row-major, `len >= width * height`).
pub fn render_heightmap_tile(
    scene: &SceneDocument,
    eval: &EvaluatedScene,
    target: TileRenderTarget,
    tile_u16: &mut [u16],
) {
    let tw = target.render_rect.2;
    let th = target.render_rect.3;
    let scene_w = target.scene_dims.0.max(1) as f32;
    let scene_h = target.scene_dims.1.max(1) as f32;

    let has_water = scene
        .water
        .as_ref()
        .is_some_and(|w| w.field.values.iter().any(|&v| v >= 0.45));
    let has_cave = scene
        .cave
        .as_ref()
        .is_some_and(|c| c.field.values.iter().any(|&v| v >= 0.35));

    // Step 1: Continuous world-space terrain + water bathymetry + cave relief
    for py in 0..th {
        for px in 0..tw {
            let world = target.tile_px_to_world(px, py);
            let u = (world.x / scene_w).clamp(0.0, 1.0);
            let v = (world.y / scene_h).clamp(0.0, 1.0);

            let mut h = if let Some(splat) = &scene.terrain {
                evaluate_terrain_height(splat, world, u, v)
            } else {
                0.40
            };

            if has_water && let Some(water) = &scene.water {
                let fv = sample_scalar_field_world(&water.field, world);
                let mask = smoothstep(0.46, 0.53, fv);
                if mask > 0.001 {
                    let depth = ((fv - 0.5) / 0.5).clamp(0.0, 1.0);
                    let water_bed = 0.24 - depth * 0.19;
                    h = h * (1.0 - mask) + water_bed * mask;
                }
            }

            if has_cave && let Some(cave) = &scene.cave {
                let cv = sample_scalar_field_world(&cave.field, world);
                if cv >= 0.5 {
                    h = (h - 0.06).max(0.18);
                } else if cv >= 0.36 {
                    let rim = 1.0 - ((cv - 0.43).abs() / 0.07).clamp(0.0, 1.0);
                    h = (h + rim * 0.10).min(0.95);
                }
            }

            let idx = (py * tw + px) as usize;
            if idx < tile_u16.len() {
                tile_u16[idx] = to_u16_height(h);
            }
        }
    }

    // Step 2: Architectural floors establish a clean level plinth elevation
    let floor_u16 = to_u16_height(0.50);
    for (_, _, floor) in &eval.floors {
        for tri in triangulate_polygon(&floor.polygon) {
            raster_height_triangle_max(tile_u16, target, tri, floor_u16);
        }
    }

    // Step 3: Pitched architectural roofs rise smoothly from eave to ridge peak
    for item in &eval.roofs {
        raster_roof_height(tile_u16, target, item);
    }
}

fn evaluate_terrain_height(splat: &TerrainSplatMap, world: Vec2, u: f32, v: f32) -> f32 {
    // Slot geological bias (grass/dirt low-mid, rock/cliff/snow higher)
    const SLOT_BASE_HEIGHT: [f32; TERRAIN_SLOT_COUNT] =
        [0.36, 0.38, 0.42, 0.48, 0.34, 0.44, 0.52, 0.58];

    let wa = sample_rgba_bilinear(&splat.weights_a, splat.width, splat.height, u, v);
    let wb = sample_rgba_bilinear(&splat.weights_b, splat.width, splat.height, u, v);
    let weights = [wa[0], wa[1], wa[2], wa[3], wb[0], wb[1], wb[2], wb[3]];

    let mut sum_h = 0.0f32;
    let mut sum_w = 0.0f32;
    for i in 0..TERRAIN_SLOT_COUNT {
        let w = weights[i];
        if w <= 0.002 {
            continue;
        }
        let slot = &splat.slots[i];
        let freq = slot.height_freq.max(0.01);
        let contrast = slot.height_contrast.clamp(0.05, 0.9);
        let seed_offset = Vec2::new(i as f32 * 37.1, i as f32 * 19.7);
        let micro = fbm2(world * freq + seed_offset) * contrast * 0.14;
        sum_h += (SLOT_BASE_HEIGHT[i] + micro) * w;
        sum_w += w;
    }
    if sum_w > 1e-4 {
        (sum_h / sum_w).clamp(0.05, 0.95)
    } else {
        0.38
    }
}

fn raster_roof_height(tile_u16: &mut [u16], target: TileRenderTarget, item: &EvaluatedRoofItem) {
    let roof = &item.roof;
    let eval = &item.evaluated;
    let pitch_factor = (roof.pitch_deg.clamp(10.0, 75.0) - 10.0) / 65.0;
    let eave_h = 0.62f32;
    let ridge_h = (0.76 + pitch_factor * 0.22).clamp(0.65, 0.98);

    let mut min_px = Vec2::splat(f32::INFINITY);
    let mut max_px = Vec2::splat(f32::NEG_INFINITY);
    for &c in &eval.footprint {
        let p = target.world_to_tile_px(c);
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

    let half_span = (roof.size.x.min(roof.size.y) * 0.5 + roof.overhang.max(0.0)).max(8.0);
    for py in y0..=y1 as u32 {
        for px in x0..=x1 as u32 {
            let world = target.tile_px_to_world(px, py);
            if !point_in_convex_quad(world, &eval.footprint) {
                continue;
            }
            let dist_ridge = min_dist_to_segments(world, &eval.ridge_lines)
                .unwrap_or_else(|| world.distance(roof.center));
            let t = (1.0 - (dist_ridge / half_span).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let val = to_u16_height(eave_h + (ridge_h - eave_h) * t);
            let idx = (py * tw + px) as usize;
            if idx < tile_u16.len() && val > tile_u16[idx] {
                tile_u16[idx] = val;
            }
        }
    }
}

fn raster_height_triangle_max(
    tile_u16: &mut [u16],
    target: TileRenderTarget,
    tri_world: [Vec2; 3],
    value: u16,
) {
    let p0 = target.world_to_tile_px(tri_world[0]);
    let p1 = target.world_to_tile_px(tri_world[1]);
    let p2 = target.world_to_tile_px(tri_world[2]);
    let area = (p2.x - p0.x) * (p1.y - p0.y) - (p2.y - p0.y) * (p1.x - p0.x);
    if area.abs() < 1e-5 {
        return;
    }
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    let tw = target.render_rect.2;
    let th = target.render_rect.3;
    let min_x = (p0.x.min(p1.x).min(p2.x).floor() as i32).max(0) as u32;
    let min_y = (p0.y.min(p1.y).min(p2.y).floor() as i32).max(0) as u32;
    let max_x = (p0.x.max(p1.x).max(p2.x).ceil() as i32).min(tw as i32 - 1);
    let max_y = (p0.y.max(p1.y).max(p2.y).ceil() as i32).min(th as i32 - 1);
    if max_x < min_x as i32 || max_y < min_y as i32 {
        return;
    }

    for py in min_y..=max_y as u32 {
        for px in min_x..=max_x as u32 {
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
            let e0 = (p.x - p1.x) * (p2.y - p1.y) - (p.y - p1.y) * (p2.x - p1.x);
            let e1 = (p.x - p2.x) * (p0.y - p2.y) - (p.y - p2.y) * (p0.x - p2.x);
            let e2 = (p.x - p0.x) * (p1.y - p0.y) - (p.y - p0.y) * (p1.x - p0.x);
            if e0 * sign >= -1e-4 && e1 * sign >= -1e-4 && e2 * sign >= -1e-4 {
                let idx = (py * tw + px) as usize;
                if idx < tile_u16.len() && value > tile_u16[idx] {
                    tile_u16[idx] = value;
                }
            }
        }
    }
}

fn point_in_convex_quad(p: Vec2, q: &[Vec2; 4]) -> bool {
    let mut pos = false;
    let mut neg = false;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 1e-4 {
            pos = true;
        } else if cross < -1e-4 {
            neg = true;
        }
    }
    !(pos && neg)
}

fn min_dist_to_segments(p: Vec2, segs: &[(Vec2, Vec2)]) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &(a, b) in segs {
        let ab = b - a;
        let len2 = ab.length_squared();
        let t = if len2 > 1e-6 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = p.distance(a + ab * t);
        best = Some(best.map_or(d, |cur| cur.min(d)));
    }
    best
}

#[inline]
fn to_u16_height(h: f32) -> u16 {
    (h.clamp(0.0, 1.0) * 65535.0).round() as u16
}
