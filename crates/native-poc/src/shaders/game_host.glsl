// The host of the game's own pixel shaders in the native POC, after
// `viewer/src/shaders/game_host.frag`: what they read, in Bungie's axes,
// the engine's texture registers as arrays, and the G-buffer decode of
// `game_opaque.frag` re-lit by the studio's own rig (scene.wgsl), so a
// part with a game material matches the rest of the armor.
//
// The program (`tgx::EffectTable::source`) follows: its constant buffers
// (cbN) and textures (tN), then `game_pixel()`, which reads v0..vN and
// writes o0..o2.

#define F uintBitsToFloat
#define U floatBitsToUint
#define saturate(a) clamp(a, 0.0, 1.0)

// The vertex side of `scene.wgsl`'s `vs`, skinned and in the viewer's
// Y-up axes.
layout(location = 0) in vec3 pos;
layout(location = 1) in vec3 nor;
layout(location = 2) in vec4 tang;
layout(location = 3) in vec2 uvs;
layout(location = 4) in vec2 uvs2;
layout(location = 5) in float vSlot;
layout(location = 0) out vec4 outColor;

// `studio_uniform.wgsl`'s block, exactly: the game group's binding 40,
// so the game path lights with the same rig as the rest of the armor.
layout(std140, set = 0, binding = 40) uniform Studio {
    mat4 light_view_proj;
    vec4 key;
    vec4 key_color;
    vec4 fill;
    vec4 fill_color;
    vec4 rim0;
    vec4 rim1;
    vec4 rim_color;
    vec4 ambient;
    vec4 eye;
    // x: studio on, y: environment levels, z: floor radius, w: exposure.
    vec4 params;
    vec4 center;
    vec4 edge;
    vec4 screen;
    // x: self-shadow on, y: occlusion on, z, w: the sRGB register mask.
    vec4 effects;
} studio;

// Vulkan GLSL: textures and samplers apart (naga's frontend has no
// combined samplers); every texture here samples `gameSampler`.
layout(binding = 30) uniform sampler gameSampler;
// x: the registers whose texture holds sRGB data (a bit per tN).
layout(std140, set = 0, binding = 43) uniform GameFlags { vec4 flags; } game;
// t0..t3: the item's diffuse, normal, gearstack and dye slot plates.
layout(binding = 10) uniform texture2D plate0;
layout(binding = 11) uniform texture2D plate1;
layout(binding = 12) uniform texture2D plate2;
layout(binding = 13) uniform texture2D plate3;
// t4..t9: detail diffuse and normal of the armor, cloth and suit dyes.
layout(binding = 14) uniform texture2D detail0;
layout(binding = 15) uniform texture2D detail1;
layout(binding = 16) uniform texture2D detail2;
layout(binding = 17) uniform texture2D detail3;
layout(binding = 18) uniform texture2D detail4;
layout(binding = 19) uniform texture2D detail5;
layout(set = 1, binding = 2) uniform texture2D ssaoMap;

// The plate array's layers, by the layer the program names.
vec4 game_plates_layered(vec3 c)
{
    int layer = int(floor(c.z + 0.5));
    if (layer == 0) return texture(sampler2D(plate0, gameSampler), c.xy);
    if (layer == 1) return texture(sampler2D(plate1, gameSampler), c.xy);
    if (layer == 2) return texture(sampler2D(plate2, gameSampler), c.xy);
    return texture(sampler2D(plate3, gameSampler), c.xy);
}

vec4 game_details_layered(vec3 c)
{
    int layer = int(floor(c.z + 0.5));
    if (layer == 0) return texture(sampler2D(detail0, gameSampler), c.xy);
    if (layer == 1) return texture(sampler2D(detail1, gameSampler), c.xy);
    if (layer == 2) return texture(sampler2D(detail2, gameSampler), c.xy);
    if (layer == 3) return texture(sampler2D(detail3, gameSampler), c.xy);
    if (layer == 4) return texture(sampler2D(detail4, gameSampler), c.xy);
    return texture(sampler2D(detail5, gameSampler), c.xy);
}

vec4 v0;
vec4 v1;
vec4 v2;
vec4 v3;
vec4 v4;
vec4 v5;
uvec4 v6;

// The shader's outputs: the G-buffer (o0..o2).
vec4 o0, o1, o2;
// Its inputs: TEXCOORD0..4 and 8 of the game's vertex shader.
vec4 gameNormal, gameTangent, gameBitangent, gameUv, gamePosition, gameColor;

vec3 srgbToLinear(vec3 c)
{
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

// A texel of register `slot`, as the game's sampler returns it.
vec4 game_decode(uint slot, vec4 color)
{
    uint srgb = uint(game.flags.x + 0.5);
    return ((srgb >> slot) & 1u) != 0u ? vec4(srgbToLinear(color.rgb), color.a) : color;
}

// A texel of the dye slot plate as the game's own texture holds it.
vec4 game_dyeslot(vec4 tgx)
{
    int layer = int(vSlot);
    bvec3 set = greaterThan(tgx.rgb, vec3(0.5));
    if (tgx.a > 0.5 && any(set))
    {
        if (all(set)) layer = 5;
        else if (!set.r && set.b) layer = 4;
        else if (set.r && set.g) layer = 3;
        else if (set.g) layer = 2;
        else if (set.r && !set.g) layer = 1;
        else layer = 0;
    }
    if (layer < 0 || layer > 5) return vec4(0.0);
    int channel = layer / 2;
    return vec4(float(layer % 2), channel >= 1 ? 1.0 : 0.0, channel == 2 ? 1.0 : 0.0, 1.0);
}

// Bungie's axes (Z up) of a vector of the viewer (Y up), and back.
vec3 bungie(vec3 v) { return v.zxy; }
vec3 viewer_axes(vec3 v) { return v.yzx; }

void game_inputs()
{
    vec3 bitang = cross(nor, tang.xyz) * tang.w;
    gameNormal = vec4(bungie(normalize(nor)), 0.0);
    gameTangent = vec4(bungie(normalize(tang.xyz)), 1.0);
    // w: the vertex's dye slot, the layer of the shaders without a dye
    // slot plate.
    gameBitangent = vec4(bungie(normalize(bitang)), clamp(vSlot, 0.0, 5.0));
    gameUv = vec4(uvs, uvs2);
    gamePosition = vec4(bungie(pos), 1.0);
    gameColor = vec4(1.0);
    o0 = vec4(0.0);
    o1 = vec4(0.5, 0.5, 1.0, 0.0);
    o2 = vec4(0.0, 0.5, 0.0, 0.0);
}

// The studio's own shading of scene.wgsl, in Bungie-free (viewer) axes.

float distribution_ggx(float n_dot_h, float roughness)
{
    float a = roughness * roughness;
    float a2 = a * a;
    float d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (3.14159265 * d * d + 1e-6);
}

float geometry_schlick(float n_dot_x, float roughness)
{
    float r = roughness + 1.0;
    float k = r * r / 8.0;
    return n_dot_x / (n_dot_x * (1.0 - k) + k + 1e-6);
}

vec3 direct_light(vec3 n, vec3 v, vec3 l, vec3 albedo, vec3 light, float metalness, float roughness)
{
    float n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) return vec3(0.0);
    float n_dot_v = max(dot(n, v), 1e-4);
    vec3 h = normalize(l + v);
    float n_dot_h = max(dot(n, h), 0.0);
    float v_dot_h = max(dot(v, h), 0.0);
    vec3 f0 = mix(vec3(0.04), albedo, metalness);
    vec3 fresnel = f0 + (vec3(1.0) - f0) * pow(clamp(1.0 - v_dot_h, 0.0, 1.0), 5.0);
    float ndf = distribution_ggx(n_dot_h, roughness);
    float g = geometry_schlick(n_dot_v, roughness) * geometry_schlick(n_dot_l, roughness);
    vec3 specular = ndf * g * fresnel / (4.0 * n_dot_v * n_dot_l + 1e-4);
    vec3 kd = (vec3(1.0) - fresnel) * (1.0 - metalness);
    return (kd * albedo / 3.14159265 + specular) * light * n_dot_l;
}

float screen_occlusion()
{
    return mix(1.0, texelFetch(ssaoMap, ivec2(gl_FragCoord.xy), 0).r, 0.45);
}

vec3 tone_map(vec3 x)
{
    float a = 2.51;
    float b = 0.03;
    float c = 2.43;
    float d = 0.59;
    float e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

