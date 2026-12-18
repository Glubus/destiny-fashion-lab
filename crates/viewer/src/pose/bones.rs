//! The bone matrices the vertex shader reads.

use std::{cell::RefCell, rc::Rc};

use three_d::{Context, Interpolation, Mat4, Program, SquareMatrix, Texture2D, Wrapping};

use super::Rig;

/// The bone matrices the vertex shader reads: one row per bone, one texel
/// per matrix column. Shared by every part of a scene.
pub(crate) struct BoneTexture {
    texture: Texture2D,
    /// 0 for the rest pose: the shader then skips skinning.
    count: i32,
}

pub(crate) type SharedBones = Rc<RefCell<BoneTexture>>;

impl BoneTexture {
    /// The rest pose.
    pub(crate) fn new(context: &Context) -> Self {
        Self {
            texture: bone_texture(context, &[Mat4::identity()]),
            count: 0,
        }
    }

    pub(crate) fn set(&mut self, context: &Context, rig: Option<&Rig>) {
        // A weapon's own bones are not the guardian's: weapons are mounted
        // whole (`render::Placement::Mounted`), never skinned.
        match rig.map(Rig::matrices).filter(|m| !m.is_empty()) {
            Some(matrices) => {
                self.texture = bone_texture(context, matrices);
                self.count = i32::try_from(matrices.len()).expect("a few dozen bones");
            }
            None => self.count = 0,
        }
    }

    pub(crate) fn use_uniforms(&self, program: &Program) {
        if program.requires_uniform("boneMatrices") {
            program.use_texture("boneMatrices", &self.texture);
            program.use_uniform("boneCount", self.count);
        }
    }
}

fn bone_texture(context: &Context, matrices: &[Mat4]) -> Texture2D {
    // three-d uploads rows bottom-up: reversed, bone `i` is row `i` for
    // `texelFetch`.
    let data = matrices
        .iter()
        .rev()
        .flat_map(|m| [m.x, m.y, m.z, m.w].map(Into::into))
        .collect();
    Texture2D::new(
        context,
        &three_d::CpuTexture {
            data: three_d::TextureData::RgbaF32(data),
            width: 4,
            height: u32::try_from(matrices.len()).expect("a few dozen bones"),
            min_filter: Interpolation::Nearest,
            mag_filter: Interpolation::Nearest,
            mipmap: None,
            wrap_s: Wrapping::ClampToEdge,
            wrap_t: Wrapping::ClampToEdge,
            ..Default::default()
        },
    )
}
