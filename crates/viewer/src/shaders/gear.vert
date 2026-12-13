// Mesh vertex shader of three-d (mesh.vert) plus the gear attributes:
// detail UVs (uv2), the per-vertex dye slot, the data-driven color the
// game's shaders read (TEXCOORD8 there), and skinning (pose.rs).

uniform mat4 viewProjection;
uniform mat4 modelMatrix;
uniform mat4 normalMatrix;

// One row per bone, one texel per matrix column; no bones at rest.
uniform sampler2D boneMatrices;
uniform int boneCount;

in vec3 position;
in vec3 normal;
in vec4 tangent;
in vec2 uv_coordinates;
in vec2 uv2;
in float slot;
in vec4 color;
in vec4 bones;
in vec4 weights;

out vec3 pos;
out vec3 nor;
out vec3 tang;
out vec3 bitang;
out vec2 uvs;
out vec2 uvs2;
out float vSlot;
out vec4 vColor;

// A bone the skeleton lacks stays put.
mat4 bone_matrix(float index)
{
    int row = int(index + 0.5);
    if (row >= boneCount) {
        return mat4(1.0);
    }
    return mat4(
        texelFetch(boneMatrices, ivec2(0, row), 0),
        texelFetch(boneMatrices, ivec2(1, row), 0),
        texelFetch(boneMatrices, ivec2(2, row), 0),
        texelFetch(boneMatrices, ivec2(3, row), 0)
    );
}

// Weighted blend of the vertex's bones; weights are normalized, and a
// vertex without weight stays put.
mat4 skin_matrix()
{
    float total = weights.x + weights.y + weights.z + weights.w;
    if (boneCount == 0 || total <= 1e-6) {
        return mat4(1.0);
    }
    mat4 blended = weights.x * bone_matrix(bones.x);
    blended += weights.y * bone_matrix(bones.y);
    blended += weights.z * bone_matrix(bones.z);
    blended += weights.w * bone_matrix(bones.w);
    return blended / total;
}

void main()
{
    mat4 skin = skin_matrix();
    vec4 worldPosition = modelMatrix * skin * vec4(position, 1.0);
    gl_Position = viewProjection * worldPosition;
    pos = worldPosition.xyz / worldPosition.w;

    mat3 normalMat = mat3(normalMatrix) * mat3(skin);
    nor = normalize(normalMat * normal);
    tang = normalize(normalMat * tangent.xyz);
    bitang = normalize(cross(nor, tang) * tangent.w);

    uvs = uv_coordinates;
    uvs2 = uv2;
    vSlot = slot;
    vColor = color;
}
