//! Decodes the render meshes of a geometry container.

use super::{
    DecodeOptions, DyeTarget, Lod, Mesh, Part, Vertices,
    metadata::{RenderMeshData, RenderMetadata, StagePartData},
    primitive::{Primitive, read_indices, triangulate},
    stages::Stages,
    vertex::decode_vertices,
};
use crate::{Container, Error, Game};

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
    game: Game,
}

impl PartFilter {
    fn new(options: &DecodeOptions) -> Self {
        Self {
            lod: options.lod,
            stages: Stages::from_list(&options.render_stages),
            game: options.game,
        }
    }

    /// Whether a part drawn in `stages` is kept (port of
    /// `filterDestiny2StagePartsToRender`). Destiny 1 parts are drawn
    /// whatever their flags: most of its armor has none.
    fn keeps(&self, part: &StagePartData, stages: Stages) -> bool {
        let flagged = part.flags != 0 || self.game == Game::Destiny1;
        self.lod.draws(part.lod_category.value) && flagged && stages.intersects(self.stages)
    }
}

fn decode_mesh(
    container: &Container<'_>,
    mesh: &RenderMeshData,
    filter: &PartFilter,
) -> Result<Mesh, Error> {
    let mut vertices = decode_vertices(container, mesh, filter.game)?;
    let indices = read_indices(container, mesh)?;
    let parts: Vec<Part> = mesh
        .stage_part_list
        .iter()
        .zip(Stages::of_parts(mesh))
        .enumerate()
        .filter(|(_, (part, stages))| filter.keeps(part, *stages))
        .map(|(index, (part, stages))| build_part(index, part, stages, &indices, &vertices))
        .collect();
    if filter.game == Game::Destiny1 {
        dye_vertices_by_part(&mut vertices, &parts);
    }
    Ok(Mesh {
        vertices,
        parts,
        bounding_volume: mesh.bounding_volume,
    })
}

/// Gives the vertices of each part the dye slot of the part: Destiny 1
/// normals carry none, its parts name their dye instead. A vertex shared by
/// parts of different dyes keeps the last one's.
fn dye_vertices_by_part(vertices: &mut Vertices, parts: &[Part]) {
    for part in parts {
        let slot = part.dye.vertex_slot();
        for &vertex in &part.triangles {
            vertices.dye_slots[vertex as usize] = slot;
        }
    }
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn part(flags: u32, lod: u32) -> StagePartData {
        serde_json::from_value(json!({
            "variant_shader_index": -1,
            "start_index": 0,
            "index_count": 3,
            "flags": flags,
            "gear_dye_change_color_index": 0,
            "primitive_type": 3,
            "lod_category": { "value": lod, "name": "_lod_category_0" },
        }))
        .expect("stage part")
    }

    fn filter(game: Game) -> PartFilter {
        PartFilter::new(&DecodeOptions {
            game,
            ..DecodeOptions::default()
        })
    }

    #[test]
    fn destiny1_keeps_unflagged_parts_but_not_other_stages_or_lods() {
        let gbuffer = Stages::from_list(&[0]);
        let (d1, d2) = (filter(Game::Destiny1), filter(Game::Destiny2));
        assert!(d1.keeps(&part(0, 0), gbuffer));
        assert!(!d2.keeps(&part(0, 0), gbuffer));
        assert!(d2.keeps(&part(2, 0), gbuffer));
        // Shadow stage, and a coarse level of detail.
        assert!(!d1.keeps(&part(0, 0), Stages::from_list(&[3])));
        assert!(!d1.keeps(&part(0, 8), gbuffer));
    }

    #[test]
    fn destiny1_vertices_take_the_dye_of_their_part() {
        let mut vertices = Vertices {
            dye_slots: vec![0; 4],
            ..Vertices::default()
        };
        let target = DyeTarget::from_change_color_index;
        let parts =
            [(vec![0, 1, 2], target(3)), (vec![3, 2, 1], target(4))].map(|(triangles, dye)| Part {
                index: 0,
                start_index: 0,
                index_count: 3,
                triangles,
                dye,
                shader_type: None,
                static_textures: Vec::new(),
                variant_shader_index: -1,
                flags: 0,
                render_stages: vec![0],
                double_sided: false,
            });
        dye_vertices_by_part(&mut vertices, &parts);
        assert_eq!(vertices.dye_slots, [3, 4, 4, 4]);
    }
}
