struct Params {
    last_update: f32,
    fade: f32,
    prev_last_update: f32,
    _pad: f32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var text: texture_2d<f32>;
@group(0) @binding(2) var accumulated: texture_2d<f32>;
@group(0) @binding(3) var repeat: sampler;
@group(0) @binding(4) var clamped: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn rgb2grey(v: vec3<f32>) -> f32 { return dot(v, vec3<f32>(0.21, 0.72, 0.04)); }

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let text_color = textureSampleLevel(text, repeat, in.uv, 0.0).rgb;
    let previous = textureSampleLevel(accumulated, clamped, in.uv, 0.0);
    let decay = max(0.0, clamp((p.last_update - p.prev_last_update) * p.fade, 0.0, 1.0) - previous.a);
    let color = max(previous.rgb - vec3<f32>(decay), text_color);
    return vec4<f32>(color, step(rgb2grey(color), rgb2grey(text_color)));
}
