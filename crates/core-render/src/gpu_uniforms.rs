//! 16-byte-aligned GPU uniform buffer structs matching `shaders/terrain_splat_2d.wgsl`
//! and `shaders/water_animated_2d.wgsl` (WebGPU + WebGL2 downlevel compatible).

use crate::camera::Camera2D;
use bytemuck::{Pod, Zeroable};
use core_schema::{TERRAIN_SLOT_COUNT, TerrainSplatMap, WaterSurfaceDoc};
use glam::Vec2;

/// Uniform buffer payload for `shaders/terrain_splat_2d.wgsl` (8-slot height-modulated splatting).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct TerrainSplatUniform {
    /// Column-major orthographic view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// Scene world rect `[min_x, min_y, width, height]`.
    pub scene_rect: [f32; 4],
    /// Primary albedo colors for all 8 terrain slots.
    pub base_colors: [[f32; 4]; TERRAIN_SLOT_COUNT],
    /// Secondary crevice/micro-relief colors for all 8 terrain slots.
    pub secondary_colors: [[f32; 4]; TERRAIN_SLOT_COUNT],
    /// Per-slot parameters `[height_freq, height_contrast, 0.0, 0.0]`.
    pub slot_params: [[f32; 4]; TERRAIN_SLOT_COUNT],
}

impl TerrainSplatUniform {
    /// Builds a GPU-ready [`TerrainSplatUniform`] from camera, viewport size, scene size, and splat map.
    #[must_use]
    pub fn from_scene(
        camera: &Camera2D,
        viewport_size: Vec2,
        scene_size: Vec2,
        splat: &TerrainSplatMap,
    ) -> Self {
        let mut base_colors = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];
        let mut secondary_colors = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];
        let mut slot_params = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];

        for i in 0..TERRAIN_SLOT_COUNT {
            let s = &splat.slots[i];
            base_colors[i] = s.base_color.to_array();
            secondary_colors[i] = s.secondary_color.to_array();
            slot_params[i] = [s.height_freq, s.height_contrast, 0.0, 0.0];
        }

        Self {
            view_proj: camera.view_proj_matrix(viewport_size).to_cols_array_2d(),
            scene_rect: [0.0, 0.0, scene_size.x.max(1.0), scene_size.y.max(1.0)],
            base_colors,
            secondary_colors,
            slot_params,
        }
    }
}

/// Uniform buffer payload for `shaders/water_animated_2d.wgsl` (animated UV water & foam).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct WaterAnimatedUniform {
    /// Column-major orthographic view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// Scene world rect `[min_x, min_y, width, height]`.
    pub scene_rect: [f32; 4],
    /// Deep water RGBA tint.
    pub deep_color: [f32; 4],
    /// Shallow water RGBA tint.
    pub shallow_color: [f32; 4],
    /// Shoreline foam RGBA tint.
    pub foam_color: [f32; 4],
    /// `[time_sec, wave_speed, wave_scale, iso_threshold]`.
    pub anim_params: [f32; 4],
}

impl WaterAnimatedUniform {
    /// Builds a GPU-ready [`WaterAnimatedUniform`] for the current animation timestamp `time_sec`.
    #[must_use]
    pub fn from_scene(
        camera: &Camera2D,
        viewport_size: Vec2,
        water: &WaterSurfaceDoc,
        time_sec: f32,
    ) -> Self {
        let world_w = (water.field.width.saturating_sub(1) as f32) * water.field.cell_size;
        let world_h = (water.field.height.saturating_sub(1) as f32) * water.field.cell_size;
        Self {
            view_proj: camera.view_proj_matrix(viewport_size).to_cols_array_2d(),
            scene_rect: [0.0, 0.0, world_w.max(1.0), world_h.max(1.0)],
            deep_color: water.deep_color.to_array(),
            shallow_color: water.shallow_color.to_array(),
            foam_color: water.foam_color.to_array(),
            anim_params: [time_sec, water.wave_speed, water.wave_scale, 0.5],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn gpu_uniforms_respect_webgl2_16_byte_alignment() {
        assert_eq!(size_of::<TerrainSplatUniform>() % 16, 0);
        assert_eq!(size_of::<WaterAnimatedUniform>() % 16, 0);
    }
}
