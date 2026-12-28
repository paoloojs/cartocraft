//! Native offscreen `wgpu` surface tile backend for [`core_render::TiledExportRenderer`].
//!
//! Renders 8-slot height-modulated terrain splatting (`shaders/terrain_splat_2d.wgsl`)
//! and animated UV water (`shaders/water_animated_2d.wgsl`) into a single bounded
//! `Rgba8Unorm` tile texture (`<= 2176×2176` px) and reusable readback staging buffer
//! so 16K+ exports never allocate a full-resolution GPU framebuffer.

mod pipelines;

use core_render::tiled_export::raster_scene::blend_over_rgba;
use core_render::{
    SoftwareSurfaceBackend, SurfaceTileBackend, TERRAIN_SPLAT_2D_WGSL, TerrainSplatUniform,
    TileRenderTarget, WATER_ANIMATED_2D_WGSL, WaterAnimatedUniform,
};
use core_schema::{TERRAIN_SLOT_COUNT, TerrainSplatMap, WaterSurfaceDoc};
use eframe::wgpu;
use pipelines::{
    build_pipeline, build_terrain_bg, build_water_bg, sampler_entry, texture_entry,
    tile_ortho_matrix, uniform_entry, upload_rgba8_tex,
};

/// Offscreen `wgpu` tile surface backend reusing one bounded tile render target + readback buffer.
pub struct WgpuTileSurfaceBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sampler: wgpu::Sampler,
    terrain_pipeline: wgpu::RenderPipeline,
    terrain_bgl: wgpu::BindGroupLayout,
    terrain_uniform_buf: wgpu::Buffer,
    water_pipeline: wgpu::RenderPipeline,
    water_bgl: wgpu::BindGroupLayout,
    water_uniform_buf: wgpu::Buffer,
    target_dims: (u32, u32),
    target_tex: Option<wgpu::Texture>,
    staging_buf: Option<wgpu::Buffer>,
    padded_bytes_per_row: u32,
    terrain_tex: Option<(u64, wgpu::BindGroup)>,
    water_tex: Option<(u64, wgpu::BindGroup)>,
    fallback: SoftwareSurfaceBackend,
}

impl WgpuTileSurfaceBackend {
    /// Creates an offscreen `wgpu` tile renderer bound to `device` and `queue`.
    #[must_use]
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("export_tile_linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let terrain_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("export_terrain_wgsl"),
            source: wgpu::ShaderSource::Wgsl(TERRAIN_SPLAT_2D_WGSL.into()),
        });
        let terrain_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("export_terrain_bgl"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                texture_entry(2),
                sampler_entry(3),
            ],
        });
        let terrain_pipeline =
            build_pipeline(&device, "export_terrain_pl", &terrain_bgl, &terrain_shader);
        let terrain_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("export_terrain_ubo"),
            size: std::mem::size_of::<TerrainSplatUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let water_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("export_water_wgsl"),
            source: wgpu::ShaderSource::Wgsl(WATER_ANIMATED_2D_WGSL.into()),
        });
        let water_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("export_water_bgl"),
            entries: &[uniform_entry(0), texture_entry(1), sampler_entry(2)],
        });
        let water_pipeline = build_pipeline(&device, "export_water_pl", &water_bgl, &water_shader);
        let water_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("export_water_ubo"),
            size: std::mem::size_of::<WaterAnimatedUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            device,
            queue,
            sampler,
            terrain_pipeline,
            terrain_bgl,
            terrain_uniform_buf,
            water_pipeline,
            water_bgl,
            water_uniform_buf,
            target_dims: (0, 0),
            target_tex: None,
            staging_buf: None,
            padded_bytes_per_row: 0,
            terrain_tex: None,
            water_tex: None,
            fallback: SoftwareSurfaceBackend,
        }
    }

    fn ensure_target(&mut self, w: u32, h: u32) {
        if self.target_dims == (w, h) && self.target_tex.is_some() && self.staging_buf.is_some() {
            return;
        }
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = (w * 4).div_ceil(align) * align;

        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("export_offscreen_tile"),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("export_tile_readback"),
            size: u64::from(padded) * u64::from(h.max(1)),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        self.target_dims = (w, h);
        self.target_tex = Some(tex);
        self.staging_buf = Some(staging);
        self.padded_bytes_per_row = padded;
    }

    fn run_pass_and_composite(
        &mut self,
        w: u32,
        h: u32,
        is_terrain: bool,
        opacity: f32,
        tile_rgba: &mut [u8],
    ) -> bool {
        self.ensure_target(w, h);
        let (Some(tex), Some(staging)) = (&self.target_tex, &self.staging_buf) else {
            return false;
        };
        let bg = if is_terrain {
            self.terrain_tex.as_ref().map(|(_, g)| g)
        } else {
            self.water_tex.as_ref().map(|(_, g)| g)
        };
        let Some(bind_group) = bg else {
            return false;
        };
        let pipeline = if is_terrain {
            &self.terrain_pipeline
        } else {
            &self.water_pipeline
        };

        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("export_tile_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("export_tile_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..6, 0..1);
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let Ok(Ok(())) = rx.recv() else {
            return false;
        };

        {
            let Ok(mapped) = slice.get_mapped_range() else {
                staging.unmap();
                return false;
            };
            let stride = self.padded_bytes_per_row as usize;
            for py in 0..h as usize {
                let row_src = &mapped[py * stride..py * stride + (w as usize) * 4];
                let row_dst_base = py * (w as usize) * 4;
                for px in 0..w as usize {
                    let s = px * 4;
                    let d = row_dst_base + s;
                    if d + 3 < tile_rgba.len() {
                        let src = [
                            f32::from(row_src[s]) / 255.0,
                            f32::from(row_src[s + 1]) / 255.0,
                            f32::from(row_src[s + 2]) / 255.0,
                            (f32::from(row_src[s + 3]) / 255.0) * opacity,
                        ];
                        blend_over_rgba(&mut tile_rgba[d..d + 4], src);
                    }
                }
            }
        }
        staging.unmap();
        true
    }
}

impl SurfaceTileBackend for WgpuTileSurfaceBackend {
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
        let max_dim = self.device.limits().max_texture_dimension_2d;
        if target.render_rect.2 > max_dim || target.render_rect.3 > max_dim {
            self.fallback
                .render_terrain_tile(splat, target, opacity, tile_rgba);
            return;
        }

        if self
            .terrain_tex
            .as_ref()
            .is_none_or(|(r, _)| *r != splat.revision)
        {
            let (tw, th) = (splat.width as u32, splat.height as u32);
            let tex_a = upload_rgba8_tex(
                &self.device,
                &self.queue,
                "exp_ta",
                tw,
                th,
                &splat.weights_a,
            );
            let tex_b = upload_rgba8_tex(
                &self.device,
                &self.queue,
                "exp_tb",
                tw,
                th,
                &splat.weights_b,
            );
            let bg = build_terrain_bg(
                &self.device,
                &self.terrain_bgl,
                &self.terrain_uniform_buf,
                &tex_a,
                &tex_b,
                &self.sampler,
            );
            self.terrain_tex = Some((splat.revision, bg));
        }

        let mut base_colors = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];
        let mut secondary_colors = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];
        let mut slot_params = [[0.0f32; 4]; TERRAIN_SLOT_COUNT];
        for i in 0..TERRAIN_SLOT_COUNT {
            let s = &splat.slots[i];
            base_colors[i] = s.base_color.to_array();
            secondary_colors[i] = s.secondary_color.to_array();
            slot_params[i] = [s.height_freq, s.height_contrast, 0.0, 0.0];
        }
        let ubo = TerrainSplatUniform {
            view_proj: tile_ortho_matrix(target).to_cols_array_2d(),
            scene_rect: [
                0.0,
                0.0,
                target.scene_dims.0.max(1) as f32,
                target.scene_dims.1.max(1) as f32,
            ],
            base_colors,
            secondary_colors,
            slot_params,
        };
        self.queue
            .write_buffer(&self.terrain_uniform_buf, 0, bytemuck::bytes_of(&ubo));

        if !self.run_pass_and_composite(
            target.render_rect.2,
            target.render_rect.3,
            true,
            alpha,
            tile_rgba,
        ) {
            self.fallback
                .render_terrain_tile(splat, target, opacity, tile_rgba);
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
        let max_dim = self.device.limits().max_texture_dimension_2d;
        if target.render_rect.2 > max_dim || target.render_rect.3 > max_dim {
            self.fallback
                .render_water_tile(water, target, opacity, tile_rgba);
            return;
        }

        if self
            .water_tex
            .as_ref()
            .is_none_or(|(r, _)| *r != water.revision)
        {
            let (fw, fh) = (water.field.width as u32, water.field.height as u32);
            let r8 = water.field.to_r8_bytes();
            let mut rgba = Vec::with_capacity(r8.len() * 4);
            for b in r8 {
                rgba.extend_from_slice(&[b, b, b, 255]);
            }
            let tex = upload_rgba8_tex(&self.device, &self.queue, "exp_water", fw, fh, &rgba);
            let bg = build_water_bg(
                &self.device,
                &self.water_bgl,
                &self.water_uniform_buf,
                &tex,
                &self.sampler,
            );
            self.water_tex = Some((water.revision, bg));
        }

        let world_w = (water.field.width.saturating_sub(1) as f32) * water.field.cell_size;
        let world_h = (water.field.height.saturating_sub(1) as f32) * water.field.cell_size;
        let ubo = WaterAnimatedUniform {
            view_proj: tile_ortho_matrix(target).to_cols_array_2d(),
            scene_rect: [0.0, 0.0, world_w.max(1.0), world_h.max(1.0)],
            deep_color: water.deep_color.to_array(),
            shallow_color: water.shallow_color.to_array(),
            foam_color: water.foam_color.to_array(),
            anim_params: [
                target.water_time_sec,
                water.wave_speed,
                water.wave_scale,
                0.5,
            ],
        };
        self.queue
            .write_buffer(&self.water_uniform_buf, 0, bytemuck::bytes_of(&ubo));

        if !self.run_pass_and_composite(
            target.render_rect.2,
            target.render_rect.3,
            false,
            alpha,
            tile_rgba,
        ) {
            self.fallback
                .render_water_tile(water, target, opacity, tile_rgba);
        }
    }
}
