// `game_opaque.frag`: the G-buffer decoded as the game's deferred shading
// does, then lit by the studio.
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

    // The dyes' iridescence rows are out of this spike: the helmet's o0.w
    // stays below one half, and a row mask does not fit the studio block.
    vec3 diffuse = albedo;
    vec3 view_dir = normalize(studio.eye.xyz - pos);
    vec3 lit = vec3(0.0);
    if (studio.params.x > 0.5)
    {
        vec3 key_dir = normalize(-studio.key.xyz);
        vec3 fill_dir = normalize(-studio.fill.xyz);
        vec3 rim0_dir = normalize(-studio.rim0.xyz);
        vec3 rim1_dir = normalize(-studio.rim1.xyz);
        lit += direct_light(normal, view_dir, key_dir, diffuse, studio.key_color.rgb * studio.key.w, metal, roughness);
        lit += direct_light(normal, view_dir, fill_dir, diffuse, studio.fill_color.rgb * studio.fill.w, metal, roughness);
        lit += direct_light(normal, view_dir, rim0_dir, diffuse, studio.rim_color.rgb * studio.rim0.w, metal, roughness);
        lit += direct_light(normal, view_dir, rim1_dir, diffuse, studio.rim_color.rgb * studio.rim1.w, metal, roughness);
        vec3 hemi = mix(vec3(0.10, 0.10, 0.11), vec3(0.42, 0.46, 0.54), normal.y * 0.5 + 0.5);
        vec3 f0 = mix(vec3(0.04), diffuse, metal);
        vec3 ambient = diffuse * (1.0 - metal) * hemi * occlusion
            + f0 * (1.0 - roughness) * 0.35 * occlusion;
        lit += ambient * studio.ambient.w;
    }
    else
    {
        vec3 key_dir = normalize(vec3(0.55, 0.75, 0.6));
        vec3 fill_dir = normalize(vec3(-0.7, 0.2, 0.5));
        vec3 rim_dir = normalize(vec3(-0.2, 0.45, -0.85));
        lit += direct_light(normal, view_dir, key_dir, diffuse, vec3(1.0, 0.96, 0.9) * 2.6, metal, roughness);
        lit += direct_light(normal, view_dir, fill_dir, diffuse, vec3(0.55, 0.68, 0.9) * 0.9, metal, roughness);
        lit += direct_light(normal, view_dir, rim_dir, diffuse, vec3(0.9, 0.95, 1.0) * 1.3, metal, roughness);
        vec3 hemi = mix(vec3(0.10, 0.10, 0.11), vec3(0.42, 0.46, 0.54), normal.y * 0.5 + 0.5);
        vec3 f0 = mix(vec3(0.04), diffuse, metal);
        lit += diffuse * (1.0 - metal) * hemi * occlusion + f0 * (1.0 - roughness) * 0.35 * occlusion;
    }

    float occlusion_screen = studio.effects.y > 0.5 ? screen_occlusion() : 1.0;
    // The game's exposure of emission (cb13[1].x × cb13[1].w there).
    vec3 color = (albedo * emission * studio.params.w + lit) * occlusion_screen;
    outColor = vec4(tone_map(color), 1.0);
}
