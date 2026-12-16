// The studio floor, from `studio::floor` and `floor.frag`: a matte disc a
// hair under the soles, catching the key light and its shadow, fading into
// the backdrop well before its edge.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
};

@group(0) @binding(0) var<uniform> studio: Studio;
@group(0) @binding(1) var env_map: texture_cube<f32>;
@group(0) @binding(2) var env_sampler: sampler;
@group(0) @binding(3) var shadow_map: texture_depth_2d;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;
@group(0) @binding(5) var<uniform> camera: Camera;
@group(0) @binding(6) var<uniform> bones: Bones;

const PI: f32 = 3.14159265;
/// `studio::floor`: linear albedo, matte.
const ALBEDO: vec3<f32> = vec3<f32>(0.014, 0.015, 0.018);

struct Floor {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs(@location(0) position: vec3<f32>) -> Floor {
    var out: Floor;
    out.clip = camera.view_proj * vec4<f32>(position, 1.0);
    out.world = position;
    return out;
}

/// Depth-only pass from the key light onto the key light's shadow map, the
/// vertex skinned like the gear's.
@vertex
fn vs_shadow(
    @location(0) position: vec3<f32>,
    @location(6) bones_of_vertex: vec4<u32>,
    @location(7) weights: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    var skinned = position;
    let total = weights.x + weights.y + weights.z + weights.w;
    if bones.count.x > 0u && total > 0.0 {
        var skin = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        for (var i = 0u; i < 4u; i = i + 1u) {
            let weight = weights[i];
            let bone = bones_of_vertex[i];
            if weight > 0.0 && bone < bones.count.x {
                skin += bones.matrices[bone] * weight;
            }
        }
        skinned = (skin * vec4<f32>(position, 1.0)).xyz;
    }
    return studio.light_view_proj * vec4<f32>(skinned, 1.0);
}

/// The floor is matte: the web's `roughness 0.85, metalness 0` diffuse term
/// only. Its Cook-Torrance specular under three lights of intensity 4–5 at
/// this grazing view angle made the disc brighter than the backdrop, which
/// it must never be.
fn matte(n: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return albedo / PI * light * max(dot(n, l), 0.0);
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d + 1e-6);
}

fn geometry_schlick(n_dot_x: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = r * r / 8.0;
    return n_dot_x / (n_dot_x * (1.0 - k) + k + 1e-6);
}

fn direct_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, light: vec3<f32>, metalness: f32, roughness: f32) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if n_dot_l <= 0.0 {
        return vec3<f32>(0.0);
    }
    let n_dot_v = max(dot(n, v), 1e-4);
    let h = normalize(l + v);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metalness);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - v_dot_h, 0.0, 1.0), 5.0);
    let ndf = distribution_ggx(n_dot_h, roughness);
    let g = geometry_schlick(n_dot_v, roughness) * geometry_schlick(n_dot_l, roughness);
    let specular = ndf * g * fresnel / (4.0 * n_dot_v * n_dot_l + 1e-4);
    let kd = (vec3<f32>(1.0) - fresnel) * (1.0 - metalness);
    return (kd * albedo / PI + specular) * light * n_dot_l;
}

fn tone_map(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Whether the key light reaches `world`: 3x3 PCF of the shadow map.
fn shadow_factor(world: vec3<f32>) -> f32 {
    let clip = studio.light_view_proj * vec4<f32>(world, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0 || ndc.z < 0.0 {
        return 1.0;
    }
    let texel = vec2<f32>(1.0 / 2048.0);
    var sum = 0.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            sum += textureSampleCompareLevel(
                shadow_map,
                shadow_sampler,
                uv + vec2<f32>(f32(x), f32(y)) * texel,
                ndc.z,
            );
        }
    }
    return sum / 9.0;
}

@fragment
fn fs(input: Floor) -> @location(0) vec4<f32> {
    let n = vec3<f32>(0.0, 1.0, 0.0);
    let centre = studio.screen.yzw;
    let distance = length(input.world.xz - centre.xz) / studio.params.z;
    let fade = 1.0 - smoothstep(0.15, 0.75, distance);

    var lit = matte(n, normalize(-studio.key.xyz), ALBEDO, studio.key_color.rgb * studio.key.w)
        * shadow_factor(input.world);
    lit += matte(n, normalize(-studio.fill.xyz), ALBEDO, studio.fill_color.rgb * studio.fill.w);
    lit += matte(n, normalize(-studio.rim0.xyz), ALBEDO, studio.rim_color.rgb * studio.rim0.w);
    lit += matte(n, normalize(-studio.rim1.xyz), ALBEDO, studio.rim_color.rgb * studio.rim1.w);
    // Ambient from the probe's coarsest level, as the gear material reads it.
    let irradiance = textureSampleLevel(env_map, env_sampler, n, studio.params.y).rgb * studio.ambient.rgb;
    let color = tone_map(lit + ALBEDO * irradiance);
    return vec4<f32>(color, fade);
}
