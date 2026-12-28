// Clean-room WGSL 8-slot height-modulated terrain splatting shader for CartoCraft.
// WebGPU + WebGL2 downlevel compatible (uniforms + 2x RGBA8 weight textures only).

struct TerrainUniform {
    view_proj: mat4x4<f32>,
    scene_rect: vec4<f32>, // xy = min (0,0), zw = scene size (width, height)
    base_colors: array<vec4<f32>, 8>,
    secondary_colors: array<vec4<f32>, 8>,
    slot_params: array<vec4<f32>, 8>, // x = height_freq, y = height_contrast, zw = reserved
};

@group(0) @binding(0)
var<uniform> terrain: TerrainUniform;
@group(0) @binding(1)
var weights_a_tex: texture_2d<f32>;
@group(0) @binding(2)
var weights_b_tex: texture_2d<f32>;
@group(0) @binding(3)
var splat_sampler: sampler;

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
    let world = terrain.scene_rect.xy + uv * terrain.scene_rect.zw;
    var out: VertOut;
    out.clip_pos = terrain.view_proj * vec4<f32>(world, 0.0, 1.0);
    out.uv = uv;
    out.world_pos = world;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let p3_dot = dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3_dot);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm2(p: vec2<f32>) -> f32 {
    return value_noise(p) * 0.65 + value_noise(p * 2.13 + vec2<f32>(17.4, 9.2)) * 0.35;
}

@fragment
fn fs_main(in: VertOut) -> @location(0) vec4<f32> {
    let wa = textureSample(weights_a_tex, splat_sampler, in.uv);
    let wb = textureSample(weights_b_tex, splat_sampler, in.uv);

    var weights = array<f32, 8>(
        wa.r, wa.g, wa.b, wa.a,
        wb.r, wb.g, wb.b, wb.a
    );

    var heights: array<f32, 8>;
    var slot_rgb: array<vec3<f32>, 8>;
    var max_h = -10.0;

    for (var i = 0; i < 8; i = i + 1) {
        let freq = max(terrain.slot_params[i].x, 0.01);
        let contrast = clamp(terrain.slot_params[i].y, 0.05, 0.9);
        let seed_offset = vec2<f32>(f32(i) * 37.1, f32(i) * 19.7);
        let h = fbm2(in.world_pos * freq + seed_offset);
        heights[i] = h * contrast;
        slot_rgb[i] = mix(
            terrain.secondary_colors[i].rgb,
            terrain.base_colors[i].rgb,
            clamp(h * 1.15, 0.0, 1.0)
        );
        if (weights[i] > 0.002) {
            max_h = max(max_h, weights[i] + heights[i]);
        }
    }

    let blend_depth = 0.16;
    let cut = max_h - blend_depth;
    var accum_rgb = vec3<f32>(0.0, 0.0, 0.0);
    var accum_w = 0.0;

    for (var i = 0; i < 8; i = i + 1) {
        if (weights[i] > 0.002) {
            let b = max(weights[i] + heights[i] - cut, 0.0);
            accum_rgb = accum_rgb + slot_rgb[i] * b;
            accum_w = accum_w + b;
        }
    }

    let final_rgb = select(terrain.base_colors[0].rgb, accum_rgb / max(accum_w, 0.0001), accum_w > 0.0001);
    return vec4<f32>(final_rgb, 1.0);
}
