// Shared by the gear materials. Ported from tgxm-loader's
// TGXMaterialsDestiny2.js (GPL-3.0).

#define saturate(a) clamp(a, 0.0, 1.0)

// Scene exposure, before tone mapping: the lights are physically scaled, and
// the game's character screen is brighter than the plain curve gives.
const float EXPOSURE = 1.0;

in vec3 pos;
in vec3 nor;
in vec3 tang;
in vec3 bitang;
in vec2 uvs;
in vec2 uvs2;
in float vSlot;

uniform sampler2D diffuseMap;
uniform sampler2D normalMap;
uniform sampler2D gearstack;
uniform sampler2D dyeMap;

uniform int useGstackTransparency;
uniform float alphaClipThreshold;

// Screen-space ambient occlusion of this pixel (ssao.rs).
uniform sampler2D ssaoMap;
uniform vec2 ssaoResolution;

float screen_occlusion()
{
    return mix(1.0, texture(ssaoMap, gl_FragCoord.xy / ssaoResolution).r, 0.85);
}

// One entry per dye layer: armor primary, armor secondary, cloth primary,
// cloth secondary, suit primary, suit secondary.
uniform vec4 dyeDetailDiffuseTransform[6];
uniform vec4 dyeDetailNormalTransform[6];
uniform vec3 dyeColor[6];
uniform vec4 dyeParams[6];
uniform vec4 dyeAdvancedParams[6];
uniform vec3 dyeEmissiveColor[6];
uniform vec4 dyeWearRemap[6];
uniform vec3 dyeWornColor[6];
uniform vec4 dyeWornParams[6];
uniform vec4 dyeRoughnessRemap[6];
uniform vec4 dyeWornRoughnessRemap[6];

layout (location = 0) out vec4 outColor;

vec3 srgbToLinear(vec3 c)
{
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

// An emissive tint as the eye sees it: the game blooms glows, which whitens
// them (a pure blue tint shows periwinkle). A fixed desaturation toward the
// brightest channel stands in for the bloom.
vec3 glow_color(vec3 tint)
{
    return mix(tint, vec3(max(tint.r, max(tint.g, tint.b))), 0.35);
}

float remap(float val, vec4 r)
{
    return clamp(val * r.y + r.x, r.z, r.z + r.w);
}

// Dye layer 0..5 of this fragment: the dye slot map wins over the vertex
// slot when its alpha is set. -1 when the slot has no layer.
int dyeLayer()
{
    int slot = int(vSlot) + 1;
    vec4 dyeslotColor = texture(dyeMap, uvs);
    bool red = dyeslotColor.r > 0.5;
    bool green = dyeslotColor.g > 0.5;
    bool blue = dyeslotColor.b > 0.5;
    if (dyeslotColor.a > 0.5)
    {
        if (red && green && blue) slot = 6;
        else if (!red && blue) slot = 5;
        else if (red && green && !blue) slot = 4;
        else if (!red && green && !blue) slot = 3;
        else if (red && !green) slot = 2;
        else if (red || green) slot = 1;
    }
    return (slot >= 1 && slot <= 6) ? slot - 1 : -1;
}
