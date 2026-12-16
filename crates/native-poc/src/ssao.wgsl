// Screen-space ambient occlusion, ported from `viewer::ssao.rs` and
// `shaders/ssao.frag` + `ssao_blur.frag`: rebuild each pixel's view-space
// position and normal from the depth pre-pass, count how many points of a
// hemisphere around it lie behind the visible surface, then box-blur.

struct Ssao {
    // Size of the occlusion target, in pixels.
    resolution: vec2<f32>,
    aspect: f32,
    tan_half_fov: f32,
    z_near: f32,
    z_far: f32,
    // Sampling radius around each pixel, in meters.
    radius: f32,
    // Samples of the spiral.
    samples: f32,
};

@group(0) @binding(0) var<uniform> ssao: Ssao;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var raw: texture_2d<f32>;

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

/// Depth (0..1, as wgpu writes it) to the view-space distance.
fn view_distance(depth_value: f32) -> f32 {
    return ssao.z_near / (1.0 + depth_value * (ssao.z_near - ssao.z_far) / ssao.z_far);
}

fn load_depth(pixel: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth));
    return textureLoad(depth, clamp(pixel, vec2<i32>(0), size - vec2<i32>(1)), 0);
}

fn view_position(uv: vec2<f32>) -> vec3<f32> {
    let pixel = vec2<i32>(uv * ssao.resolution);
    let distance = view_distance(load_depth(pixel));
    let ndc = uv * 2.0 - 1.0;
    return vec3<f32>(ndc * vec2<f32>(ssao.tan_half_fov * ssao.aspect, ssao.tan_half_fov) * distance, -distance);
}

@fragment
fn fs_occlusion(input: Fullscreen) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(input.uv * ssao.resolution);
    if (load_depth(pixel) >= 1.0) {
        return vec4<f32>(1.0);
    }
    let position = view_position(input.uv);

    // Normal from the neighbours on the same surface: the nearer one in
    // depth on each axis, so silhouettes do not bend it.
    let texel = 1.0 / ssao.resolution;
    let right = view_position(input.uv + vec2<f32>(texel.x, 0.0)) - position;
    let left = position - view_position(input.uv - vec2<f32>(texel.x, 0.0));
    let up = view_position(input.uv + vec2<f32>(0.0, texel.y)) - position;
    let down = position - view_position(input.uv - vec2<f32>(0.0, texel.y));
    let dx = select(left, right, abs(right.z) < abs(left.z));
    let dy = select(down, up, abs(up.z) < abs(down.z));
    let normal = normalize(cross(dx, dy));

    // Interleaved gradient noise turns the kernel per pixel; the blur pass
    // averages the pattern out.
    let noise = fract(52.9829189 * fract(dot(input.position.xy, vec2<f32>(0.06711056, 0.00583715))));
    let angle = noise * 6.2831853;
    let random = vec3<f32>(cos(angle), sin(angle), 0.0);
    let tangent = normalize(random - normal * dot(random, normal));
    let tbn = mat3x3<f32>(tangent, cross(normal, tangent), normal);

    let count = i32(ssao.samples);
    var occlusion = 0.0;
    for (var i = 0; i < count; i = i + 1) {
        let t = (f32(i) + 0.5) / ssao.samples;
        // Golden-angle spiral over the hemisphere, denser near the center.
        let cos_theta = 1.0 - t;
        let sin_theta = sqrt(1.0 - cos_theta * cos_theta);
        let phi = f32(i) * 2.39996323;
        let direction = vec3<f32>(sin_theta * cos(phi), sin_theta * sin(phi), cos_theta);
        let point = position + tbn * direction * ssao.radius * mix(0.15, 1.0, t * t);

        let camera = point.xy / (-point.z * vec2<f32>(ssao.tan_half_fov * ssao.aspect, ssao.tan_half_fov)) * 0.5 + 0.5;
        let surface = view_position(camera).z;
        let in_range = smoothstep(0.0, 1.0, ssao.radius / abs(position.z - surface));
        if surface >= point.z + 0.005 {
            occlusion += in_range;
        }
    }
    // Raised to a power: the raw ratio leaves creases barely darker.
    return vec4<f32>(pow(1.0 - occlusion / ssao.samples, 2.5));
}

@fragment
fn fs_blur(input: Fullscreen) -> @location(0) vec4<f32> {
    let texel = 1.0 / ssao.resolution;
    let centre = vec2<i32>(input.uv * ssao.resolution);
    let size = vec2<i32>(textureDimensions(raw));
    var sum = 0.0;
    for (var x = -2; x <= 2; x = x + 1) {
        for (var y = -2; y <= 2; y = y + 1) {
            let pixel = clamp(centre + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1));
            sum += textureLoad(raw, pixel, 0).r;
        }
    }
    return vec4<f32>(sum / 25.0);
}
