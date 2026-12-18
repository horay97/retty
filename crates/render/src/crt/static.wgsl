struct Params {
    curvature: f32,
    rgb_shift: f32,
    frame_shininess: f32,
    frame_size: f32,
    brightness: f32,
    bloom: f32,
    _pad: vec2<f32>,
}

override RGB_SHIFT: bool = true;
override BLOOM: bool = true;
override SHINE: bool = true;
override CURVATURE: bool = true;
override GRAIN: bool = true;

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var bloom_source: texture_2d<f32>;
@group(0) @binding(3) var repeat: sampler;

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

fn min2(v: vec2<f32>) -> f32 { return min(v.x, v.y); }
fn max2(v: vec2<f32>) -> f32 { return max(v.x, v.y); }
fn rand2(v: vec2<f32>) -> f32 { return fract(sin(dot(v, vec2<f32>(12.9898, 78.233))) * 43758.5453); }

fn distort(coords: vec2<f32>) -> vec2<f32> {
    let padded = coords * (vec2<f32>(1.0) + p.frame_size * 2.0) - p.frame_size;
    let cc = padded - vec2<f32>(0.5);
    let dist = dot(cc, cc) * p.curvature;
    return padded + cc * (1.0 + dist) * dist;
}

fn sample(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, repeat, uv, 0.0).rgb;
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    var shown = 1.0;
    var reflection = 0.0;
    var screen = 1.0;
    var coords = in.uv;
    if CURVATURE {
        let curved = distort(in.uv);
        let inside = step(vec2<f32>(0.0), curved) - step(vec2<f32>(1.0), curved);
        shown = max2(inside);
        screen = min2(inside);
        reflection = shown - screen;
        coords = curved * (-1.0 + 2.0 * step(vec2<f32>(0.0), curved) - 2.0 * step(vec2<f32>(1.0), curved));
    }

    var color = sample(coords);
    if RGB_SHIFT {
        let displacement = vec2<f32>(p.rgb_shift, 0.0);
        let right = sample(coords + displacement);
        let left = sample(coords - displacement);
        color = vec3<f32>(
            left.r * 0.10 + right.r * 0.30 + color.r * 0.60,
            left.g * 0.20 + right.g * 0.20 + color.g * 0.60,
            left.b * 0.30 + right.b * 0.10 + color.b * 0.60,
        );
    }

    var result = color * shown;
    var bloom_color = color;
    var bloom_alpha = 0.0;
    if BLOOM || SHINE {
        let full = textureSampleLevel(bloom_source, repeat, coords, 0.0);
        bloom_color = full.rgb;
        bloom_alpha = full.a;
    }
    if BLOOM {
        result += clamp(bloom_color * screen * p.bloom * bloom_alpha, vec3<f32>(0.0), vec3<f32>(0.5));
        result /= 1.0 + max(p.bloom, 0.0);
    }
    if SHINE {
        let reflected = mix(bloom_color * bloom_alpha * 2.0, result, p.frame_shininess * 0.5);
        result = mix(result, reflected, reflection);
    }

    result *= p.brightness;
    if GRAIN {
        result += (rand2(in.uv) - 0.5) * 0.025;
    }
    return vec4<f32>(clamp(result, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
