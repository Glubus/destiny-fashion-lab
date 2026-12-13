//! Stage parts: ranges of the index buffer drawn with one shader.

use serde::Deserialize;

/// One stage part of a render mesh.
#[derive(Debug, Clone, Deserialize)]
pub struct StagePartData {
    /// Shader drawing the part, if any.
    pub shader: Option<ShaderData>,
    /// Shader variant, `-1` for none.
    pub variant_shader_index: i32,
    /// First index of the part in the index buffer.
    pub start_index: usize,
    /// Number of indices of the part.
    pub index_count: usize,
    /// Render flags; parts with none are not drawn.
    pub flags: u32,
    /// Which dye colors the part, see [`crate::DyeTarget`].
    pub gear_dye_change_color_index: u32,
    /// `3` triangle list, `5` triangle strip.
    pub primitive_type: u32,
    /// Levels of detail drawing the part.
    pub lod_category: LodCategory,
}

/// The shader of a stage part.
#[derive(Debug, Clone, Deserialize)]
pub struct ShaderData {
    /// Shader type.
    #[serde(rename = "type")]
    pub kind: i32,
    /// Textures the shader always samples, by name in the texture containers.
    #[serde(default)]
    pub static_textures: Vec<String>,
}

/// A `lod_category`, e.g. value 2 for `_lod_category_012`.
#[derive(Debug, Clone, Deserialize)]
pub struct LodCategory {
    /// Category value, see [`crate::Lod`].
    pub value: u32,
    /// Category name.
    pub name: String,
}
