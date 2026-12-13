// 5 × 5 box blur of the raw occlusion.

uniform vec2 resolution;

in vec2 uvs;

layout (location = 0) out vec4 outColor;

void main()
{
    vec2 texel = 1.0 / resolution;
    float sum = 0.0;
    for (int x = -2; x <= 2; x++) {
        for (int y = -2; y <= 2; y++) {
            sum += sample_color(uvs + vec2(float(x), float(y)) * texel).r;
        }
    }
    outColor = vec4(vec3(sum / 25.0), 1.0);
}
