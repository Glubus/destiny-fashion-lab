// The studio's uniform block, shared by the gear, backdrop, floor and shadow
// shaders. Directions are where the light travels, as `viewer::studio`.

struct Studio {
    light_view_proj: mat4x4<f32>,
    // Direction and intensity of the key light.
    key: vec4<f32>,
    key_color: vec4<f32>,
    fill: vec4<f32>,
    fill_color: vec4<f32>,
    // The two rim lights, their direction with intensity in w.
    rim0: vec4<f32>,
    rim1: vec4<f32>,
    rim_color: vec4<f32>,
    // Environment colour and intensity.
    ambient: vec4<f32>,
    eye: vec4<f32>,
    // x: studio on, y: environment mip levels, z: floor radius, w: exposure.
    params: vec4<f32>,
    // Backdrop colours, linear (the target encodes sRGB).
    center: vec4<f32>,
    edge: vec4<f32>,
    // x: aspect, y: floor centre x, z: floor y, w: floor centre z.
    screen: vec4<f32>,
    // x: self-shadow on, y: occlusion on, z, w: unused.
    effects: vec4<f32>,
};
