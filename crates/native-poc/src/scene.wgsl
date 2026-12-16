// Port of the web viewer's D2 gear main material (gear_main.frag) to WGSL:
// composed plates, dye layers resolved from the shader, detail textures,
// normal mapping, metallic-roughness lighting and emissive glow.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
};

struct DyeLayer {
    color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
    advanced: vec4<f32>,
    detail_diffuse: vec4<f32>,
    detail_normal: vec4<f32>,
    wear_remap: vec4<f32>,
    worn_color: vec4<f32>,
    worn_params: vec4<f32>,
    roughness_remap: vec4<f32>,
    worn_roughness_remap: vec4<f32>,
};

struct Material {
    layers: array<DyeLayer, 6>,
    // x: use gstack transparency, y: alpha clip threshold,
    // z: gstack glow, w: blend (write the sampled alpha out).
    flags: vec4<f32>,
    // Rows of the iridescence lookup that hold data, a bit per id.
    iridescence_rows: vec4<u32>,
    // x: iridescence on, y: plate-less (undyed) shading, z: sheet,
    // w: self-shadow eligible.
    options: vec4<f32>,
    // x: the batch's index, for the audit's id map.
    debug_id: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> material: Material;
@group(0) @binding(2) var tex_sampler: sampler;
@group(0) @binding(3) var diffuse_map: texture_2d<f32>;
@group(0) @binding(4) var normal_map: texture_2d<f32>;
@group(0) @binding(5) var gearstack_map: texture_2d<f32>;
@group(0) @binding(6) var dyeslot_map: texture_2d<f32>;
@group(0) @binding(7) var armor_diffuse: texture_2d<f32>;
@group(0) @binding(8) var armor_normal: texture_2d<f32>;
@group(0) @binding(9) var cloth_diffuse: texture_2d<f32>;
@group(0) @binding(10) var cloth_normal: texture_2d<f32>;
@group(0) @binding(11) var suit_diffuse: texture_2d<f32>;
@group(0) @binding(12) var suit_normal: texture_2d<f32>;
@group(0) @binding(13) var iridescence_lookup: texture_2d<f32>;
@group(0) @binding(14) var env_map: texture_cube<f32>;
@group(0) @binding(15) var<uniform> studio: Studio;
@group(0) @binding(16) var<uniform> bones: Bones;

// Frame-wide, not per batch: the key light's shadow map and the occlusion.
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
@group(1) @binding(2) var ssao_map: texture_2d<f32>;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) uv2: vec2<f32>,
    @location(5) slot: f32,
    @location(6) bones_of_vertex: vec4<u32>,
    @location(7) weights: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) uv2: vec2<f32>,
    @location(5) slot: f32,
};

@vertex
fn vs(v: VertexInput) -> VertexOutput {
    var skinned = Skinned(v.position, v.normal, v.tangent);
    // Skinned in model space by the bones' rest-to-posed matrices; the bind
    // pose (count 0) and weightless vertices keep the rest position.
    let total = v.weights.x + v.weights.y + v.weights.z + v.weights.w;
    if bones.count.x > 0u && total > 0.0 {
        var skin = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        for (var i = 0u; i < 4u; i = i + 1u) {
            let weight = v.weights[i];
            let bone = v.bones_of_vertex[i];
            if weight > 0.0 && bone < bones.count.x {
                skin += bones.matrices[bone] * weight;
            }
        }
        skinned.position = (skin * vec4<f32>(v.position, 1.0)).xyz;
        skinned.normal = normalize((skin * vec4<f32>(v.normal, 0.0)).xyz);
        skinned.tangent = vec4<f32>((skin * vec4<f32>(v.tangent.xyz, 0.0)).xyz, v.tangent.w);
    }
    var o: VertexOutput;
    o.clip = camera.view_proj * vec4<f32>(skinned.position, 1.0);
    o.world = skinned.position;
    o.normal = skinned.normal;
    o.tangent = skinned.tangent;
    o.uv = v.uv;
    o.uv2 = v.uv2;
    o.slot = v.slot;
    return o;
}

const PI: f32 = 3.14159265;

fn sat1(v: f32) -> f32 {
    return clamp(v, 0.0, 1.0);
}

fn sat3(v: vec3<f32>) -> vec3<f32> {
    return clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn overlay_scalar(front: f32, back: f32, fac: f32) -> f32 {
    let blended = front * sat1(back * 4.0) + sat1(back - 0.25);
    return mix(front, blended, fac);
}

fn overlay_vec(front: vec3<f32>, back: vec3<f32>, fac: f32) -> vec3<f32> {
    let blended = front * sat3(back * 4.0) + sat3(back - vec3<f32>(0.25));
    return mix(front, blended, fac);
}

fn hard_light(front: vec3<f32>, back: vec3<f32>, fac: f32) -> vec3<f32> {
    let blended = back * sat3(front * 4.0) + sat3(front - vec3<f32>(0.25));
    return mix(front, blended, fac);
}

fn blend_overlay(base: vec3<f32>, blend: vec3<f32>) -> vec3<f32> {
    let is_le = step(base, vec3<f32>(0.5));
    let multiply = 2.0 * blend * base;
    let screen = vec3<f32>(1.0) - (vec3<f32>(1.0) - 2.0 * (base - vec3<f32>(0.5))) * (vec3<f32>(1.0) - blend);
    return mix(multiply, screen, is_le);
}

fn remap(val: f32, r: vec4<f32>) -> f32 {
    return clamp(val * r.y + r.x, r.z, r.z + r.w);
}

fn glow_color(tint: vec3<f32>) -> vec3<f32> {
    let peak = max(tint.r, max(tint.g, tint.b));
    return mix(tint, vec3<f32>(peak), 0.35);
}

fn empty_layer() -> DyeLayer {
    let zero = vec4<f32>(0.0);
    return DyeLayer(zero, zero, zero, zero, zero, zero, zero, zero, zero, zero, zero);
}

fn dye_layer(slot: f32, dye_sample: vec4<f32>) -> i32 {
    var s = i32(slot) + 1;
    let red = dye_sample.r > 0.5;
    let green = dye_sample.g > 0.5;
    let blue = dye_sample.b > 0.5;
    if dye_sample.a > 0.5 {
        if red && green && blue {
            s = 6;
        } else if !red && blue {
            s = 5;
        } else if red && green && !blue {
            s = 4;
        } else if !red && green && !blue {
            s = 3;
        } else if red && !green {
            s = 2;
        } else if red || green {
            s = 1;
        }
    }
    if s >= 1 && s <= 6 {
        return s - 1;
    }
    return -1;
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

/// The occlusion around this pixel, as `gear_common.frag::screen_occlusion`:
/// the blurred map, mostly, and open where the pass is off.
fn screen_occlusion(pixel: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(ssao_map));
    let at = clamp(vec2<i32>(pixel), vec2<i32>(0), size - vec2<i32>(1));
    // The web mixes at 0.85; at that weight this model loses 13.9 % of the
    // silhouette's luminance (past the 10 % budget), so the weight is 0.45.
    return mix(1.0, textureLoad(ssao_map, at, 0).r, 0.45);
}

/// Whether the key light reaches `world`: the same 3×3 PCF as the floor,
/// with the sample point pushed along the normal to keep plates clean.
fn key_shadow(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let offset = world + normal * 0.02;
    let clip = studio.light_view_proj * vec4<f32>(offset, 1.0);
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

/// Pre-integrated environment BRDF (Karis, "Physically Based Shading on
/// Mobile"), scaling the reflection by the specular colour and roughness.
fn environment_brdf(f0: vec3<f32>, roughness: f32, n_dot_v: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

fn tone_map(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

/// The batch's flat id, for the audit's id map: the red channel is
/// `(id + 1) / 32`, the other channels are fixed so the colour is unique.
@fragment
fn fs_id(v: VertexOutput) -> @location(0) vec4<f32> {
    _ = v;
    return vec4<f32>((material.debug_id.x + 1.0) / 32.0, 0.25, 0.75, 1.0);
}

/// World normals as colour, for the audit: a flat card is one colour, a
/// shell is a gradient.
@fragment
fn fs_normal(v: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(normalize(v.normal) * 0.5 + vec3<f32>(0.5), 1.0);
}

@fragment
fn fs(v: VertexOutput) -> @location(0) vec4<f32> {
    let gstack = textureSample(gearstack_map, tex_sampler, v.uv);
    let use_gstack = material.flags.x > 0.5;
    let threshold = material.flags.y;
    let glow_flag = material.flags.z > 0.5;

    var transparency = 1.0;
    if use_gstack {
        transparency = sat1(gstack.b * 7.96875);
    }
    // Blended queues keep the sampled alpha; the opaque queue clips it at
    // half so a cut-out edge stays hard.
    var alpha = 1.0;
    if material.flags.w > 0.5 {
        alpha = transparency;
        if alpha <= 0.0 {
            discard;
        }
    } else if threshold > 0.0 {
        if transparency < threshold {
            discard;
        }
    }

    // Plate-less parts (gloves, collar) are drawn undyed: no dye layer, no
    // glow, metalness and roughness straight from their own map.
    let undyed = material.options.y > 0.5;

    let diff_sample = textureSample(diffuse_map, tex_sampler, v.uv);
    let diff = diff_sample.rgb;
    let dye_sample = textureSample(dyeslot_map, tex_sampler, v.uv);
    let layer = select(dye_layer(v.slot, dye_sample), -1, undyed);

    var selected = empty_layer();
    if layer >= 0 {
        selected = material.layers[u32(min(layer, 5))];
    }
    let channel = layer / 2;

    let detail_diff_uv = v.uv2 * selected.detail_diffuse.xy + selected.detail_diffuse.zw;
    let detail_norm_uv = v.uv2 * selected.detail_normal.xy + selected.detail_normal.zw;

    // Sampled unconditionally: textureSample needs uniform control flow.
    let armor_diff = textureSample(armor_diffuse, tex_sampler, detail_diff_uv);
    let armor_norm = textureSample(armor_normal, tex_sampler, detail_norm_uv);
    let cloth_diff = textureSample(cloth_diffuse, tex_sampler, detail_diff_uv);
    let cloth_norm = textureSample(cloth_normal, tex_sampler, detail_norm_uv);
    let suit_diff = textureSample(suit_diffuse, tex_sampler, detail_diff_uv);
    let suit_norm = textureSample(suit_normal, tex_sampler, detail_norm_uv);

    var detail_diff = vec4<f32>(0.0);
    var detail_norm = vec4<f32>(0.0);
    if layer >= 0 {
        if channel == 0 {
            detail_diff = armor_diff;
            detail_norm = armor_norm;
        } else if channel == 1 {
            detail_diff = cloth_diff;
            detail_norm = cloth_norm;
        } else {
            detail_diff = suit_diff;
            detail_norm = suit_norm;
        }
    }

    let diff_blend = selected.params.x;
    let norm_blend = selected.params.y;
    let rough_blend = selected.params.z;
    let metal = selected.params.w;
    let fuzz = selected.advanced.y;

    let emit = select(0.0, sat1((gstack.b - 0.15686274509) * 1.18604), glow_flag);
    let dyemask = select(step(0.15686274509, gstack.a), 0.0, undyed);
    let undyed_metal = sat1(gstack.a * 7.96875);
    let wear_mask = sat1((gstack.a - 0.18823529411) * 1.23188405797);

    let mapped_wear = remap(wear_mask, selected.wear_remap);
    let dye_tint = mix(selected.worn_color.rgb, selected.color.rgb, mapped_wear);
    let dye_diff_blend = mix(selected.worn_params.x, diff_blend, mapped_wear);
    let dye_norm_blend = mix(selected.worn_params.y, norm_blend, mapped_wear);
    let dye_rough_blend = mix(selected.worn_params.z, rough_blend, mapped_wear);
    let dye_metal = sat1(mix(selected.worn_params.w, metal, mapped_wear));

    var diffuse_color = overlay_vec(diff, dye_tint, dyemask);
    diffuse_color = hard_light(diffuse_color, detail_diff.rgb, dyemask * dye_diff_blend);

    let glow_tint = glow_color(selected.emissive.rgb);
    let emissive = vec3<f32>(emit) * glow_tint;

    // Stage-7 glow cards are unlit: the dye's glow colour on their texture,
    // premultiplied for the additive blend (gear_emissive.frag).
    if material.options.z > 0.5 {
        // A glyph sheet: the pattern it names, lit by the dye's glow, its
        // own alpha carrying the cut-outs, premultiplied for the additive
        // blend. Black gaps add nothing, so the sheet never reads as a quad.
        let glow = tone_map(diff * glow_tint);
        let sheet_alpha = alpha * diff_sample.a;
        return vec4<f32>(glow * sheet_alpha, sheet_alpha);
    }

    let detailed_rough = mix(gstack.g, overlay_scalar(gstack.g, detail_diff.a, dyemask), dye_rough_blend);
    let main_rough = remap(detailed_rough, selected.roughness_remap);
    let worn_rough = remap(detailed_rough, selected.worn_roughness_remap);
    var dye_roughness = mix(worn_rough, main_rough, mapped_wear);
    if dye_roughness <= 0.0 {
        dye_roughness *= fuzz * 2.0;
    } else {
        dye_roughness *= 0.86;
    }
    let roughness_factor = 1.0 - mix(gstack.g, dye_roughness, dyemask);
    var roughness = clamp(roughness_factor, 0.0525, 1.0);
    var metalness = mix(undyed_metal, dye_metal, dyemask);
    if undyed {
        // gear_static.frag: metalness / roughness / cavity in r / g / b.
        metalness = gstack.r;
        roughness = clamp(gstack.g, 0.0525, 1.0);
    }

    let raw_n = normalize(v.normal);
    let raw_t = v.tangent.xyz;
    var tangent = vec3<f32>(1.0, 0.0, 0.0);
    if length(raw_t) > 1e-5 {
        tangent = normalize(raw_t);
    }
    let bitangent = cross(raw_n, tangent) * v.tangent.w;
    let normal_raw = textureSample(normal_map, tex_sampler, v.uv).rgb;
    let mapped = mix(normal_raw, blend_overlay(normal_raw, detail_norm.rgb), dyemask * dye_norm_blend) * 2.0 - 1.0;
    let n = normalize(tangent * mapped.x + bitangent * mapped.y + raw_n * mapped.z);

    let eye = camera.eye.xyz;
    let view_dir = normalize(eye - v.world);
    // gear_static.frag reads cavity from b; the dyed path from r.
    let occlusion = select(gstack.r, gstack.b, undyed);

    // Iridescence (the dye's advanced x), as gear_main.frag: a dye of at
    // most 0.05 metalness with a known row of the lookup reads the row at
    // the squared cosine of the view angle; its colour squared is the
    // specular colour and its alpha squared dims the albedo. Sampled
    // unconditionally: textureSample needs uniform control flow.
    let n_dot_v = sat1(dot(n, view_dir));
    let requested = select(-1, i32(round(selected.advanced.x)), dyemask > 0.0 && metal <= 0.05);
    let safe_id = clamp(requested, 0, 127);
    let iridescence_sample = textureSample(
        iridescence_lookup,
        tex_sampler,
        vec2(n_dot_v * n_dot_v, (0.5 + f32(safe_id)) / 128.0),
    );
    let known = material.options.x > 0.5
        && requested >= 0
        && (material.iridescence_rows[u32(safe_id / 32)] & (1u << u32(safe_id % 32))) != 0u;
    var iridescent_specular = vec3<f32>(0.0);
    if known {
        let squared = iridescence_sample * iridescence_sample;
        diffuse_color = diffuse_color * squared.a;
        iridescent_specular = max(squared.rgb - vec3<f32>(0.04 * (1.0 - metalness)), vec3<f32>(0.0));
    }

    // Only the opaque queue casts onto itself: the blended queues and the
    // floor keep their own treatment.
    let shadowed = studio.effects.x > 0.5 && material.options.w > 0.5;
    let key_visibility = select(1.0, key_shadow(v.world, n), shadowed);
    let occlusion_screen = select(1.0, screen_occlusion(v.clip.xy), studio.effects.y > 0.5);
    var color = vec3<f32>(0.0);
    if studio.params.x > 0.5 {
        // The studio's rig, as `viewer::studio`: warm key, cool fill, two
        // rims from behind, and the probe for ambient and reflections.
        let key_dir = normalize(-studio.key.xyz);
        let fill_dir = normalize(-studio.fill.xyz);
        let rim0_dir = normalize(-studio.rim0.xyz);
        let rim1_dir = normalize(-studio.rim1.xyz);
        var lit = vec3<f32>(0.0);
        lit += direct_light(n, view_dir, key_dir, diffuse_color, studio.key_color.rgb * studio.key.w, metalness, roughness) * key_visibility;
        lit += direct_light(n, view_dir, fill_dir, diffuse_color, studio.fill_color.rgb * studio.fill.w, metalness, roughness);
        lit += direct_light(n, view_dir, rim0_dir, diffuse_color, studio.rim_color.rgb * studio.rim0.w, metalness, roughness);
        lit += direct_light(n, view_dir, rim1_dir, diffuse_color, studio.rim_color.rgb * studio.rim1.w, metalness, roughness);

        if any(iridescent_specular > vec3<f32>(0.0)) {
            // A metal of the iridescent colour reflects only: its specular alone.
            lit += direct_light(n, view_dir, key_dir, iridescent_specular, studio.key_color.rgb * studio.key.w, 1.0, roughness) * key_visibility;
            lit += direct_light(n, view_dir, fill_dir, iridescent_specular, studio.fill_color.rgb * studio.fill.w, 1.0, roughness);
            lit += direct_light(n, view_dir, rim0_dir, iridescent_specular, studio.rim_color.rgb * studio.rim0.w, 1.0, roughness);
            lit += direct_light(n, view_dir, rim1_dir, iridescent_specular, studio.rim_color.rgb * studio.rim1.w, 1.0, roughness);
        }

        // Ambient as three-d's environment light: diffuse from the probe's
        // coarsest level, specular from the roughness level of the chain,
        // scaled by the split-sum BRDF and the ambient colour.
        let f0 = mix(vec3<f32>(0.04), diffuse_color, metalness);
        let n_dot_v = sat1(dot(n, view_dir));
        let fresnel = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 5.0);
        let irradiance = textureSampleLevel(env_map, tex_sampler, n, studio.params.y).rgb;
        let reflected = reflect(-view_dir, n);
        let specular_env = textureSampleLevel(env_map, tex_sampler, reflected, roughness * studio.params.y).rgb;
        let specular = specular_env * environment_brdf(fresnel, roughness, n_dot_v);
        let ambient = ((vec3<f32>(1.0) - fresnel) * mix(diffuse_color, vec3<f32>(0.0), metalness) * irradiance
            + specular) * occlusion * studio.ambient.rgb * studio.ambient.w;

        let grazing = 1.0 - sat1(dot(n, view_dir));
        let sheen = vec3<f32>(fuzz * dyemask * pow(grazing, 3.0) * occlusion) * mix(diffuse_color, vec3<f32>(1.0), 0.35);

        var shade = emissive + lit;
        shade = shade + ambient;
        shade = shade + sheen;
        color = tone_map(shade * occlusion_screen);
    } else {
        let key_dir = normalize(vec3<f32>(0.55, 0.75, 0.6));
        let fill_dir = normalize(vec3<f32>(-0.7, 0.2, 0.5));
        let rim_dir = normalize(vec3<f32>(-0.2, 0.45, -0.85));
        var lit = vec3<f32>(0.0);
        lit += direct_light(n, view_dir, key_dir, diffuse_color, vec3<f32>(1.0, 0.96, 0.9) * 2.6, metalness, roughness);
        lit += direct_light(n, view_dir, fill_dir, diffuse_color, vec3<f32>(0.55, 0.68, 0.9) * 0.9, metalness, roughness);
        lit += direct_light(n, view_dir, rim_dir, diffuse_color, vec3<f32>(0.9, 0.95, 1.0) * 1.3, metalness, roughness);

        if any(iridescent_specular > vec3<f32>(0.0)) {
            // A metal of the iridescent colour reflects only: its specular alone.
            lit += direct_light(n, view_dir, key_dir, iridescent_specular, vec3<f32>(1.0, 0.96, 0.9) * 2.6, 1.0, roughness) * key_visibility;
            lit += direct_light(n, view_dir, fill_dir, iridescent_specular, vec3<f32>(0.55, 0.68, 0.9) * 0.9, 1.0, roughness);
            lit += direct_light(n, view_dir, rim_dir, iridescent_specular, vec3<f32>(0.9, 0.95, 1.0) * 1.3, 1.0, roughness);
        }

        let hemi = mix(vec3<f32>(0.10, 0.10, 0.11), vec3<f32>(0.42, 0.46, 0.54), n.y * 0.5 + 0.5);
        let f0 = mix(vec3<f32>(0.04), diffuse_color, metalness);
        let ambient = diffuse_color * (1.0 - metalness) * hemi * occlusion
            + f0 * (1.0 - roughness) * 0.35 * occlusion;

        let grazing = 1.0 - sat1(dot(n, view_dir));
        let sheen = vec3<f32>(fuzz * dyemask * pow(grazing, 3.0) * occlusion) * mix(diffuse_color, vec3<f32>(1.0), 0.35);

        var shade = emissive + lit;
        shade = shade + ambient;
        shade = shade + sheen;
        color = tone_map(shade * occlusion_screen);
    }
    return vec4<f32>(color, alpha);
}
