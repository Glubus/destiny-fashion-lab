//! The metadata root and its render meshes.

use serde::Deserialize;

use super::{
    BoundingVolume, BufferData, IndexBufferData, LayoutDefinition, StagePartData, TexturePlate,
};
use crate::{Container, Error};

/// Name of the metadata file inside a geometry container.
const FILE_NAME: &str = "render_metadata.js";

/// The `render_metadata.js` file of a geometry container.
#[derive(Debug, Clone, Deserialize)]
pub struct RenderMetadata {
    /// The meshes to decode.
    pub render_model: RenderModel,
    /// Where the item's textures go on the plated atlases.
    #[serde(default)]
    pub texture_plates: Vec<TexturePlate>,
}

impl RenderMetadata {
    /// Reads `render_metadata.js` from a geometry container.
    ///
    /// # Errors
    /// [`Error::MissingFile`] or [`Error::Json`].
    pub fn from_container(container: &Container<'_>) -> Result<Self, Error> {
        Ok(serde_json::from_slice(container.require(FILE_NAME)?)?)
    }
}

/// The render meshes of a geometry container.
#[derive(Debug, Clone, Deserialize)]
pub struct RenderModel {
    /// One entry per mesh, decoded independently.
    pub render_meshes: Vec<RenderMeshData>,
}

/// One render mesh: vertex and index buffers, and the parts drawing them.
#[derive(Debug, Clone, Deserialize)]
pub struct RenderMeshData {
    /// Added to quantized positions after [`Self::position_scale`].
    pub position_offset: [f64; 3],
    /// Multiplies quantized positions.
    pub position_scale: [f64; 3],
    /// Scale x, scale y, offset x, offset y.
    pub texcoord0_scale_offset: [f64; 4],
    /// For each of the 24 render stages, the first stage part drawn in it;
    /// the stage's parts run to the next entry.
    pub stage_part_offsets: Vec<usize>,
    /// Triangle indices of every part.
    pub index_buffer: IndexBufferData,
    /// Vertex streams, each with the layout of the same position in
    /// [`LayoutDefinition::formats`].
    pub vertex_buffers: Vec<BufferData>,
    /// Per-vertex colors.
    pub data_driven_vertex_buffer: Option<BufferData>,
    /// Skin weights of vertices moved by several bones.
    pub single_pass_skin_vertex_buffer: Option<BufferData>,
    /// Parts drawing ranges of the index buffer.
    pub stage_part_list: Vec<StagePartData>,
    /// Attribute layouts of the vertex streams; only the first is used.
    pub stage_part_vertex_stream_layout_definitions: Vec<LayoutDefinition>,
    /// Bounds of the mesh in Bungie's axes.
    pub bounding_volume: Option<BoundingVolume>,
}
