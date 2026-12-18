struct Params {
    step: vec2<f32>,
    offset: vec2<f32>,
    scale: vec2<f32>,
    _pad: vec2<f32>,
    weights: array<vec4<f32>, 2>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var level1: texture_2d<f32>;
@group(0) @binding(2) var level2: texture_2d<f32>;
@group(0) @binding(3) var level3: texture_2d<f32>;
@group(0) @binding(4) var level4: texture_2d<f32>;
@group(0) @binding(5) var level5: texture_2d<f32>;
@group(0) @binding(6) var level6: texture_2d<f32>;
@group(0) @binding(7) var linear: sampler;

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

fn level(texture: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(texture, linear, uv, 0.0);
}

@fragment
fn copy(in: Varyings) -> @location(0) vec4<f32> {
    return level(level1, in.uv);
}

@fragment
fn blur(in: Varyings) -> @location(0) vec4<f32> {
    let s = p.step;
    return (level(level1, in.uv + vec2<f32>(s.x, s.y * 0.36))
        + level(level1, in.uv + vec2<f32>(s.x * 0.36, -s.y))
        + level(level1, in.uv + vec2<f32>(-s.x * 0.36, s.y))
        + level(level1, in.uv + vec2<f32>(-s.x, -s.y * 0.36))) * 0.25;
}

@fragment
fn combine(in: Varyings) -> @location(0) vec4<f32> {
    let uv = p.offset + in.uv * p.scale;
    let a = p.weights[0];
    let b = p.weights[1];
    return level(level1, uv) * a.x + level(level2, uv) * a.y + level(level3, uv) * a.z
        + level(level4, uv) * a.w + level(level5, uv) * b.x + level(level6, uv) * b.y;
}
