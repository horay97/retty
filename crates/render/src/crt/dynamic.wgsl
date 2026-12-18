struct Params {
    font_color: vec4<f32>,
    background_color: vec4<f32>,
    frame_color: vec4<f32>,
    virtual_resolution: vec2<f32>,
    jitter_displacement: vec2<f32>,
    scale_noise_size: vec2<f32>,
    viewport_size: vec2<f32>,
    time: f32,
    rasterization_intensity: f32,
    burn_in_last_update: f32,
    burn_in_time: f32,
    static_noise: f32,
    screen_curvature: f32,
    glowing_line: f32,
    chroma_color: f32,
    jitter: f32,
    horizontal_sync: f32,
    horizontal_sync_strength: f32,
    flickering: f32,
    frame_shininess: f32,
    frame_size: f32,
    bloom: f32,
    screen_radius: f32,
    ambient_light: f32,
    opacity: f32,
    _pad: vec2<f32>,
}

override RASTER: u32 = 0u;
override BURN_IN: bool = true;
override FRAME: bool = true;
override CHROMA: bool = true;

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var screen_buffer: texture_2d<f32>;
@group(0) @binding(2) var burn_in_source: texture_2d<f32>;
@group(0) @binding(3) var noise_source: texture_2d<f32>;
@group(0) @binding(4) var clamped: sampler;
@group(0) @binding(5) var repeat: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) brightness: f32,
    @location(2) distortion_scale: f32,
    @location(3) distortion_freq: f32,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;

    let coords = vec2<f32>(fract(p.time / 2.048), fract(p.time / 1048.576));
    let noise = textureSampleLevel(noise_source, repeat, coords, 0.0);
    out.brightness = 1.0 + (noise.g - 0.5) * p.flickering;
    let random = p.horizontal_sync_strength - noise.r;
    out.distortion_scale = step(0.0, random) * random * p.horizontal_sync_strength * p.horizontal_sync;
    out.distortion_freq = mix(4.0, 40.0, noise.g) * step(0.0, p.horizontal_sync);
    return out;
}

fn min2(v: vec2<f32>) -> f32 { return min(v.x, v.y); }
fn prod2(v: vec2<f32>) -> f32 { return v.x * v.y; }
fn rgb2grey(v: vec3<f32>) -> f32 { return dot(v, vec3<f32>(0.21, 0.72, 0.04)); }
fn rand2(v: vec2<f32>) -> f32 { return fract(sin(dot(v, vec2<f32>(12.9898, 78.233))) * 43758.5453); }

fn distort(coords: vec2<f32>) -> vec2<f32> {
    let padded = coords * (vec2<f32>(1.0) + p.frame_size * 2.0) - p.frame_size;
    let cc = padded - vec2<f32>(0.5);
    let dist = dot(cc, cc) * p.screen_curvature;
    return padded + cc * (1.0 + dist) * dist;
}

fn rounded_rect_sdf(point: vec2<f32>, radius: f32) -> f32 {
    let size = p.viewport_size;
    let local = point * size - 0.5 * size;
    let d = abs(local) - (size * 0.5 - vec2<f32>(radius));
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - radius;
}

fn display_frame(static_coords: vec2<f32>) -> vec4<f32> {
    let coords = distort(static_coords);
    let radius = p.screen_radius;
    let soft = 1.0;
    let seam = max(radius, 0.5) / min2(p.viewport_size);

    let dist = rounded_rect_sdf(coords, radius);
    let frame_alpha = 1.0 - p.frame_shininess * 0.4;
    let in_screen = smoothstep(0.0, soft, -dist);
    let alpha = mix(frame_alpha, mix(0.0, 0.3, p.ambient_light), in_screen);
    let glass = clamp(p.ambient_light * pow(prod2(coords * (1.0 - coords.yx)) * 25.0, 0.5) * in_screen, 0.0, 1.0);

    if in_screen >= 1.0 {
        return vec4<f32>(vec3<f32>(glass), alpha);
    }

    let e = min(
        smoothstep(-seam, seam, coords.x - coords.y),
        smoothstep(-seam, seam, coords.x - (1.0 - coords.y)),
    );
    let s = min(
        smoothstep(-seam, seam, coords.y - coords.x),
        smoothstep(-seam, seam, coords.x - (1.0 - coords.y)),
    );
    let w = min(
        smoothstep(-seam, seam, coords.y - coords.x),
        smoothstep(-seam, seam, (1.0 - coords.x) - coords.y),
    );
    let n = min(
        smoothstep(-seam, seam, coords.x - coords.y),
        smoothstep(-seam, seam, (1.0 - coords.x) - coords.y),
    );

    let shadow = (e * 0.66 + w * 0.66 + n * 0.33 + s) * smoothstep(0.0, soft * 5.0, dist);
    let noise = rand2(static_coords * p.viewport_size) - 0.5;
    let tint = clamp(p.frame_color.rgb * shadow + vec3<f32>(noise * 0.04), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mix(tint, vec3<f32>(glass), in_screen), alpha);
}

const INTENSITY: f32 = 0.30;
const BRIGHTBOOST: f32 = 0.30;

fn scanlines(texel: vec3<f32>, mask: f32) -> vec3<f32> {
    let high = ((1.0 + BRIGHTBOOST) - (0.2 * texel)) * texel;
    let low = ((1.0 - INTENSITY) + (0.1 * texel)) * texel;
    return mix(low, high, mask);
}

fn rasterize(screen: vec2<f32>, texel: vec3<f32>) -> vec3<f32> {
    if RASTER == 0u || RASTER > 3u || p.rasterization_intensity <= 0.0 {
        return texel;
    }
    let cell = fract(screen * p.virtual_resolution) * 2.0 - vec2<f32>(1.0);
    var raster: vec3<f32>;
    if RASTER == 1u {
        raster = scanlines(texel, 1.0 - abs(cell.y));
    } else if RASTER == 2u {
        let squared = cell * cell;
        raster = scanlines(texel, 1.0 - squared.x - squared.y);
    } else {
        let offsets = vec3<f32>(3.141592654) * vec3<f32>(0.5, 0.5 - 2.0 / 3.0, 0.5 - 4.0 / 3.0);
        let angle = screen * vec2<f32>(3.141592654) * vec2<f32>(2.0) * p.virtual_resolution;
        let factors = (3.0 + sin(angle.x + offsets)) / 4.0;
        raster = scanlines(texel * factors, 1.0 - abs(cell.y));
    }
    return mix(texel, raster, p.rasterization_intensity);
}

fn random_pass(coords: vec2<f32>) -> f32 {
    return fract(smoothstep(-120.0, 0.0, coords.y - (p.virtual_resolution.y + 120.0) * fract(p.time * 0.15)));
}

fn chroma(color: vec3<f32>) -> vec3<f32> {
    let grey = rgb2grey(color);
    if CHROMA {
        let foreground = mix(p.font_color.rgb, color * p.font_color.rgb / max(grey, 0.0001), p.chroma_color);
        return mix(p.background_color.rgb, foreground, grey);
    }
    return mix(p.background_color.rgb, p.font_color.rgb, grey);
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let distance = length(vec2<f32>(0.5) - in.uv);
    let static_coords = distort(in.uv);
    var coords = in.uv;
    coords.x += sin((coords.y + p.time) * in.distortion_freq) * in.distortion_scale;

    let noise_offset = vec2<f32>(fract(p.time / 0.051), fract(p.time / 0.237));
    let noise = textureSampleLevel(noise_source, repeat, p.scale_noise_size * coords + noise_offset, 0.0);
    let text_coords = coords + (noise.ba - vec2<f32>(0.5)) * p.jitter_displacement * p.jitter;

    var glow = 0.0001;
    glow += noise.a * p.static_noise * (1.0 - distance * 1.3);
    glow += random_pass(coords * p.virtual_resolution) * p.glowing_line;

    var frame = vec4<f32>(0.0);
    if FRAME {
        frame = display_frame(in.uv);
        glow *= 1.0 - frame.a;
    }

    var color = textureSampleLevel(screen_buffer, clamped, text_coords, 0.0).rgb * (1.0 + max(p.bloom, 0.0));
    if BURN_IN {
        let blur = textureSampleLevel(burn_in_source, clamped, static_coords, 0.0);
        let decay = clamp((p.time - p.burn_in_last_update) * p.burn_in_time, 0.0, 1.0);
        color = max(color, 0.65 * (blur.rgb - vec3<f32>(decay)) * (1.0 - blur.a));
    }

    color = rasterize(static_coords, color + vec3<f32>(glow));
    var result = chroma(color) * mix(1.0, in.brightness, step(0.0, p.flickering));
    if FRAME {
        result = mix(result, frame.rgb, frame.a);
    }
    return vec4<f32>(result, p.opacity);
}
