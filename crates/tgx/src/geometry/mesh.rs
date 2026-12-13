//! Decoded meshes and the parts that draw them.

use super::{BoundingVolume, DyeTarget, Vertices};

/// One render mesh: shared vertices, and the parts that draw them.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Every vertex of the mesh, Y up.
    pub vertices: Vertices,
    /// Parts kept by the [`crate::DecodeOptions`].
    pub parts: Vec<Part>,
    /// In Bungie's space (Z up), unlike [`Vertices::positions`].
    pub bounding_volume: Option<BoundingVolume>,
}

/// A stage part kept for rendering, with its triangles.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Position in the render mesh's `stage_part_list`.
    pub index: usize,
    /// First index the part draws, as the metadata gives it.
    pub start_index: usize,
    /// Number of indices the part draws, as the metadata gives it.
    pub index_count: usize,
    /// Triangle list: three indices into [`Mesh::vertices`] per triangle.
    pub triangles: Vec<u32>,
    /// Dye coloring the part.
    pub dye: DyeTarget,
    /// Shader type, if the part has a shader.
    pub shader_type: Option<i32>,
    /// Textures the shader always samples.
    pub static_textures: Vec<String>,
    /// Shader variant, `-1` for none.
    pub variant_shader_index: i32,
    /// Render flags from the metadata.
    pub flags: u32,
    /// Render stages this part is drawn in, ascending.
    pub render_stages: Vec<u8>,
    /// Triangle lists are drawn double-sided, strips are not.
    pub double_sided: bool,
}
