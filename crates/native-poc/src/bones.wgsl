// Bone matrices for skinning, shared by the gear and the shadow shaders.
// `MAX_BONES` must match `MAX_BONES` in `gpu.rs`: the guardian skeleton has
// 72 bones, as `viewer::pose` uploads them for the web viewer.

const MAX_BONES: u32 = 72u;

struct Bones {
    // Rest positions to posed ones, one matrix per bone, column-major.
    matrices: array<mat4x4<f32>, MAX_BONES>,
    // x: bones uploaded; 0 in the bind pose, when the vertex stays put.
    count: vec4<u32>,
};

/// A vertex carried by its bones, weights skinned. A vertex with no weight
/// keeps its rest position instead of collapsing to the origin.
struct Skinned {
    position: vec3<f32>,
    normal: vec3<f32>,
    tangent: vec4<f32>,
};
