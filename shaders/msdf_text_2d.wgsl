// Clean-room WGSL Multi-Channel Signed Distance Field (MSDF) typography shader.
// WebGPU + WebGL2 downlevel compatible; renders razor-sharp scaled & curved cartographic labels.

struct MsdfTextUniform {
    view_proj: mat4x4<f32>,
    fill_color: vec4<f32>,
    outline_color: vec4<f32>,
    params: vec4<f32>, // x = px_range, y = outline_width, z = threshold (0.5), w = reserved
};

@group(0) @binding(0)
var<uniform> text_u: MsdfTextUniform;
@group(0) @binding(1)
var msdf_atlas: texture_2d<f32>;
@group(0) @binding(2)
var msdf_sampler: sampler;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = text_u.view_proj * vec4<f32>(in.position, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}

fn median3(r: f32, g: f32, b: f32) -> f32 {
    return max(min(r, g), min(max(r, g), b));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let sample_rgb = textureSample(msdf_atlas, msdf_sampler, in.uv).rgb;
    let sd = median3(sample_rgb.r, sample_rgb.g, sample_rgb.b) - text_u.params.z;
    let screen_px_dist = sd / max(fwidth(sd), 0.001);

    let fill_alpha = clamp(screen_px_dist + 0.5, 0.0, 1.0);
    let outline_w = max(text_u.params.y, 0.0);
    let outline_alpha = clamp(screen_px_dist + 0.5 + outline_w, 0.0, 1.0);

    if (outline_alpha <= 0.01) {
        discard;
    }

    let rgb = mix(text_u.outline_color.rgb, text_u.fill_color.rgb, fill_alpha);
    let a = mix(text_u.outline_color.a * outline_alpha, text_u.fill_color.a * fill_alpha, fill_alpha);
    return vec4<f32>(rgb, a);
}
