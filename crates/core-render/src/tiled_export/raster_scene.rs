//! World-space terrain splatting, animated water, and background image tile rasterization.
//!
//! Defines [`SurfaceTileBackend`] so headless tests and WASM run deterministically on CPU
//! via [`SoftwareSurfaceBackend`], while native runtime can accelerate terrain & water
//! tile rendering on `wgpu` using a bounded offscreen tile target.

use core_assets::DecodedImage;
use core_schema::{TERRAIN_SLOT_COUNT, TerrainSplatMap, WaterSurfaceDoc};
use glam::{Vec2, Vec3};

/// World-to-pixel mapping for a single padded export tile.
#[derive(Debug, Clone, Copy)]
pub struct TileRenderTarget {
    /// Padded output-space rectangle `(x, y, width, height)` in export pixels.
    pub render_rect: (i32, i32, u32, u32),
    /// Full final export image dimensions `(width, height)` in pixels.
    pub output_dims: (u32, u32),
    /// Source scene dimensions `(width, height)` in world pixels.
    pub scene_dims: (u32, u32),
    /// Animation timestamp (seconds) for deterministic water sampling.
    pub water_time_sec: f32,
}

impl TileRenderTarget {
    /// Scale factor from scene world pixels to output export pixels `(sx, sy)`.
    #[must_use]
    pub fn world_to_export_scale(self) -> Vec2 {
        Vec2::new(
            self.output_dims.0.max(1) as f32 / self.scene_dims.0.max(1) as f32,
            self.output_dims.1.max(1) as f32 / self.scene_dims.1.max(1) as f32,
        )
    }

    /// Converts a tile-local pixel center `(px, py)` to continuous scene world coordinates.
    #[must_use]
    pub fn tile_px_to_world(self, px: u32, py: u32) -> Vec2 {
        let gx = self.render_rect.0 as f32 + px as f32 + 0.5;
        let gy = self.render_rect.1 as f32 + py as f32 + 0.5;
        let inv_x = self.scene_dims.0.max(1) as f32 / self.output_dims.0.max(1) as f32;
        let inv_y = self.scene_dims.1.max(1) as f32 / self.output_dims.1.max(1) as f32;
        Vec2::new(gx * inv_x, gy * inv_y)
    }

    /// Converts a scene world coordinate into tile-local pixel coordinates.
    #[must_use]
    pub fn world_to_tile_px(self, world: Vec2) -> Vec2 {
        let s = self.world_to_export_scale();
        Vec2::new(
            world.x * s.x - self.render_rect.0 as f32,
            world.y * s.y - self.render_rect.1 as f32,
        )
    }
}

/// Pluggable tile surface rasterization backend (CPU deterministic or `wgpu` offscreen tile).
pub trait SurfaceTileBackend {
    /// Composites an 8-slot height-modulated [`TerrainSplatMap`] onto `tile_rgba` at `opacity`.
    fn render_terrain_tile(
        &mut self,
        splat: &TerrainSplatMap,
        target: TileRenderTarget,
        opacity: f32,
        tile_rgba: &mut [u8],
    );

    /// Composites a Marching Squares [`WaterSurfaceDoc`] onto `tile_rgba` at `opacity`.
    fn render_water_tile(
        &mut self,
        water: &WaterSurfaceDoc,
        target: TileRenderTarget,
        opacity: f32,
        tile_rgba: &mut [u8],
    );
}

/// Pure-Rust deterministic surface backend matching `shaders/terrain_splat_2d.wgsl`
/// and `shaders/water_animated_2d.wgsl` in continuous world space (seamless across tiles).
#[derive(Debug, Default, Clone, Copy)]
pub struct SoftwareSurfaceBackend;

impl SurfaceTileBackend for SoftwareSurfaceBackend {
    fn render_terrain_tile(
        &mut self,
        splat: &TerrainSplatMap,
        target: TileRenderTarget,
        opacity: f32,
        tile_rgba: &mut [u8],
    ) {
        let alpha = opacity.clamp(0.0, 1.0);
        if alpha <= 1e-4 || splat.width == 0 || splat.height == 0 {
            return;
        }
        let w = target.render_rect.2;
        let h = target.render_rect.3;
        let scene_w = target.scene_dims.0.max(1) as f32;
        let scene_h = target.scene_dims.1.max(1) as f32;

        for py in 0..h {
            for px in 0..w {
                let world = target.tile_px_to_world(px, py);
                let u = (world.x / scene_w).clamp(0.0, 1.0);
                let v = (world.y / scene_h).clamp(0.0, 1.0);
                let rgb = evaluate_terrain_rgb(splat, world, u, v);
                let idx = ((py * w + px) as usize) * 4;
                if idx + 3 < tile_rgba.len() {
                    blend_over_rgba(&mut tile_rgba[idx..idx + 4], [rgb.x, rgb.y, rgb.z, alpha]);
                }
            }
        }
    }

    fn render_water_tile(
        &mut self,
        water: &WaterSurfaceDoc,
        target: TileRenderTarget,
        opacity: f32,
        tile_rgba: &mut [u8],
    ) {
        let alpha = opacity.clamp(0.0, 1.0);
        if alpha <= 1e-4 || !water.field.values.iter().any(|&v| v >= 0.45) {
            return;
        }
        let w = target.render_rect.2;
        let h = target.render_rect.3;
        let threshold = 0.5f32;
        let t = target.water_time_sec * water.wave_speed;
        let scale = water.wave_scale.max(0.25) * 0.035;

        for py in 0..h {
            for px in 0..w {
                let world = target.tile_px_to_world(px, py);
                let field_val = sample_scalar_field_world(&water.field, world);
                let edge_alpha = smoothstep(threshold - 0.04, threshold + 0.03, field_val);
                if edge_alpha < 0.01 {
                    continue;
                }
                let depth = ((field_val - threshold) / (1.0 - threshold).max(0.01)).clamp(0.0, 1.0);
                let p1 = world * scale + Vec2::new(t * 0.55, t * 0.32);
                let p2 = world * (scale * 1.45) + Vec2::new(-t * 0.41, t * 0.63);
                let wave1 = (p1.x * 2.3 + (p1.y * 1.9).cos()).sin() * 0.5 + 0.5;
                let wave2 = (p2.y * 2.1 + (p2.x * 2.7).sin()).cos() * 0.5 + 0.5;
                let caustic = smoothstep(0.62, 0.96, wave1 * wave2);

                let shallow = Vec3::new(
                    water.shallow_color.r,
                    water.shallow_color.g,
                    water.shallow_color.b,
                );
                let deep = Vec3::new(water.deep_color.r, water.deep_color.g, water.deep_color.b);
                let foam = Vec3::new(water.foam_color.r, water.foam_color.g, water.foam_color.b);
                let mut rgb = shallow.lerp(deep, smoothstep(0.0, 0.85, depth));
                rgb += Vec3::new(0.18, 0.28, 0.34) * caustic * (0.45 + 0.55 * (1.0 - depth));

                let foam_wave = (depth * 24.0 - t * 3.2 + wave1 * 2.5).sin() * 0.5 + 0.5;
                let shore_mask = 1.0 - smoothstep(0.0, 0.22, depth);
                let foam_str =
                    (shore_mask * (0.45 + 0.55 * foam_wave) * water.foam_color.a).clamp(0.0, 0.9);
                rgb = rgb.lerp(foam, foam_str);

                let base_a =
                    water.shallow_color.a + (water.deep_color.a - water.shallow_color.a) * depth;
                let final_a = (edge_alpha * base_a * alpha).clamp(0.0, 1.0);
                let idx = ((py * w + px) as usize) * 4;
                if idx + 3 < tile_rgba.len() {
                    blend_over_rgba(
                        &mut tile_rgba[idx..idx + 4],
                        [
                            rgb.x.clamp(0.0, 1.0),
                            rgb.y.clamp(0.0, 1.0),
                            rgb.z.clamp(0.0, 1.0),
                            final_a,
                        ],
                    );
                }
            }
        }
    }
}

/// Composites a decoded background image onto `tile_rgba` with bilinear sampling.
pub fn composite_background_tile(
    bg: &DecodedImage,
    target: TileRenderTarget,
    opacity: f32,
    tile_rgba: &mut [u8],
) {
    let alpha = opacity.clamp(0.0, 1.0);
    if alpha <= 1e-4 || bg.width == 0 || bg.height == 0 {
        return;
    }
    let w = target.render_rect.2;
    let h = target.render_rect.3;
    let scene_w = target.scene_dims.0.max(1) as f32;
    let scene_h = target.scene_dims.1.max(1) as f32;

    for py in 0..h {
        for px in 0..w {
            let world = target.tile_px_to_world(px, py);
            if world.x < 0.0 || world.y < 0.0 || world.x > scene_w || world.y > scene_h {
                continue;
            }
            let u = world.x / scene_w;
            let v = world.y / scene_h;
            let mut c = sample_rgba_bilinear(&bg.rgba, bg.width as usize, bg.height as usize, u, v);
            c[3] *= alpha;
            let idx = ((py * w + px) as usize) * 4;
            if idx + 3 < tile_rgba.len() {
                blend_over_rgba(&mut tile_rgba[idx..idx + 4], c);
            }
        }
    }
}

/// Evaluates the 8-slot height-modulated terrain RGB matching `shaders/terrain_splat_2d.wgsl`.
#[must_use]
pub fn evaluate_terrain_rgb(splat: &TerrainSplatMap, world: Vec2, u: f32, v: f32) -> Vec3 {
    let wa = sample_rgba_bilinear(&splat.weights_a, splat.width, splat.height, u, v);
    let wb = sample_rgba_bilinear(&splat.weights_b, splat.width, splat.height, u, v);
    let weights = [wa[0], wa[1], wa[2], wa[3], wb[0], wb[1], wb[2], wb[3]];

    let mut heights = [0.0f32; TERRAIN_SLOT_COUNT];
    let mut slot_rgb = [Vec3::ZERO; TERRAIN_SLOT_COUNT];
    let mut max_h = -10.0f32;

    for i in 0..TERRAIN_SLOT_COUNT {
        let slot = &splat.slots[i];
        let freq = slot.height_freq.max(0.01);
        let contrast = slot.height_contrast.clamp(0.05, 0.9);
        let seed_offset = Vec2::new(i as f32 * 37.1, i as f32 * 19.7);
        let h = fbm2(world * freq + seed_offset);
        heights[i] = h * contrast;
        let sec = Vec3::new(
            slot.secondary_color.r,
            slot.secondary_color.g,
            slot.secondary_color.b,
        );
        let base = Vec3::new(slot.base_color.r, slot.base_color.g, slot.base_color.b);
        slot_rgb[i] = sec.lerp(base, (h * 1.15).clamp(0.0, 1.0));
        if weights[i] > 0.002 {
            max_h = max_h.max(weights[i] + heights[i]);
        }
    }

    let cut = max_h - 0.16;
    let mut accum_rgb = Vec3::ZERO;
    let mut accum_w = 0.0f32;
    for i in 0..TERRAIN_SLOT_COUNT {
        if weights[i] > 0.002 {
            let b = (weights[i] + heights[i] - cut).max(0.0);
            accum_rgb += slot_rgb[i] * b;
            accum_w += b;
        }
    }
    if accum_w > 0.0001 {
        accum_rgb / accum_w
    } else {
        let b = splat.slots[0].base_color;
        Vec3::new(b.r, b.g, b.b)
    }
}

/// Deterministic 2-octave value noise matching `shaders/terrain_splat_2d.wgsl`.
#[must_use]
pub fn fbm2(p: Vec2) -> f32 {
    value_noise(p) * 0.65 + value_noise(p * 2.13 + Vec2::new(17.4, 9.2)) * 0.35
}

fn value_noise(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec2::splat(3.0) - f * 2.0);
    let a = hash21(i);
    let b = hash21(i + Vec2::new(1.0, 0.0));
    let c = hash21(i + Vec2::new(0.0, 1.0));
    let d = hash21(i + Vec2::new(1.0, 1.0));
    let ab = a + (b - a) * u.x;
    let cd = c + (d - c) * u.x;
    ab + (cd - ab) * u.y
}

fn hash21(p: Vec2) -> f32 {
    let mut p3 = Vec3::new(p.x, p.y, p.x) * 0.1031;
    p3 = p3 - p3.floor();
    let dot = p3.dot(Vec3::new(p3.y, p3.z, p3.x) + Vec3::splat(33.33));
    let v = (p3.x + p3.y) * dot;
    v - v.floor()
}

/// Smooth Hermite interpolation between `edge0` and `edge1`.
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Bilinear RGBA8 sampler returning normalized `[r, g, b, a]` in `0.0..=1.0`.
#[must_use]
pub fn sample_rgba_bilinear(data: &[u8], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
    if w == 0 || h == 0 || data.len() < w * h * 4 {
        return [0.0; 4];
    }
    let fx = (u.clamp(0.0, 1.0) * (w.saturating_sub(1)) as f32).clamp(0.0, (w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * (h.saturating_sub(1)) as f32).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let read = |x: usize, y: usize| -> [f32; 4] {
        let base = (y * w + x) * 4;
        [
            f32::from(data[base]) / 255.0,
            f32::from(data[base + 1]) / 255.0,
            f32::from(data[base + 2]) / 255.0,
            f32::from(data[base + 3]) / 255.0,
        ]
    };

    let c00 = read(x0, y0);
    let c10 = read(x1, y0);
    let c01 = read(x0, y1);
    let c11 = read(x1, y1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = c00[c] + (c10[c] - c00[c]) * tx;
        let bot = c01[c] + (c11[c] - c01[c]) * tx;
        out[c] = top + (bot - top) * ty;
    }
    out
}

/// Bilinearly samples a [`core_geom::ScalarField2D`] at continuous world position `world`.
#[must_use]
pub fn sample_scalar_field_world(field: &core_geom::ScalarField2D, world: Vec2) -> f32 {
    if field.width == 0 || field.height == 0 || field.values.len() < field.width * field.height {
        return 0.0;
    }
    let cs = field.cell_size.max(1e-3);
    let fx = (world.x / cs).clamp(0.0, (field.width - 1) as f32);
    let fy = (world.y / cs).clamp(0.0, (field.height - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(field.width - 1);
    let y1 = (y0 + 1).min(field.height - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let v00 = field.values[y0 * field.width + x0];
    let v10 = field.values[y0 * field.width + x1];
    let v01 = field.values[y1 * field.width + x0];
    let v11 = field.values[y1 * field.width + x1];
    let top = v00 + (v10 - v00) * tx;
    let bot = v01 + (v11 - v01) * tx;
    top + (bot - top) * ty
}

/// Straight-alpha Porter-Duff Source-Over compositing into an RGBA8 pixel slice.
#[inline]
pub fn blend_over_rgba(dst: &mut [u8], src: [f32; 4]) {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let da = f32::from(dst[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        dst.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    for c in 0..3 {
        let dc = f32::from(dst[c]) / 255.0;
        let sc = src[c].clamp(0.0, 1.0);
        let out_c = (sc * sa + dc * da * (1.0 - sa)) / out_a;
        dst[c] = (out_c.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}
