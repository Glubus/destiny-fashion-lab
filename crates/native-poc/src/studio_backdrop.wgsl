// Full-screen studio vignette behind everything, from `backdrop.frag`: light
// behind the guardian, dark at the edges. Display colours, no tone mapping.

@group(0) @binding(0) var<uniform> studio: Studio;

struct Fullscreen {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Fullscreen {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    var out: Fullscreen;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x, y) * 0.5 + 0.5;
    return out;
}

@fragment
fn fs(input: Fullscreen) -> @location(0) vec4<f32> {
    let offset = (input.uv - vec2<f32>(0.5, 0.6)) * vec2<f32>(studio.screen.x, 1.0);
    let t = smoothstep(0.0, 1.0, length(offset * vec2<f32>(0.8, 1.0)) / 0.9);
    let color = mix(studio.center.rgb, studio.edge.rgb, t);
    // Dither, half a level of the display: the target encodes sRGB, which
    // would magnify a linear half-level to three levels in the dark.
    let noise = fract(sin(dot(input.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    return vec4<f32>(color + (noise - 0.5) / 512.0, 1.0);
}
