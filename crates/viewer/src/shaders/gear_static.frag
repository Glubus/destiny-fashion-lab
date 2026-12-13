// Parts textured by name rather than by plates (gloves, collar): diffuse,
// normal map, and metalness / roughness / cavity in r / g / b. Undyed.

uniform vec3 cameraPosition;

void main()
{
    vec4 diff = texture(diffuseMap, uvs);
    diff.rgb = srgbToLinear(diff.rgb);
    vec3 mrc = texture(gearstack, uvs).rgb;

    vec3 normal = normalize(gl_FrontFacing ? nor : -nor);
    vec3 tangent = normalize(gl_FrontFacing ? tang : -tang);
    vec3 bitangent = normalize(gl_FrontFacing ? bitang : -bitang);
    mat3 tbn = mat3(tangent, bitangent, normal);
    normal = normalize(tbn * (texture(normalMap, uvs).xyz * 2.0 - 1.0));

    float roughness = clamp(mrc.g, 0.0525, 1.0);
    outColor.rgb = calculate_lighting(cameraPosition, diff.rgb, pos, normal, mrc.r, roughness, mrc.b) * screen_occlusion();
    outColor.rgb = tone_mapping(outColor.rgb * EXPOSURE);
    outColor.rgb = color_mapping(outColor.rgb);
    outColor.a = 1.0;
}
