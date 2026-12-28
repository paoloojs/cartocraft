//! 8-slot height-modulated terrain splat weight map (`2 × RGBA8` for WebGL2 downlevel parity).

use super::{BiomePreset, TERRAIN_SLOT_COUNT, TerrainSlot, default_revision};
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// 8-slot height-modulated terrain splat weight map (`2 × RGBA8` for WebGL2 downlevel parity).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainSplatMap {
    /// Active biome preset.
    pub biome: BiomePreset,
    /// All 8 terrain material slots.
    pub slots: [TerrainSlot; TERRAIN_SLOT_COUNT],
    /// Weight map width in texels.
    pub width: usize,
    /// Weight map height in texels.
    pub height: usize,
    /// Packed RGBA8 weights for slots `0..4` (`len == width * height * 4`).
    pub weights_a: Vec<u8>,
    /// Packed RGBA8 weights for slots `4..8` (`len == width * height * 4`).
    pub weights_b: Vec<u8>,
    /// Incrementing revision counter for GPU texture upload synchronization.
    #[serde(skip, default = "default_revision")]
    pub revision: u64,
}

impl TerrainSplatMap {
    /// Creates an 8-slot splat map initialized to 100% slot `0` with `biome` presets.
    #[must_use]
    pub fn new(width: usize, height: usize, biome: BiomePreset) -> Self {
        let w = width.clamp(16, 512);
        let h = height.clamp(16, 512);
        let texels = w * h;
        let mut weights_a = vec![0u8; texels * 4];
        for i in 0..texels {
            weights_a[i * 4] = 255; // Slot 0 = 1.0
        }
        Self {
            biome,
            slots: biome.slots(),
            width: w,
            height: h,
            weights_a,
            weights_b: vec![0u8; texels * 4],
            revision: 1,
        }
    }

    /// Switches the active biome preset while preserving all painted terrain weights.
    pub fn set_biome(&mut self, biome: BiomePreset) {
        self.biome = biome;
        self.slots = biome.slots();
        self.revision = self.revision.saturating_add(1);
    }

    /// Paints `slot_index` (`0..8`) inside a circular brush at `world_pos` over a scene of
    /// `scene_size` pixels, normalizing all 8 weights per texel cleanly.
    pub fn paint_disc(
        &mut self,
        world_pos: Vec2,
        scene_size: Vec2,
        radius_world: f32,
        slot_index: usize,
        strength: f32,
    ) -> bool {
        if slot_index >= TERRAIN_SLOT_COUNT || scene_size.x < 1.0 || scene_size.y < 1.0 {
            return false;
        }
        let sx = self.width as f32 / scene_size.x;
        let sy = self.height as f32 / scene_size.y;
        let cx = world_pos.x * sx;
        let cy = world_pos.y * sy;
        let rx = (radius_world * sx).max(1.0);
        let ry = (radius_world * sy).max(1.0);

        let min_x = ((cx - rx).floor() as isize).max(0) as usize;
        let max_x = ((cx + rx).ceil() as isize).min(self.width as isize - 1) as usize;
        let min_y = ((cy - ry).floor() as isize).max(0) as usize;
        let max_y = ((cy + ry).ceil() as isize).min(self.height as isize - 1) as usize;
        let str_clamped = strength.clamp(0.02, 1.0);

        let mut changed = false;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let dy = (y as f32 + 0.5 - cy) / ry;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist >= 1.0 {
                    continue;
                }
                let t = 1.0 - dist;
                let alpha = (t * t * (3.0 - 2.0 * t)) * str_clamped;
                let base = (y * self.width + x) * 4;

                let mut w = [0.0f32; TERRAIN_SLOT_COUNT];
                for c in 0..4 {
                    w[c] = f32::from(self.weights_a[base + c]) / 255.0;
                    w[c + 4] = f32::from(self.weights_b[base + c]) / 255.0;
                }
                for (i, val) in w.iter_mut().enumerate() {
                    let target = if i == slot_index { 1.0 } else { 0.0 };
                    *val = *val * (1.0 - alpha) + target * alpha;
                }
                let sum: f32 = w.iter().sum::<f32>().max(1e-5);
                for c in 0..4 {
                    let qa = ((w[c] / sum).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let qb = ((w[c + 4] / sum).clamp(0.0, 1.0) * 255.0).round() as u8;
                    if self.weights_a[base + c] != qa || self.weights_b[base + c] != qb {
                        self.weights_a[base + c] = qa;
                        self.weights_b[base + c] = qb;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
        changed
    }

    /// Reference height-modulated 8-slot blending formula matching `shaders/terrain_splat_2d.wgsl`.
    #[must_use]
    pub fn height_modulated_blend(
        weights: [f32; TERRAIN_SLOT_COUNT],
        heights: [f32; TERRAIN_SLOT_COUNT],
        depth: f32,
    ) -> [f32; TERRAIN_SLOT_COUNT] {
        let d = depth.clamp(0.02, 0.5);
        let mut ma = f32::NEG_INFINITY;
        for i in 0..TERRAIN_SLOT_COUNT {
            if weights[i] > 1e-4 {
                ma = ma.max(weights[i] + heights[i]);
            }
        }
        if !ma.is_finite() {
            let mut fallback = [0.0; TERRAIN_SLOT_COUNT];
            fallback[0] = 1.0;
            return fallback;
        }
        let cut = ma - d;
        let mut out = [0.0f32; TERRAIN_SLOT_COUNT];
        let mut sum = 0.0f32;
        for i in 0..TERRAIN_SLOT_COUNT {
            if weights[i] > 1e-4 {
                let b = (weights[i] + heights[i] - cut).max(0.0);
                out[i] = b;
                sum += b;
            }
        }
        if sum > 1e-6 {
            for v in &mut out {
                *v /= sum;
            }
        } else {
            out[0] = 1.0;
        }
        out
    }
}
