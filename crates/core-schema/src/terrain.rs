//! 8-slot height-modulated terrain splatting, biome presets, Marching Squares cave/water
//! surfaces, and non-exportable `TraceImage` blueprint reference configuration.

use crate::entities::ColorRgba;
use crate::ids::AssetId;
use core_geom::ScalarField2D;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Number of simultaneous terrain splat slots (`2 × RGBA8` weight textures for WebGL2 parity).
pub const TERRAIN_SLOT_COUNT: usize = 8;

/// Built-in multi-slot biome presets for `TerrainBrush`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BiomePreset {
    /// Grass, moss, packed dirt, cobble, mud, stone slabs, gravel, dry leaves.
    #[default]
    TemperateForest,
    /// Sand dunes, cracked clay, sandstone, oasis grass, red rock, salt flat, gravel, ruins tile.
    AridDesert,
    /// Powder snow, packed ice, alpine slate, tundra moss, frozen mud, granite, pine needles, scree.
    AlpineSnow,
    /// Basalt, damp slate, fungal moss, crystal dust, cavern mud, obsidian, stalagmite rock, rubble.
    UnderdarkCavern,
    /// Peat moss, wet silt, marsh grass, boardwalk plank, bog mud, limestone, reeds, gravel.
    CoastalMarsh,
}

impl BiomePreset {
    /// All built-in biome presets in display order.
    pub const ALL: [Self; 5] = [
        Self::TemperateForest,
        Self::AridDesert,
        Self::AlpineSnow,
        Self::UnderdarkCavern,
        Self::CoastalMarsh,
    ];

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TemperateForest => "Temperate Forest",
            Self::AridDesert => "Arid Desert",
            Self::AlpineSnow => "Alpine Snow",
            Self::UnderdarkCavern => "Underdark Cavern",
            Self::CoastalMarsh => "Coastal Marsh",
        }
    }

    /// Generates the 8 cohesive [`TerrainSlot`] definitions for this biome.
    #[must_use]
    pub fn slots(self) -> [TerrainSlot; TERRAIN_SLOT_COUNT] {
        match self {
            Self::TemperateForest => [
                slot(
                    "Stone Base",
                    [0.22, 0.23, 0.26],
                    [0.16, 0.17, 0.20],
                    0.045,
                    0.35,
                ),
                slot(
                    "Meadow Grass",
                    [0.24, 0.42, 0.22],
                    [0.18, 0.33, 0.16],
                    0.060,
                    0.40,
                ),
                slot(
                    "Forest Moss",
                    [0.17, 0.32, 0.19],
                    [0.12, 0.24, 0.14],
                    0.075,
                    0.45,
                ),
                slot(
                    "Packed Dirt",
                    [0.38, 0.29, 0.21],
                    [0.29, 0.21, 0.15],
                    0.055,
                    0.35,
                ),
                slot(
                    "Cobblestone",
                    [0.42, 0.43, 0.46],
                    [0.26, 0.27, 0.30],
                    0.095,
                    0.65,
                ),
                slot(
                    "Wet Mud",
                    [0.25, 0.20, 0.16],
                    [0.18, 0.14, 0.11],
                    0.050,
                    0.30,
                ),
                slot(
                    "River Gravel",
                    [0.46, 0.44, 0.40],
                    [0.34, 0.32, 0.29],
                    0.110,
                    0.55,
                ),
                slot(
                    "Autumn Leaf",
                    [0.48, 0.31, 0.18],
                    [0.36, 0.21, 0.12],
                    0.080,
                    0.50,
                ),
            ],
            Self::AridDesert => [
                slot(
                    "Warm Sand",
                    [0.68, 0.56, 0.38],
                    [0.58, 0.46, 0.30],
                    0.035,
                    0.25,
                ),
                slot(
                    "Dune Crest",
                    [0.76, 0.65, 0.46],
                    [0.64, 0.54, 0.36],
                    0.040,
                    0.30,
                ),
                slot(
                    "Cracked Clay",
                    [0.54, 0.39, 0.28],
                    [0.38, 0.26, 0.18],
                    0.090,
                    0.60,
                ),
                slot(
                    "Red Sandstone",
                    [0.58, 0.32, 0.22],
                    [0.44, 0.23, 0.16],
                    0.070,
                    0.55,
                ),
                slot(
                    "Oasis Grass",
                    [0.26, 0.46, 0.24],
                    [0.18, 0.34, 0.17],
                    0.065,
                    0.40,
                ),
                slot(
                    "Salt Flat",
                    [0.78, 0.76, 0.72],
                    [0.66, 0.64, 0.60],
                    0.050,
                    0.30,
                ),
                slot(
                    "Desert Gravel",
                    [0.50, 0.44, 0.36],
                    [0.38, 0.33, 0.27],
                    0.110,
                    0.55,
                ),
                slot(
                    "Temple Flag",
                    [0.60, 0.54, 0.44],
                    [0.44, 0.39, 0.31],
                    0.085,
                    0.65,
                ),
            ],
            Self::AlpineSnow => [
                slot(
                    "Powder Snow",
                    [0.76, 0.80, 0.86],
                    [0.65, 0.70, 0.78],
                    0.035,
                    0.25,
                ),
                slot(
                    "Glacier Ice",
                    [0.46, 0.64, 0.76],
                    [0.34, 0.50, 0.64],
                    0.060,
                    0.45,
                ),
                slot(
                    "Alpine Slate",
                    [0.30, 0.33, 0.38],
                    [0.21, 0.24, 0.29],
                    0.080,
                    0.55,
                ),
                slot(
                    "Tundra Moss",
                    [0.28, 0.36, 0.26],
                    [0.20, 0.27, 0.19],
                    0.065,
                    0.40,
                ),
                slot(
                    "Frozen Mud",
                    [0.30, 0.27, 0.25],
                    [0.22, 0.19, 0.18],
                    0.055,
                    0.35,
                ),
                slot(
                    "Granite Slab",
                    [0.48, 0.50, 0.54],
                    [0.35, 0.37, 0.41],
                    0.095,
                    0.65,
                ),
                slot(
                    "Pine Needles",
                    [0.24, 0.28, 0.19],
                    [0.17, 0.20, 0.13],
                    0.085,
                    0.45,
                ),
                slot(
                    "Mountain Scree",
                    [0.42, 0.43, 0.45],
                    [0.30, 0.31, 0.33],
                    0.115,
                    0.60,
                ),
            ],
            Self::UnderdarkCavern => [
                slot(
                    "Dark Basalt",
                    [0.16, 0.16, 0.20],
                    [0.11, 0.11, 0.15],
                    0.055,
                    0.45,
                ),
                slot(
                    "Damp Slate",
                    [0.22, 0.24, 0.29],
                    [0.15, 0.17, 0.22],
                    0.075,
                    0.50,
                ),
                slot(
                    "Fungal Moss",
                    [0.18, 0.38, 0.36],
                    [0.12, 0.26, 0.26],
                    0.070,
                    0.45,
                ),
                slot(
                    "Crystal Dust",
                    [0.36, 0.26, 0.52],
                    [0.24, 0.17, 0.38],
                    0.090,
                    0.55,
                ),
                slot(
                    "Cavern Silt",
                    [0.24, 0.21, 0.20],
                    [0.17, 0.14, 0.14],
                    0.050,
                    0.35,
                ),
                slot(
                    "Obsidian Vein",
                    [0.12, 0.11, 0.16],
                    [0.22, 0.19, 0.28],
                    0.105,
                    0.65,
                ),
                slot(
                    "Cave Rubble",
                    [0.31, 0.30, 0.33],
                    [0.21, 0.20, 0.23],
                    0.110,
                    0.60,
                ),
                slot(
                    "Dwarven Tile",
                    [0.36, 0.34, 0.38],
                    [0.24, 0.22, 0.26],
                    0.085,
                    0.70,
                ),
            ],
            Self::CoastalMarsh => [
                slot(
                    "Marsh Grass",
                    [0.24, 0.36, 0.22],
                    [0.17, 0.27, 0.16],
                    0.060,
                    0.40,
                ),
                slot(
                    "Peat Moss",
                    [0.21, 0.30, 0.18],
                    [0.14, 0.22, 0.13],
                    0.075,
                    0.45,
                ),
                slot(
                    "Wet Silt",
                    [0.27, 0.25, 0.20],
                    [0.19, 0.17, 0.14],
                    0.045,
                    0.30,
                ),
                slot(
                    "Bog Mud",
                    [0.20, 0.18, 0.15],
                    [0.14, 0.12, 0.10],
                    0.050,
                    0.35,
                ),
                slot(
                    "Limestone",
                    [0.54, 0.53, 0.48],
                    [0.41, 0.40, 0.36],
                    0.085,
                    0.60,
                ),
                slot(
                    "Boardwalk",
                    [0.40, 0.30, 0.21],
                    [0.29, 0.21, 0.14],
                    0.095,
                    0.65,
                ),
                slot(
                    "Reed Bed",
                    [0.34, 0.38, 0.22],
                    [0.24, 0.28, 0.15],
                    0.090,
                    0.50,
                ),
                slot(
                    "Tidal Sand",
                    [0.52, 0.48, 0.38],
                    [0.40, 0.37, 0.29],
                    0.040,
                    0.30,
                ),
            ],
        }
    }
}

fn slot(
    name: &str,
    base: [f32; 3],
    secondary: [f32; 3],
    height_freq: f32,
    height_contrast: f32,
) -> TerrainSlot {
    TerrainSlot {
        name: name.to_string(),
        base_color: ColorRgba::new(base[0], base[1], base[2], 1.0),
        secondary_color: ColorRgba::new(secondary[0], secondary[1], secondary[2], 1.0),
        height_freq,
        height_contrast,
        asset: None,
    }
}

/// Configuration of a single terrain splatting material slot (`0..8`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainSlot {
    /// Human-readable material label.
    pub name: String,
    /// Primary surface tint.
    pub base_color: ColorRgba,
    /// Secondary micro-relief crevice/highlight tint.
    pub secondary_color: ColorRgba,
    /// Procedural micro-height spatial frequency.
    pub height_freq: f32,
    /// Height-modulation sharpness (`0.1..=0.8`).
    pub height_contrast: f32,
    /// Optional indexed seamless texture asset.
    pub asset: Option<AssetId>,
}

const fn default_revision() -> u64 {
    1
}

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

/// Sculptable animated water surface driven by Marching Squares & `water_animated_2d.wgsl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterSurfaceDoc {
    /// Scalar depth field (`>= 0.5` is water, `< 0.5` is dry land).
    pub field: ScalarField2D,
    /// Deep water absorption color.
    pub deep_color: ColorRgba,
    /// Shallow shoreline color.
    pub shallow_color: ColorRgba,
    /// Animated shoreline foam tint.
    pub foam_color: ColorRgba,
    /// UV scroll speed multiplier.
    pub wave_speed: f32,
    /// Wave pattern spatial scale.
    pub wave_scale: f32,
    /// Incrementing revision for GPU texture synchronization.
    #[serde(skip, default = "default_revision")]
    pub revision: u64,
}

impl WaterSurfaceDoc {
    /// Creates an empty dry water field sized to cover `(scene_w, scene_h)` at `cell_size` px.
    #[must_use]
    pub fn new_for_scene(scene_w: u32, scene_h: u32, cell_size: f32) -> Self {
        let cs = cell_size.max(8.0);
        let w = ((scene_w as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        let h = ((scene_h as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        Self {
            field: ScalarField2D::new(w, h, cs, 0.0),
            deep_color: ColorRgba::new(0.08, 0.24, 0.42, 0.92),
            shallow_color: ColorRgba::new(0.18, 0.48, 0.62, 0.80),
            foam_color: ColorRgba::new(0.84, 0.94, 0.98, 0.90),
            wave_speed: 1.0,
            wave_scale: 1.0,
            revision: 1,
        }
    }
}

/// Sculptable Marching Squares cavern surface (`CaveBrush`) with optional auto-generated LoS walls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaveSurfaceDoc {
    /// Scalar cavern field (`>= 0.5` is carved walkable cave interior).
    pub field: ScalarField2D,
    /// Carved cavern floor fill color.
    pub floor_color: ColorRgba,
    /// Organic cavern rock wall rim color.
    pub wall_color: ColorRgba,
    /// Whether Marching Squares contour segments automatically emit sight/light walls.
    pub auto_walls: bool,
    /// Incrementing revision for contour/wall synchronization.
    #[serde(skip, default = "default_revision")]
    pub revision: u64,
}

impl CaveSurfaceDoc {
    /// Creates an empty uncarved cave field covering `(scene_w, scene_h)`.
    #[must_use]
    pub fn new_for_scene(scene_w: u32, scene_h: u32, cell_size: f32) -> Self {
        let cs = cell_size.max(8.0);
        let w = ((scene_w as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        let h = ((scene_h as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        Self {
            field: ScalarField2D::new(w, h, cs, 0.0),
            floor_color: ColorRgba::new(0.20, 0.19, 0.22, 1.0),
            wall_color: ColorRgba::new(0.46, 0.40, 0.34, 1.0),
            auto_walls: true,
            revision: 1,
        }
    }
}

/// Non-exportable reference blueprint overlay (`TraceImage`) for tracing sketches & floorplans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceImageDoc {
    /// Whether the reference overlay is displayed in the editor viewport.
    pub visible: bool,
    /// Prevents accidental movement while tracing.
    pub locked: bool,
    /// Display opacity (`0.05..=1.0`).
    pub opacity: f32,
    /// Top-left world-space offset in pixels.
    pub offset: Vec2,
    /// Uniform display scale multiplier (`0.1..=4.0`).
    pub scale: f32,
    /// Display label or source filename.
    pub label: String,
    /// Optional embedded PNG/WebP image bytes.
    pub image_png: Option<Vec<u8>>,
}

impl Default for TraceImageDoc {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
            opacity: 0.42,
            offset: Vec2::ZERO,
            scale: 1.0,
            label: "Trace Blueprint".to_string(),
            image_png: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_splat_painting_normalizes_eight_slots_and_height_modulates() {
        let mut map = TerrainSplatMap::new(64, 48, BiomePreset::TemperateForest);
        assert!(map.paint_disc(
            Vec2::new(500.0, 400.0),
            Vec2::new(1000.0, 800.0),
            120.0,
            5,
            0.85,
        ));
        let center_base = (24 * 64 + 32) * 4;
        // Slot 5 lives in weights_b channel 1
        assert!(map.weights_b[center_base + 1] > 150);

        let blended = TerrainSplatMap::height_modulated_blend(
            [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [0.2, 0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            0.2,
        );
        // Slot 1 has much higher relief height so it dominates sharply over linear 50/50 blending
        assert!(blended[1] > 0.95);
        assert!((blended.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    }
}
