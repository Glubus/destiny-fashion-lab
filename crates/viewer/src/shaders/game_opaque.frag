
// The G-buffer the shader wrote, decoded as the game's deferred shading
// does (technique 80C0D035), then lit by the studio like the other parts.

// The game's exposure of emission (cb13[1].x × cb13[1].w there).
uniform float gameExposure;

// Screen-space ambient occlusion of this pixel (ssao.rs).
uniform sampler2D ssaoMap;
uniform vec2 ssaoResolution;

// The iridescence lookup, when `useIridescence`: a row per id, across the
// squared cosine of the view angle; the rows it knows are the set bits
// (bit `id % 32` of word `id / 32`).
uniform sampler2D iridescenceLookup;
uniform int useIridescence;
uniform uint iridescenceRows[4];

float screen_occlusion()
{
    return mix(1.0, texture(ssaoMap, gl_FragCoord.xy / ssaoResolution).r, 0.85);
}

void main()
{
    game_inputs();
    game_pixel();

    // o1: the normal, scaled by 0.75 + 0.25 × smoothness.
    vec3 encoded = o1.xyz * 2.0 - 1.0;
    float len = length(encoded);
    vec3 normal = len > 1e-5 ? viewer_axes(encoded / len) : normalize(nor);
    float smoothness = saturate(len * 4.0 - 3.0);
    float roughness = clamp(1.0 - smoothness, 0.0525, 1.0);
    vec3 albedo = saturate(o0.rgb);
    float metal = saturate(o2.x);
    // o2.y: cavity below one half, emission above.
    float occlusion = saturate(o2.y * 2.0);
    float emission = max(exp2(saturate(2.0 * o2.y - 1.0078431) * 13.0 - 7.0) - 0.0078125, 0.0);

    // o0.w above one half: the row of the iridescence lookup, whose color
    // squared is the specular color and whose alpha squared dims the albedo.
    vec3 iridescentSpecular = vec3(0.0);
    vec3 diffuse = albedo;
    if (useIridescence != 0 && o0.w > 0.5)
    {
        float row = saturate((o0.w * 255.0 - 127.5) * 0.0078125);
        int id = int(row * 128.0);
        if (id < 128 && (iridescenceRows[id / 32] & (1u << uint(id % 32))) != 0u)
        {
            float nDotV = saturate(dot(normal, normalize(cameraPosition - pos)));
            vec4 iridescence = textureLod(iridescenceLookup, vec2(min(nDotV * nDotV, 1.0), row), 0.0);
            iridescence *= iridescence;
            diffuse *= iridescence.a;
            iridescentSpecular = max(iridescence.rgb - 0.04 * (1.0 - metal), 0.0);
        }
    }

    vec3 lit = calculate_lighting(cameraPosition, diffuse, pos, normal, metal, roughness, occlusion);
    if (any(greaterThan(iridescentSpecular, vec3(0.0))))
    {
        lit += calculate_lighting(cameraPosition, iridescentSpecular, pos, normal, 1.0, roughness, occlusion);
    }
    outColor.rgb = albedo * emission * gameExposure + lit * screen_occlusion();
    outColor.rgb = tone_mapping(outColor.rgb);
    outColor.rgb = color_mapping(outColor.rgb);
    outColor.a = 1.0;
}
