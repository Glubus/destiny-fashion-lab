// The studio's light probe, ported from `viewer::studio::environment`: a
// gradient sky and four softboxes, drawn into a 1024x512 equirect texture,
// then GGX-prefiltered into a cubemap (`prefilter_map_size` 256, 512
// samples as the web viewer).

struct Params {
    // Cube face being drawn; unused by the equirect pass.
    face: u32,
    mips: u32,
    roughness: f32,
    samples: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var equirect: texture_2d<f32>;
@group(0) @binding(2) var equirect_sampler: sampler;

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;
const SKY: vec3<f32> = vec3<f32>(0.38, 0.55, 1.0);
const HORIZON: vec3<f32> = vec3<f32>(0.17, 0.24, 0.45);
const GROUND: vec3<f32> = vec3<f32>(0.09, 0.085, 0.09);

struct Fullscreen {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Fullscreen {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    var out: Fullscreen;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x, y) * 0.5 + 0.5;
    return out;
}

/// Soft edge of a softbox: full inside 88 % of its half size.
fn edge(t: f32) -> f32 {
    return 1.0 - clamp((t - 0.88) / 0.12, 0.0, 1.0);
}

/// Radiance of one softbox seen along `direction` (see `Softbox`).
fn softbox(direction: vec3<f32>, axis: vec3<f32>, half_width: f32, half_height: f32, radiance: f32) -> f32 {
    let elevation = asin(clamp(direction.y, -1.0, 1.0));
    var across = abs(atan2(direction.z, direction.x) - atan2(axis.z, axis.x));
    if across > PI {
        across = TAU - across;
    }
    let across_normalized = across * cos(elevation) / half_width;
    let along = abs(elevation - asin(clamp(axis.y, -1.0, 1.0))) / half_height;
    return radiance * edge(across_normalized) * edge(along);
}

fn environment(direction: vec3<f32>) -> vec3<f32> {
    let elevation = asin(clamp(direction.y, -1.0, 1.0));
    let up = elevation / (PI * 0.5);
    var base = mix(HORIZON, SKY, sqrt(max(up, 0.0)));
    if up < 0.0 {
        base = mix(HORIZON, GROUND, sqrt(-up));
    }
    var boost = softbox(direction, normalize(vec3<f32>(0.0, 1.0, 0.25)), 0.6, 0.5, 3.5);
    boost += softbox(direction, normalize(vec3<f32>(-1.2, 1.4, 0.8)), 0.35, 0.3, 7.0);
    boost += softbox(direction, normalize(vec3<f32>(-0.9, 0.5, -1.0)), 0.08, 0.6, 7.0);
    boost += softbox(direction, normalize(vec3<f32>(0.9, 0.5, -1.0)), 0.08, 0.6, 7.0);
    // Warm softboxes against the cool sky: gold keeps its highlights.
    return base + vec3<f32>(boost, boost * 0.93, boost * 0.82);
}

/// Direction of the equirect texel at `uv`, as `studio::environment` maps it.
fn equirect_direction(uv: vec2<f32>) -> vec3<f32> {
    let up = 1.0 - uv.y * 2.0;
    let elevation = up * PI * 0.5;
    let azimuth = (uv.x - 0.5) * TAU;
    return vec3<f32>(cos(elevation) * cos(azimuth), sin(elevation), cos(elevation) * sin(azimuth));
}

fn equirect_uv(direction: vec3<f32>) -> vec2<f32> {
    let elevation = asin(clamp(direction.y, -1.0, 1.0));
    let azimuth = atan2(direction.z, direction.x);
    return vec2<f32>(azimuth / TAU + 0.5, 0.5 - elevation / PI);
}

fn sample_equirect(direction: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(equirect, equirect_sampler, equirect_uv(direction), 0.0).rgb;
}

@fragment
fn fs_equirect(input: Fullscreen) -> @location(0) vec4<f32> {
    return vec4<f32>(environment(equirect_direction(input.uv)), 1.0);
}

/// Direction of the cube texel at `uv` of `face`, wgpu's cube convention:
/// +X, -X, +Y, -Y, +Z, -Z.
fn face_direction(face: u32, uv: vec2<f32>) -> vec3<f32> {
    let st = uv * 2.0 - 1.0;
    switch face {
        case 0u: {
            return normalize(vec3<f32>(1.0, -st.y, -st.x));
        }
        case 1u: {
            return normalize(vec3<f32>(-1.0, -st.y, st.x));
        }
        case 2u: {
            return normalize(vec3<f32>(st.x, 1.0, st.y));
        }
        case 3u: {
            return normalize(vec3<f32>(st.x, -1.0, -st.y));
        }
        case 4u: {
            return normalize(vec3<f32>(st.x, -st.y, 1.0));
        }
        default: {
            return normalize(vec3<f32>(-st.x, -st.y, -1.0));
        }
    }
}

fn radical_inverse_vdc(bits: u32) -> f32 {
    var value = bits;
    value = (value << 16u) | (value >> 16u);
    value = ((value & 0x55555555u) << 1u) | ((value & 0xAAAAAAAAu) >> 1u);
    value = ((value & 0x33333333u) << 2u) | ((value & 0xCCCCCCCCu) >> 2u);
    value = ((value & 0x0F0F0F0Fu) << 4u) | ((value & 0xF0F0F0F0u) >> 4u);
    value = ((value & 0x00FF00FFu) << 8u) | ((value & 0xFF00FF00u) >> 8u);
    return f32(value) * 2.3283064365386963e-10;
}

fn basis(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.99);
    let tangent = normalize(cross(up, n));
    return mat3x3<f32>(tangent, cross(n, tangent), n);
}

@fragment
fn fs_prefilter(input: Fullscreen) -> @location(0) vec4<f32> {
    let normal = face_direction(params.face, input.uv);
    if params.roughness <= 0.001 {
        return vec4<f32>(sample_equirect(normal), 1.0);
    }
    let view = normal;
    let roughness = params.roughness;
    let a = roughness * roughness;
    let a2 = a * a;
    let frame = basis(normal);
    var prefiltered = vec3<f32>(0.0);
    var weight = 0.0;
    for (var i = 0u; i < params.samples; i = i + 1u) {
        let xi = vec2<f32>(f32(i) / f32(params.samples), radical_inverse_vdc(i));
        let cos_theta = sqrt((1.0 - xi.x) / (1.0 + (a2 - 1.0) * xi.x));
        let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
        let phi = TAU * xi.y;
        let half_vector = frame * vec3<f32>(sin_theta * cos(phi), sin_theta * sin(phi), cos_theta);
        let light = normalize(2.0 * dot(view, half_vector) * half_vector - view);
        let n_dot_l = max(dot(normal, light), 0.0);
        if n_dot_l > 0.0 {
            prefiltered += sample_equirect(light) * n_dot_l;
            weight += n_dot_l;
        }
    }
    return vec4<f32>(prefiltered / max(weight, 1e-4), 1.0);
}
