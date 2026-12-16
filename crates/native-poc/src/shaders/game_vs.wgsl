// The vertex stage of the game-material pipeline: the gear's skinning and
// camera (`scene.wgsl`), bound in the game material's own group so one
// pipeline carries the game's pixel shader.
struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
};

@group(0) @binding(41) var<uniform> camera: Camera;
@group(0) @binding(42) var<uniform> bones: Bones;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) uv2: vec2<f32>,
    @location(5) slot: f32,
    @location(6) bones_of_vertex: vec4<u32>,
    @location(7) weights: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) uv2: vec2<f32>,
    @location(5) slot: f32,
};

@vertex
fn vs(v: VertexInput) -> VertexOutput {
    var skinned = Skinned(v.position, v.normal, v.tangent);
    let total = v.weights.x + v.weights.y + v.weights.z + v.weights.w;
    if bones.count.x > 0u && total > 0.0 {
        var skin = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        for (var i = 0u; i < 4u; i = i + 1u) {
            let weight = v.weights[i];
            let bone = v.bones_of_vertex[i];
            if weight > 0.0 && bone < bones.count.x {
                skin += bones.matrices[bone] * weight;
            }
        }
        skinned.position = (skin * vec4<f32>(v.position, 1.0)).xyz;
        skinned.normal = normalize((skin * vec4<f32>(v.normal, 0.0)).xyz);
        skinned.tangent = vec4<f32>((skin * vec4<f32>(v.tangent.xyz, 0.0)).xyz, v.tangent.w);
    }
    var o: VertexOutput;
    o.clip = camera.view_proj * vec4<f32>(skinned.position, 1.0);
    o.world = skinned.position;
    o.normal = skinned.normal;
    o.tangent = skinned.tangent;
    o.uv = v.uv;
    o.uv2 = v.uv2;
    o.slot = v.slot;
    return o;
}
