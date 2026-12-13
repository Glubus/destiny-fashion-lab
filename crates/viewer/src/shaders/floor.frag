// Matte floor lit by the scene lights (key light shadow included), faded
// out with the distance to the guardian's feet.

uniform vec3 cameraPosition;
uniform vec3 albedo;
uniform float radius;
// Screen-space ambient occlusion (ssao.rs): contact shadows.
uniform sampler2D ssaoMap;
uniform vec2 ssaoResolution;

in vec3 pos;

layout (location = 0) out vec4 outColor;

void main()
{
    float distance = length(pos.xz) / radius;
    float fade = 1.0 - smoothstep(0.15, 0.75, distance);
    float occlusion = texture(ssaoMap, gl_FragCoord.xy / ssaoResolution).r;
    vec3 color = calculate_lighting(cameraPosition, albedo, pos, vec3(0.0, 1.0, 0.0), 0.0, 0.85, 1.0) * occlusion;
    color = tone_mapping(color);
    color = color_mapping(color);
    outColor = vec4(color, fade);
}
