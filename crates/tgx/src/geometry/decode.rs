//! Decodes the render meshes of a geometry container.

use super::{
    DecodeOptions, DyeTarget, Lod, Mesh, Part, Vertices,
    metadata::{RenderMeshData, RenderMetadata, StagePartData},
    primitive::{Primitive, read_indices, triangulate},
    stages::Stages,
    vertex::decode_vertices,
};
use crate::{Container, Error};

/// Decodes every render mesh of a geometry container.
///
/// # Errors
/// A file named by the metadata is missing or shorter than declared, or a
/// vertex attribute type is unknown.
pub fn decode_geometry(
    container: &Container<'_>,
    metadata: &RenderMetadata,
    options: &DecodeOptions,
) -> Result<Vec<Mesh>, Error> {
    let filter = PartFilter::new(options);
    metadata
        .render_model
        .render_meshes
        .iter()
        .map(|mesh| decode_mesh(container, mesh, &filter))
        .collect()
}

/// [`DecodeOptions`] in the form the part loop tests.
#[derive(Debug, Clone, Copy)]
struct PartFilter {
    lod: Lod,
    stages: Stages,
}

impl PartFilter {
    fn new(options: &DecodeOptions) -> Self {
        Self {
            lod: options.lod,
            stages: Stages::from_list(&options.render_stages),
        }
    }

    /// Whether a part drawn in `stages` is kept (port of
    /// `filterDestiny2StagePartsToRender`).
    fn keeps(&self, part: &StagePartData, stages: Stages) -> bool {
        self.lod.draws(part.lod_category.value) && part.flags != 0 && stages.intersects(self.stages)
    }
}

fn decode_mesh(
    container: &Container<'_>,
    mesh: &RenderMeshData,
    filter: &PartFilter,
) -> Result<Mesh, Error> {
    let vertices = decode_vertices(container, mesh)?;
    let indices = read_indices(container, mesh)?;
    let parts = mesh
        .stage_part_list
        .iter()
        .zip(Stages::of_parts(mesh))
        .enumerate()
        .filter(|(_, (part, stages))| filter.keeps(part, *stages))
        .map(|(index, (part, stages))| build_part(index, part, stages, &indices, &vertices))
        .collect();
    Ok(Mesh {
        vertices,
        parts,
        bounding_volume: mesh.bounding_volume,
    })
}

fn build_part(
    index: usize,
    part: &StagePartData,
    stages: Stages,
    indices: &[u16],
    vertices: &Vertices,
) -> Part {
    let primitive = Primitive::from_type(part.primitive_type);
    let range = part.start_index..part.start_index.saturating_add(part.index_count);
    Part {
        index,
        start_index: part.start_index,
        index_count: part.index_count,
        triangles: triangulate(indices, range, primitive, vertices.len()),
        dye: DyeTarget::from_change_color_index(part.gear_dye_change_color_index),
        shader_type: part.shader.as_ref().map(|s| s.kind),
        static_textures: part
            .shader
            .as_ref()
            .map(|s| s.static_textures.clone())
            .unwrap_or_default(),
        variant_shader_index: part.variant_shader_index,
        flags: part.flags,
        render_stages: stages.to_vec(),
        double_sided: primitive == Primitive::TriangleList,
    }
}
