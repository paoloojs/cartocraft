//! Real `wgpu` viewport callback setup (8-slot terrain splatting + animated UV water).

use super::super::CartoCraftApp;
use crate::wgpu_viewport::{TerrainUploadPayload, ViewportGpuCallback, WaterUploadPayload};
use core_render::{Camera2D, TerrainSplatUniform, WaterAnimatedUniform};
use egui::Rect;
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn paint_gpu_viewport_pass(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        camera: &Camera2D,
        vp_size: Vec2,
        time_sec: f32,
    ) {
        if !self.gpu_pipeline_ready {
            return;
        }
        let scene_sz = Vec2::new(
            self.scene.dimensions.0 as f32,
            self.scene.dimensions.1 as f32,
        );
        let (draw_terrain, terrain_uniform, terrain_upload) =
            if let Some(splat) = &self.scene.terrain {
                let u = TerrainSplatUniform::from_scene(camera, vp_size, scene_sz, splat);
                let upload = if splat.revision != self.last_uploaded_terrain_rev {
                    self.last_uploaded_terrain_rev = splat.revision;
                    Some(TerrainUploadPayload {
                        dims: (splat.width as u32, splat.height as u32),
                        revision: splat.revision,
                        weights_a: splat.weights_a.clone(),
                        weights_b: splat.weights_b.clone(),
                    })
                } else {
                    None
                };
                (true, u, upload)
            } else {
                (false, bytemuck::Zeroable::zeroed(), None)
            };

        let (draw_water, water_uniform, water_upload) = if let Some(water) = &self.scene.water {
            let has_water = water.field.values.iter().any(|&v| v >= 0.45);
            let u = WaterAnimatedUniform::from_scene(camera, vp_size, water, time_sec);
            let upload = if water.revision != self.last_uploaded_water_rev {
                self.last_uploaded_water_rev = water.revision;
                let r8 = water.field.to_r8_bytes();
                let mut field_rgba = Vec::with_capacity(r8.len() * 4);
                for v in r8 {
                    field_rgba.extend_from_slice(&[v, 0, 0, 255]);
                }
                Some(WaterUploadPayload {
                    dims: (water.field.width as u32, water.field.height as u32),
                    revision: water.revision,
                    field_rgba,
                })
            } else {
                None
            };
            (has_water, u, upload)
        } else {
            (false, bytemuck::Zeroable::zeroed(), None)
        };

        if draw_terrain || draw_water {
            let cb = eframe::egui_wgpu::Callback::new_paint_callback(
                rect,
                ViewportGpuCallback {
                    draw_terrain,
                    terrain_uniform,
                    terrain_upload,
                    draw_water,
                    water_uniform,
                    water_upload,
                },
            );
            painter.add(cb);
        }
    }
}
