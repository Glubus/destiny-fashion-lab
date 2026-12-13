// createDestiny2EmissiveMaterial: additive glow of transparent parts; with
// `glowOverride`, createOverridenEmissiveMaterial: a texture the part names
// is the glow, streaked by the noise texture it names (`glowMask`).

uniform sampler2D patternMap;
uniform sampler2D glowMask;
uniform int glowOverride;

void main()
{
    vec4 diff = texture(diffuseMap, uvs);
    diff.rgb = srgbToLinear(diff.rgb);
    vec4 gstack = texture(gearstack, uvs);

    float transparency = useGstackTransparency == 0 ? 1.0 : saturate(gstack.b * 7.96875);
    float isAlphaCutoutMode = step(0.00001, alphaClipThreshold);
    float blendPixelVisible = step(0.00001, transparency);
    float cutoutPixelVisible = step(alphaClipThreshold, transparency);
    float pixelVisible = mix(blendPixelVisible, cutoutPixelVisible, isAlphaCutoutMode);
    transparency = mix(transparency, 1.0, isAlphaCutoutMode) * pixelVisible;

    int layer = dyeLayer();
    vec3 selectedEmissiveColor = layer >= 0 ? dyeEmissiveColor[layer] : vec3(0.0);

    if (glowOverride != 0)
    {
        vec3 glow = srgbToLinear(texture(patternMap, uvs).rgb);
        outColor.rgb = glow * texture(glowMask, uvs2).r;
    }
    else
    {
        outColor.rgb = diff.rgb * glow_color(selectedEmissiveColor);
    }
    outColor.rgb = tone_mapping(outColor.rgb * EXPOSURE);
    outColor.rgb = color_mapping(outColor.rgb);
    // The original blends with three.js' AdditiveBlending (source times its
    // alpha, plus the target); three-d's ADD ignores alpha: premultiply.
    outColor.rgb *= transparency;
    outColor.a = transparency;
}
