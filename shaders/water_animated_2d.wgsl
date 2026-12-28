// Clean-room WGSL animated UV water surface shader driven by Marching Squares scalar field.
// WebGPU + WebGL2 downlevel compatible (dual-scrolling wave UVs, depth absorption, shoreline foam).

struct WaterUniform {
    view_proj: mat4x4<f32>,
    scene_rect: vec4<f32>,    // xy = min, zw = size
    deep_color: vec4<f32>,    // rgba
    shallow_color: vec4<f32>, // rgba
    foam_color: vec4<f32>,    // rgba
    anim_params: vec4<f32>,   // x = time_sec, y = wave_speed, z = wave_scale, w = threshold (0.5)
};

@group(0) @binding(0)
var<uniform> water: WaterUniform;
@group(0) @binding(1)
var field_tex: texture_2d<f32>;
@group(0) @binding(2)
var field_sampler: sampler;

struct VertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_pos: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let uv = corners[vid];
    let world = water.scene_rect.xy + uv * water.scene_rect.zw;
    var out: VertOut;
    out.clip_pos = water.view_proj * vec4<f32>(world, 0.0, 1.0);
    out.uv = uv;
    out.world_pos = world;
    return out;
}

@fragment
fn fs_main(in: VertOut) -> @location(0) vec4<f32> {
    let field_val = textureSample(field_tex, field_sampler, in.uv).r;
    let threshold = water.anim_params.w;

    // Smooth shoreline edge clipping around the Marching Squares iso-contour
    let edge_alpha = smoothstep(threshold - 0.04, threshold + 0.03, field_val);
    if (edge_alpha < 0.01) {
        discard;
    }

    let depth = clamp((field_val - threshold) / max(1.0 - threshold, 0.01), 0.0, 1.0);
    let t = water.anim_params.x * water.anim_params.y;
    let scale = max(water.anim_params.z, 0.25) * 0.035;

    // Dual-scrolling animated UV caustics & surface ripples
    let p1 = in.world_pos * scale + vec2<f32>(t * 0.55, t * 0.32);
    let p2 = in.world_pos * (scale * 1.45) + vec2<f32>(-t * 0.41, t * 0.63);
    let wave1 = sin(p1.x * 2.3 + cos(p1.y * 1.9)) * 0.5 + 0.5;
    let wave2 = cos(p2.y * 2.1 + sin(p2.x * 2.7)) * 0.5 + 0.5;
    let caustic = smoothstep(0.62, 0.96, wave1 * wave2);

    // Depth-modulated shallow -> deep absorption
    var rgb = mix(water.shallow_color.rgb, water.deep_color.rgb, smoothstep(0.0, 0.85, depth));
    rgb = rgb + vec3<f32>(0.18, 0.28, 0.34) * caustic * (0.45 + 0.55 * (1.0 - depth));

    // Animated shoreline foam band along the water contour
    let foam_wave = sin(depth * 24.0 - t * 3.2 + wave1 * 2.5) * 0.5 + 0.5;
    let shore_mask = 1.0 - smoothstep(0.0, 0.22, depth);
    let foam_strength = shore_mask * (0.45 + 0.55 * foam_wave) * water.foam_color.a;
    rgb = mix(rgb, water.foam_color.rgb, clamp(foam_strength, 0.0, 0.9));

    let base_alpha = mix(water.shallow_color.a, water.deep_color.a, depth);
    return vec4<f32>(rgb, edge_alpha * base_alpha);
}
