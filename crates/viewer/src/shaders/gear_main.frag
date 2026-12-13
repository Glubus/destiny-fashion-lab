// createDestiny2MainMaterial, on three-d's physically based lighting.
// Iridescence needs its lookup texture (Scene::set_iridescence_lookup); the
// specular color it gives is added as a second, purely specular lighting
// pass instead of being spliced into the BRDF.

uniform vec3 cameraPosition;

uniform sampler2D armorDiffuse;
uniform sampler2D armorNormal;
uniform sampler2D clothDiffuse;
uniform sampler2D clothNormal;
uniform sampler2D suitDiffuse;
uniform sampler2D suitNormal;

// Whether gstack.b glows (it is only an opacity on alpha-clipped parts).
uniform int gstackGlow;
// Hologram sheets: glyph pattern, lit by the glow color. Any other part:
// the iridescence lookup, when `useIridescence` (WebGL2's sampler budget has
// no room for both).
uniform sampler2D patternMap;
uniform int useGlyphs;
uniform int useIridescence;
// The ids the lookup knows: bit `id % 32` of word `id / 32`.
uniform uint iridescenceRows[4];

// Whether the lookup holds a row for iridescence `id`.
bool knownIridescence(int id)
{
    if (useIridescence == 0 || id < 0 || id > 127) return false;
    return (iridescenceRows[id / 32] & (1u << uint(id % 32))) != 0u;
}

float overlay(float front, float back, float fac)
{
    float newColor = front * saturate(back * 4.0) + saturate(back - 0.25);
    return mix(front, newColor, fac);
}

vec4 overlay(vec4 front, vec4 back, float fac)
{
    vec4 newColor = front * saturate(back * 4.0) + saturate(back - 0.25);
    return mix(front, newColor, fac);
}

vec4 hardLight(vec4 front, vec4 back, float fac)
{
    vec4 newColor = back * saturate(front * 4.0) + saturate(front - 0.25);
    return mix(front, newColor, fac);
}

// BlendMode_Overlay of the original, branches included as they are there
// (screen below 0.5, multiply above).
vec4 blendOverlay(vec4 base, vec4 blend)
{
    vec4 isLessOrEq = step(base, vec4(0.5));
    return mix(2.0 * blend * base, 1.0 - (1.0 - 2.0 * (base - 0.5)) * (1.0 - blend), isLessOrEq);
}

void main()
{
    vec4 gstack = texture(gearstack, uvs);

    float transparency = useGstackTransparency == 0 ? 1.0 : saturate(gstack.b * 7.96875);
    if (alphaClipThreshold == 0.0)
    {
        if (transparency <= 0.0) discard;
    }
    else
    {
        if (transparency < alphaClipThreshold) discard;
        transparency = 1.0;
    }

    vec4 diff = texture(diffuseMap, uvs);
    diff.rgb = srgbToLinear(diff.rgb);

    int layer = dyeLayer();
    vec4 detailDiff = vec4(0.0);
    vec4 detailNorm = vec4(0.0);
    vec4 ddt = vec4(0.0);
    vec4 dnt = vec4(0.0);
    vec3 selectedColor = vec3(0.0);
    vec3 selectedEmissiveColor = vec3(0.0);
    vec4 params = vec4(0.0);
    vec4 advancedParams = vec4(0.0);
    vec4 wearRemap = vec4(0.0);
    vec3 wornColor = vec3(0.0);
    vec4 wornParams = vec4(0.0);
    vec4 roughnessRemap = vec4(0.0);
    vec4 wornRoughRemap = vec4(0.0);
    if (layer >= 0)
    {
        ddt = dyeDetailDiffuseTransform[layer];
        dnt = dyeDetailNormalTransform[layer];
        selectedColor = dyeColor[layer];
        selectedEmissiveColor = dyeEmissiveColor[layer];
        params = dyeParams[layer];
        advancedParams = dyeAdvancedParams[layer];
        wearRemap = dyeWearRemap[layer];
        wornColor = dyeWornColor[layer];
        wornParams = dyeWornParams[layer];
        roughnessRemap = dyeRoughnessRemap[layer];
        wornRoughRemap = dyeWornRoughnessRemap[layer];

        vec2 diffuseUv = uvs2 * ddt.xy + ddt.zw;
        vec2 normalUv = uvs2 * dnt.xy + dnt.zw;
        int channel = layer / 2;
        if (channel == 0)
        {
            detailDiff = texture(armorDiffuse, diffuseUv);
            detailNorm = texture(armorNormal, normalUv);
        }
        else if (channel == 1)
        {
            detailDiff = texture(clothDiffuse, diffuseUv);
            detailNorm = texture(clothNormal, normalUv);
        }
        else
        {
            detailDiff = texture(suitDiffuse, diffuseUv);
            detailNorm = texture(suitNormal, normalUv);
        }
        detailDiff.rgb = srgbToLinear(detailDiff.rgb);
    }

    float diffBlend = params.x;
    float normBlend = params.y;
    float roughBlend = params.z;
    float metal = params.w;
    float fuzz = advancedParams.y;

    float emit = gstackGlow != 0 ? saturate((gstack.b - 0.15686274509) * 1.18604) : 0.0;
    float dyemask = step(0.15686274509, gstack.a);
    float undyedMetal = saturate(gstack.a * 7.96875);
    float wearmask = saturate((gstack.a - 0.18823529411) * 1.23188405797);

    float mappedWear = remap(wearmask, wearRemap);
    vec3 dyeTint = mix(wornColor, selectedColor, mappedWear);
    float dyeDiffuseBlend = mix(wornParams.x, diffBlend, mappedWear);
    float dyeNormalBlend = mix(wornParams.y, normBlend, mappedWear);
    float dyeRoughBlend = mix(wornParams.z, roughBlend, mappedWear);
    float dyeMetal = saturate(mix(wornParams.w, metal, mappedWear));

    // Albedo
    vec4 diffuseColor = overlay(diff, vec4(dyeTint, 1.0), dyemask);
    diffuseColor = hardLight(diffuseColor, detailDiff, dyemask * dyeDiffuseBlend);

    // Emission
    vec3 glowTint = glow_color(selectedEmissiveColor);
    vec3 emissive = emit * glowTint * (useGlyphs != 0 ? 0.2 : 1.0);
    if (useGlyphs != 0)
    {
        // The detail UVs run along the sheet in u and across it in v; the
        // glyph rows run across the sheet.
        float glyph = texture(patternMap, vec2(uvs2.y * 0.4, uvs2.x * 0.3)).r;
        emissive += glyph * mix(glowTint, vec3(1.0), 0.5) * 1.3;
    }

    // Roughness: gstack.g is smoothness.
    float detailedRoughness = mix(gstack.g, overlay(gstack.g, detailDiff.a, dyemask), dyeRoughBlend);
    float mainRough = remap(detailedRoughness, roughnessRemap);
    float wornRough = remap(detailedRoughness, wornRoughRemap);
    float dyeRoughness = mix(wornRough, mainRough, mappedWear);
    dyeRoughness = dyeRoughness * mix(0.86, fuzz * 2.0, step(dyeRoughness, 0.0));
    float roughnessFactor = 1.0 - mix(gstack.g, dyeRoughness, dyemask);

    // Metalness
    float metalnessFactor = mix(undyedMetal, dyeMetal, dyemask);
    if (useGlyphs != 0) metalnessFactor = 0.0; // light, not metal
    // Normal
    vec3 normal = normalize(gl_FrontFacing ? nor : -nor);
    vec3 tangent = normalize(gl_FrontFacing ? tang : -tang);
    vec3 bitangent = normalize(gl_FrontFacing ? bitang : -bitang);
    mat3 tbn = mat3(tangent, bitangent, normal);
    vec4 normalMain = texture(normalMap, uvs);
    vec3 mapN = mix(normalMain, blendOverlay(normalMain, detailNorm), dyemask * dyeNormalBlend).xyz * 2.0 - 1.0;
    normal = normalize(tbn * mapN);

    // Iridescence (the dye's advanced x), as the game's deferred shading
    // does it: a dye of at most 0.05 metalness with an id reads the lookup's
    // row of the id at the squared cosine of the view angle. The lookup
    // holds square roots: its color squared is the specular color, in place
    // of a dielectric's 0.04, and its alpha squared dims the albedo.
    int iridescenceId = int(round(advancedParams.x));
    vec3 iridescentSpecular = vec3(0.0);
    if (dyemask > 0.0 && metal <= 0.05 && knownIridescence(iridescenceId))
    {
        float nDotV = saturate(dot(normal, normalize(cameraPosition - pos)));
        vec4 iridescence = textureLod(patternMap, vec2(nDotV * nDotV, (0.5 + float(iridescenceId)) / 128.0), 0.0);
        iridescence *= iridescence;
        diffuseColor.rgb *= iridescence.a;
        iridescentSpecular = max(iridescence.rgb - 0.04 * (1.0 - metalnessFactor), 0.0);
    }

    float roughness = clamp(roughnessFactor, 0.0525, 1.0);
    float occlusion = gstack.r;
    vec3 lit = calculate_lighting(cameraPosition, diffuseColor.rgb, pos, normal, metalnessFactor, roughness, occlusion);
    if (any(greaterThan(iridescentSpecular, vec3(0.0))))
    {
        // A metal of the iridescent color reflects only: its specular alone.
        lit += calculate_lighting(cameraPosition, iridescentSpecular, pos, normal, 1.0, roughness, occlusion);
    }
    // Cloth fuzz (the dye's advanced y): a grazing sheen of the fabric's own
    // color, brightest where the surface turns away from the eye. Not in the
    // original, which only folds fuzz into the roughness.
    float grazing = 1.0 - saturate(dot(normal, normalize(cameraPosition - pos)));
    vec3 sheen = fuzz * dyemask * pow(grazing, 3.0) * mix(diffuseColor.rgb, vec3(1.0), 0.35) * occlusion;
    outColor.rgb = emissive + (lit + sheen) * screen_occlusion();
    outColor.rgb = tone_mapping(outColor.rgb * EXPOSURE);
    outColor.rgb = color_mapping(outColor.rgb);
    outColor.a = transparency;
}
