//! Real `wgpu` GPU viewport pipeline embedded directly inside the `egui` canvas via
//! `egui_wgpu::CallbackTrait`.
//!
//! Renders two WebGPU + WebGL2-downlevel compatible WGSL passes directly onto the viewport:
//! 1. **8-Slot Height-Modulated Terrain Splatting** (`shaders/terrain_splat_2d.wgsl`)
//! 2. **Animated UV Water Surface & Shoreline Foam** (`shaders/water_animated_2d.wgsl`)

use core_render::{
    TERRAIN_SPLAT_2D_WGSL, TerrainSplatUniform, WATER_ANIMATED_2D_WGSL, WaterAnimatedUniform,
};
use eframe::{egui_wgpu, wgpu};

/// Persistent `wgpu` pipelines, uniform buffers, and dynamically updated splat/water textures
/// registered inside `egui_wgpu::CallbackResources`.
pub struct ViewportGpuResources {
    sampler: wgpu::Sampler,

    // Terrain 8-slot splatting pipeline
    terrain_pipeline: wgpu::RenderPipeline,
    terrain_bgl: wgpu::BindGroupLayout,
    terrain_uniform_buf: wgpu::Buffer,
    terrain_tex_a: wgpu::Texture,
    terrain_tex_b: wgpu::Texture,
    terrain_bind_group: wgpu::BindGroup,
    terrain_dims: (u32, u32),
    terrain_revision: u64,

    // Animated UV water pipeline
    water_pipeline: wgpu::RenderPipeline,
    water_bgl: wgpu::BindGroupLayout,
    water_uniform_buf: wgpu::Buffer,
    water_field_tex: wgpu::Texture,
    water_bind_group: wgpu::BindGroup,
    water_dims: (u32, u32),
    water_revision: u64,
}

impl ViewportGpuResources {
    /// Initializes both `wgpu` render pipelines and placeholder 2×2 textures (`< 5 ms`).
    #[must_use]
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cartocraft_linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        // --- 1. Terrain 8-slot height-modulated splat pipeline ---
        let terrain_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain_splat_2d_wgsl"),
            source: wgpu::ShaderSource::Wgsl(TERRAIN_SPLAT_2D_WGSL.into()),
        });
        let terrain_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain_splat_bgl"),
            entries: &[
                uniform_entry(0),
                texture_2d_entry(1),
                texture_2d_entry(2),
                sampler_entry(3),
            ],
        });
        let terrain_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain_splat_pl"),
            bind_group_layouts: &[Some(&terrain_bgl)],
            immediate_size: 0,
        });
        let terrain_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain_splat_pipeline"),
            layout: Some(&terrain_pl),
            vertex: wgpu::VertexState {
                module: &terrain_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &terrain_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let terrain_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain_uniform_buf"),
            size: std::mem::size_of::<TerrainSplatUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let terrain_tex_a = create_rgba8_texture(device, "terrain_weights_a", 2, 2);
        let terrain_tex_b = create_rgba8_texture(device, "terrain_weights_b", 2, 2);
        let terrain_bind_group = build_terrain_bind_group(
            device,
            &terrain_bgl,
            &terrain_uniform_buf,
            &terrain_tex_a,
            &terrain_tex_b,
            &sampler,
        );

        // --- 2. Animated UV Water pipeline ---
        let water_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water_animated_2d_wgsl"),
            source: wgpu::ShaderSource::Wgsl(WATER_ANIMATED_2D_WGSL.into()),
        });
        let water_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water_animated_bgl"),
            entries: &[uniform_entry(0), texture_2d_entry(1), sampler_entry(2)],
        });
        let water_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water_animated_pl"),
            bind_group_layouts: &[Some(&water_bgl)],
            immediate_size: 0,
        });
        let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water_animated_pipeline"),
            layout: Some(&water_pl),
            vertex: wgpu::VertexState {
                module: &water_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &water_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let water_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_uniform_buf"),
            size: std::mem::size_of::<WaterAnimatedUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let water_field_tex = create_rgba8_texture(device, "water_field_tex", 2, 2);
        let water_bind_group = build_water_bind_group(
            device,
            &water_bgl,
            &water_uniform_buf,
            &water_field_tex,
            &sampler,
        );

        Self {
            sampler,
            terrain_pipeline,
            terrain_bgl,
            terrain_uniform_buf,
            terrain_tex_a,
            terrain_tex_b,
            terrain_bind_group,
            terrain_dims: (2, 2),
            terrain_revision: 0,
            water_pipeline,
            water_bgl,
            water_uniform_buf,
            water_field_tex,
            water_bind_group,
            water_dims: (2, 2),
            water_revision: 0,
        }
    }
}

/// Optional terrain texture upload payload sent only when `revision` advances.
pub struct TerrainUploadPayload {
    /// Weight texture dimensions `(width, height)`.
    pub dims: (u32, u32),
    /// Monotonic revision counter.
    pub revision: u64,
    /// Packed RGBA8 weights for slots `0..4`.
    pub weights_a: Vec<u8>,
    /// Packed RGBA8 weights for slots `4..8`.
    pub weights_b: Vec<u8>,
}

/// Optional water field upload payload sent only when `revision` advances.
pub struct WaterUploadPayload {
    /// Field dimensions `(width, height)`.
    pub dims: (u32, u32),
    /// Monotonic revision counter.
    pub revision: u64,
    /// Scalar values expanded into RGBA8 (`r = value`) for WebGL2 downlevel compatibility.
    pub field_rgba: Vec<u8>,
}

/// Per-frame `egui_wgpu` paint callback executing CartoCraft's real GPU terrain & water passes.
pub struct ViewportGpuCallback {
    /// Whether to draw the 8-slot height-modulated terrain splatting pass.
    pub draw_terrain: bool,
    /// Terrain uniform buffer for this frame.
    pub terrain_uniform: TerrainSplatUniform,
    /// Optional updated terrain weight textures.
    pub terrain_upload: Option<TerrainUploadPayload>,
    /// Whether to draw the animated UV water shader pass.
    pub draw_water: bool,
    /// Water uniform buffer for this frame.
    pub water_uniform: WaterAnimatedUniform,
    /// Optional updated water scalar field texture.
    pub water_upload: Option<WaterUploadPayload>,
}

impl egui_wgpu::CallbackTrait for ViewportGpuCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = callback_resources.get_mut::<ViewportGpuResources>() else {
            return Vec::new();
        };

        if self.draw_terrain {
            queue.write_buffer(
                &res.terrain_uniform_buf,
                0,
                bytemuck::bytes_of(&self.terrain_uniform),
            );
            if let Some(up) = &self.terrain_upload
                && (up.revision != res.terrain_revision || up.dims != res.terrain_dims)
            {
                let (w, h) = (up.dims.0.max(1), up.dims.1.max(1));
                if up.dims != res.terrain_dims {
                    res.terrain_tex_a = create_rgba8_texture(device, "terrain_weights_a", w, h);
                    res.terrain_tex_b = create_rgba8_texture(device, "terrain_weights_b", w, h);
                    res.terrain_bind_group = build_terrain_bind_group(
                        device,
                        &res.terrain_bgl,
                        &res.terrain_uniform_buf,
                        &res.terrain_tex_a,
                        &res.terrain_tex_b,
                        &res.sampler,
                    );
                    res.terrain_dims = (w, h);
                }
                let expected = (w as usize) * (h as usize) * 4;
                if up.weights_a.len() == expected && up.weights_b.len() == expected {
                    upload_rgba8(queue, &res.terrain_tex_a, w, h, &up.weights_a);
                    upload_rgba8(queue, &res.terrain_tex_b, w, h, &up.weights_b);
                    res.terrain_revision = up.revision;
                }
            }
        }

        if self.draw_water {
            queue.write_buffer(
                &res.water_uniform_buf,
                0,
                bytemuck::bytes_of(&self.water_uniform),
            );
            if let Some(up) = &self.water_upload
                && (up.revision != res.water_revision || up.dims != res.water_dims)
            {
                let (w, h) = (up.dims.0.max(1), up.dims.1.max(1));
                if up.dims != res.water_dims {
                    res.water_field_tex = create_rgba8_texture(device, "water_field_tex", w, h);
                    res.water_bind_group = build_water_bind_group(
                        device,
                        &res.water_bgl,
                        &res.water_uniform_buf,
                        &res.water_field_tex,
                        &res.sampler,
                    );
                    res.water_dims = (w, h);
                }
                let expected = (w as usize) * (h as usize) * 4;
                if up.field_rgba.len() == expected {
                    upload_rgba8(queue, &res.water_field_tex, w, h, &up.field_rgba);
                    res.water_revision = up.revision;
                }
            }
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<ViewportGpuResources>() else {
            return;
        };

        if self.draw_terrain {
            render_pass.set_pipeline(&res.terrain_pipeline);
            render_pass.set_bind_group(0, &res.terrain_bind_group, &[]);
            render_pass.draw(0..6, 0..1);
        }

        if self.draw_water {
            render_pass.set_pipeline(&res.water_pipeline);
            render_pass.set_bind_group(0, &res.water_bind_group, &[]);
            render_pass.draw(0..6, 0..1);
        }
    }
}

/// Registers [`ViewportGpuResources`] on `eframe`'s `wgpu` render state during startup.
pub fn init_viewport_gpu_resources(cc: &eframe::CreationContext<'_>) -> bool {
    let Some(render_state) = &cc.wgpu_render_state else {
        return false;
    };
    let resources = ViewportGpuResources::new(&render_state.device, render_state.target_format);
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(resources);
    true
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_2d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn create_rgba8_texture(device: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn upload_rgba8(queue: &wgpu::Queue, tex: &wgpu::Texture, w: u32, h: u32, data: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 4),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

fn build_terrain_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    tex_a: &wgpu::Texture,
    tex_b: &wgpu::Texture,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let view_a = tex_a.create_view(&wgpu::TextureViewDescriptor::default());
    let view_b = tex_b.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain_splat_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view_a),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&view_b),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn build_water_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    field_tex: &wgpu::Texture,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let view = field_tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("water_animated_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
