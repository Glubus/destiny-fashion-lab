// Ambient occlusion from depth: rebuilds each pixel's view-space position
// and normal, then counts how many points of a hemisphere around it lie
// behind the visible surface.

uniform vec2 resolution;
uniform float aspect;
uniform float tanHalfFov;
uniform float zNear;
uniform float zFar;
uniform float radius;
uniform int samples;
// The projection shift the canvas shows: where the camera's top-left
// corner lands (y down) and how much the image is scaled.
uniform vec2 viewOffset;
uniform float viewScale;

in vec2 uvs;

layout (location = 0) out vec4 outColor;

// The camera's own uv for a pixel of the shifted image; uv goes bottom up.
vec2 camera_uv(vec2 uv)
{
    return vec2((uv.x - viewOffset.x) / viewScale,
                (uv.y + viewOffset.y + viewScale - 1.0) / viewScale);
}

vec3 view_position(vec2 uv)
{
    float z = sample_depth(uv) * 2.0 - 1.0;
    float distance = 2.0 * zNear * zFar / (zFar + zNear - z * (zFar - zNear));
    vec2 ndc = camera_uv(uv) * 2.0 - 1.0;
    return vec3(ndc * vec2(tanHalfFov * aspect, tanHalfFov) * distance, -distance);
}

void main()
{
    if (sample_depth(uvs) >= 1.0) {
        outColor = vec4(1.0);
        return;
    }
    vec3 position = view_position(uvs);

    // Normal from the neighbors on the same surface: the nearer one in
    // depth on each axis, so silhouettes do not bend it.
    vec2 texel = 1.0 / resolution;
    vec3 right = view_position(uvs + vec2(texel.x, 0.0)) - position;
    vec3 left = position - view_position(uvs - vec2(texel.x, 0.0));
    vec3 up = view_position(uvs + vec2(0.0, texel.y)) - position;
    vec3 down = position - view_position(uvs - vec2(0.0, texel.y));
    vec3 dx = abs(right.z) < abs(left.z) ? right : left;
    vec3 dy = abs(up.z) < abs(down.z) ? up : down;
    vec3 normal = normalize(cross(dx, dy));

    // Interleaved gradient noise turns the kernel per pixel; the blur pass
    // averages the pattern out.
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    float angle = noise * 6.2831853;
    vec3 random = vec3(cos(angle), sin(angle), 0.0);
    vec3 tangent = normalize(random - normal * dot(random, normal));
    mat3 tbn = mat3(tangent, cross(normal, tangent), normal);

    float occlusion = 0.0;
    for (int i = 0; i < samples; i++) {
        float t = (float(i) + 0.5) / float(samples);
        // Golden-angle spiral over the hemisphere, denser near the center.
        float cosTheta = 1.0 - t;
        float sinTheta = sqrt(1.0 - cosTheta * cosTheta);
        float phi = float(i) * 2.39996323;
        vec3 direction = vec3(sinTheta * cos(phi), sinTheta * sin(phi), cosTheta);
        vec3 point = position + tbn * direction * radius * mix(0.15, 1.0, t * t);

        vec2 camera = point.xy / (-point.z * vec2(tanHalfFov * aspect, tanHalfFov)) * 0.5 + 0.5;
        vec2 uv = vec2(camera.x * viewScale + viewOffset.x,
                       1.0 - viewScale + camera.y * viewScale - viewOffset.y);
        float surface = view_position(uv).z;
        float inRange = smoothstep(0.0, 1.0, radius / abs(position.z - surface));
        occlusion += (surface >= point.z + 0.005 ? 1.0 : 0.0) * inRange;
    }
    // Raised to a power: the raw ratio leaves creases barely darker.
    outColor = vec4(vec3(pow(1.0 - occlusion / float(samples), 2.5)), 1.0);
}
