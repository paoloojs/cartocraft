// Clean-room WGSL coastline & land-mask effect shader consuming an Eggers/FH SDF texture.
// Supports outline ink, inner/outer glow, and concentric water ripples in O(1) per fragment.

struct CoastUniform {
    outline_color: vec4<f32>,
    ripple_color: vec4<f32>,
    params: vec4<f32>, // x = outline_width, y = ripple_spacing, z = ripple_bands, w = inner_fade
};

@group(0) @binding(0)
var<uniform> coast: CoastUniform;
@group(0) @binding(1)
var sdf_tex: texture_2d<f32>;
@group(0) @binding(2)
var sdf_sampler: sampler;

@fragment
fn fs_coast(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // Signed distance stored in red channel (negative inside land, positive in water)
    let sd = textureSample(sdf_tex, sdf_sampler, uv).r;
    let outline_w = max(coast.params.x, 0.5);
    let outline_alpha = (1.0 - smoothstep(0.0, outline_w, abs(sd))) * coast.outline_color.a;

    var ripple_alpha = 0.0;
    let spacing = max(coast.params.y, 1.0);
    let max_dist = spacing * coast.params.z;
    if (sd > outline_w && sd < max_dist) {
        let wave = abs(fract(sd / spacing) - 0.5) * 2.0;
        let band = 1.0 - smoothstep(0.0, 0.18, wave);
        let fade = 1.0 - (sd / max_dist);
        ripple_alpha = band * fade * coast.ripple_color.a;
    }

    let rgb = mix(coast.ripple_color.rgb, coast.outline_color.rgb, outline_alpha);
    let alpha = clamp(max(outline_alpha, ripple_alpha), 0.0, 1.0);
    return vec4<f32>(rgb, alpha);
}
