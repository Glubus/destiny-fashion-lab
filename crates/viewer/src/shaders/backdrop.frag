// Studio vignette: an ellipse of light centered a little above the middle
// of the screen, fading to the edge color. Dithered against banding.

uniform vec3 centerColor;
uniform vec3 edgeColor;
uniform float aspect;

in vec2 uvs;

layout (location = 0) out vec4 outColor;

void main()
{
    vec2 offset = (uvs - vec2(0.5, 0.6)) * vec2(aspect, 1.0);
    float t = smoothstep(0.0, 1.0, length(offset * vec2(0.8, 1.0)) / 0.9);
    vec3 color = mix(centerColor, edgeColor, t);
    float noise = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    outColor = vec4(color + (noise - 0.5) / 255.0, 1.0);
}
