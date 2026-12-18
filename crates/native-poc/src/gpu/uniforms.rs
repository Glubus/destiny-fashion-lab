//! The uniform blocks the gear shader reads, as `scene.wgsl` and
//! `bones.wgsl` declare them.

use bytemuck::{Pod, Zeroable};

use crate::item::MAX_BONES;
use crate::math::Camera;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct DyeLayerUniform {
    color: [f32; 4],
    emissive: [f32; 4],
    params: [f32; 4],
    advanced: [f32; 4],
    detail_diffuse: [f32; 4],
    detail_normal: [f32; 4],
    wear_remap: [f32; 4],
    worn_color: [f32; 4],
    worn_params: [f32; 4],
    roughness_remap: [f32; 4],
    worn_roughness_remap: [f32; 4],
}

impl CameraUniform {
    /// The camera's matrix and eye for a target of `aspect`.
    pub(super) fn new(camera: &Camera, aspect: f32) -> Self {
        let eye = camera.eye();
        Self {
            view_proj: camera.view_proj(aspect),
            eye: [eye[0], eye[1], eye[2], 1.0],
        }
    }
}

impl From<tgx::DyeLayer> for DyeLayerUniform {
    fn from(layer: tgx::DyeLayer) -> Self {
        let vec3 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        Self {
            color: vec3(layer.color),
            emissive: vec3(layer.emissive_color),
            params: layer.params,
            advanced: layer.advanced_params,
            detail_diffuse: layer.detail_diffuse_transform,
            detail_normal: layer.detail_normal_transform,
            wear_remap: layer.wear_remap,
            worn_color: vec3(layer.worn_color),
            worn_params: layer.worn_params,
            roughness_remap: layer.roughness_remap,
            worn_roughness_remap: layer.worn_roughness_remap,
        }
    }
}

/// The bone matrices of the frame, as `bones.wgsl` declares them.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct BonesUniform {
    pub(super) matrices: [[[f32; 4]; 4]; MAX_BONES],
    pub(super) count: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct MaterialUniform {
    pub(super) layers: [DyeLayerUniform; 6],
    pub(super) flags: [f32; 4],
    /// Rows of the iridescence lookup that hold data, a bit per id.
    pub(super) iridescence_rows: [u32; 4],
    /// x: iridescence on, y: plate-less (undyed) shading, z: sheet,
    /// w: self-shadow eligible.
    pub(super) options: [f32; 4],
    /// Batch id, for the flat id map of the audit.
    pub(super) debug_id: [f32; 4],
}

/// The clip's bone matrices at `time`, in the layout the shader reads.
pub(super) fn pose_uniform(skeleton: &tgx::Skeleton, clip: &tgx::Clip, time: f32) -> BonesUniform {
    let locals = clip.at(time);
    let rig = viewer::Rig::animated(skeleton, &locals);
    rig_uniform(&rig)
}

/// A rig's matrices in the layout the shader reads.
pub(super) fn rig_uniform(rig: &viewer::Rig) -> BonesUniform {
    let mut uniform = BonesUniform {
        matrices: [[[0.0; 4]; 4]; MAX_BONES],
        count: [0; 4],
    };
    let count = rig.matrices().len().min(MAX_BONES);
    for (index, matrix) in rig.matrices().iter().take(count).enumerate() {
        uniform.matrices[index] = [
            matrix.x.into(),
            matrix.y.into(),
            matrix.z.into(),
            matrix.w.into(),
        ];
    }
    uniform.count[0] = u32::try_from(count).expect("few bones");
    uniform
}
