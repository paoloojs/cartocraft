// Clean-room WGSL 2D radial illumination & shadow-polygon shader.
// Designed for WebGPU and WebGL2 downlevel parity.

struct LightUniform {
    origin_and_radii: vec4<f32>, // xy = light origin, z = bright_radius, w = dim_radius
    color_intensity: vec4<f32>,  // rgb = color, a = intensity
};

@group(1) @binding(0)
var<uniform> light: LightUniform;

struct LightVertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
};

@fragment
fn fs_light(in: LightVertOut) -> @location(0) vec4<f32> {
    let dist = distance(in.world_pos, light.origin_and_radii.xy);
    let bright = max(light.origin_and_radii.z, 1.0);
    let dim = max(light.origin_and_radii.w, bright + 1.0);
    let falloff = 1.0 - smoothstep(bright * 0.35, dim, dist);
    let energy = falloff * falloff * light.color_intensity.a;
    return vec4<f32>(light.color_intensity.rgb * energy, energy);
}
