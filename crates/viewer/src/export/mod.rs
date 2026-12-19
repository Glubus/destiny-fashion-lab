//! A glTF binary (`.glb`) of what the scene shows: one node per armor
//! piece, one primitive per part, the guardian's pose baked into the
//! vertices, each part with the color of its dye. Textures are left out:
//! the game paints its gear with several composed layers that no glTF
//! material holds; the meshes keep their UVs for whoever paints them.

mod glb;
mod skin;

use std::collections::HashSet;

use serde_json::{Value, json};
use tgx::{DyeSource, Part, PartKey, resolve_dyes};
use three_d::Mat4;

use crate::load::LoadedItem;
use glb::{Buffer, pack};

/// Color of a part whose dye is unknown: plain gray.
const FALLBACK_COLOR: [f32; 4] = [0.6, 0.6, 0.6, 1.0];

/// A piece to export: its item, the shader that dyes it, and the parts
/// the scene shows of it.
pub(crate) struct Piece<'a> {
    pub(crate) name: &'static str,
    pub(crate) item: &'a LoadedItem,
    pub(crate) shader: Option<&'a LoadedItem>,
    pub(crate) shown: &'a HashSet<PartKey>,
}

/// One material: a dye color on a side.
#[derive(Debug, Clone, PartialEq)]
struct Material {
    name: String,
    color: [f32; 4],
    double_sided: bool,
}

/// The `.glb` of `pieces`, posed by `bones` (the matrix of each bone, in
/// skeleton order) unless it is `None`, the rest pose the armor is modeled
/// in.
pub(crate) fn glb(pieces: &[Piece<'_>], bones: Option<&[Mat4]>) -> Vec<u8> {
    let mut buffer = Buffer::default();
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    let mut materials: Vec<Material> = Vec::new();
    for piece in pieces {
        let dyes = resolve_dyes(
            DyeSource {
                gear: &piece.item.gear,
                channels: &piece.item.dye_slots,
            },
            piece.shader.map(|shader| DyeSource {
                gear: &shader.gear,
                channels: &shader.dye_slots,
            }),
        );
        let mut primitives = Vec::new();
        for geometry in &piece.item.geometries {
            for mesh in &geometry.meshes {
                let parts: Vec<&Part> = mesh
                    .parts
                    .iter()
                    .filter(|part| {
                        !part.triangles.is_empty()
                            && piece.shown.contains(&PartKey {
                                pattern: geometry.pattern,
                                start_index: part.start_index,
                                index_count: part.index_count,
                            })
                    })
                    .collect();
                if parts.is_empty() {
                    continue;
                }
                let vertices = buffer.vertices(mesh, bones);
                for part in parts {
                    let color = dye_color(&dyes, part);
                    let material = Material {
                        name: format!(
                            "{}-{}{}",
                            piece.name,
                            part.dye.slot,
                            if part.dye.primary { "a" } else { "b" }
                        ),
                        color,
                        double_sided: part.double_sided,
                    };
                    let at = materials.iter().position(|known| *known == material);
                    let material = at.unwrap_or_else(|| {
                        materials.push(material);
                        materials.len() - 1
                    });
                    primitives.push(json!({
                        "attributes": vertices.attributes(),
                        "indices": buffer.indices(&part.triangles),
                        "material": material,
                    }));
                }
            }
        }
        if primitives.is_empty() {
            continue;
        }
        nodes.push(json!({ "name": piece.name, "mesh": meshes.len() }));
        meshes.push(json!({ "name": piece.name, "primitives": primitives }));
    }
    let materials: Vec<Value> = materials
        .iter()
        .map(|material| {
            json!({
                "name": material.name,
                "doubleSided": material.double_sided,
                "pbrMetallicRoughness": {
                    "baseColorFactor": material.color,
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.7,
                },
            })
        })
        .collect();
    let scene: Vec<usize> = (0..nodes.len()).collect();
    let (accessors, views, bytes) = buffer.finish();
    let document = json!({
        "asset": { "version": "2.0", "generator": "Destiny Fashion Lab" },
        "scene": 0,
        "scenes": [{ "nodes": scene }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bytes.len() }],
    });
    pack(&document.to_string(), &bytes)
}

/// The albedo tint of the dye layer `part` is painted with.
fn dye_color(dyes: &[Option<&tgx::Dye>], part: &Part) -> [f32; 4] {
    let Some(dye) = dyes.get(usize::from(part.dye.slot)).copied().flatten() else {
        return FALLBACK_COLOR;
    };
    let properties = &dye.material_properties;
    let tint = if part.dye.primary {
        properties.primary_albedo_tint
    } else {
        properties.secondary_albedo_tint
    };
    [
        tint[0].clamp(0.0, 1.0),
        tint[1].clamp(0.0, 1.0),
        tint[2].clamp(0.0, 1.0),
        1.0,
    ]
}

#[cfg(test)]
mod tests;
