//! A mesh export of the scene: one glTF mesh per batch, meters and Y up,
//! the bind pose unless a clip names a time. The writer is hand-rolled (a
//! GLB is a header and two chunks) so no new dependency comes in, and the
//! reader is the same file's JSON again, for the round-trip check.

use std::collections::HashMap;
use std::error::Error;

use serde_json::{Value, json};

use crate::item::{Batch, Scene};

/// What a written file turned out to hold, for the report.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub meshes: usize,
    pub triangles: usize,
    pub vertices: usize,
    pub low: [f64; 3],
    pub high: [f64; 3],
    pub bytes: usize,
    /// Whether the pose was applied.
    pub posed: bool,
}

/// The batch's vertices, posed when the scene has a clip: the same skinning
/// the vertex shader does, on the CPU.
fn posed_vertices(scene: &Scene, batch: &Batch, time: f32) -> Vec<crate::item::Vertex> {
    let (Some(skeleton), Some(clip)) = (&scene.skeleton, &scene.clip) else {
        return batch.vertices.clone();
    };
    let locals = clip.at(time);
    let rig = viewer::Rig::animated(skeleton, &locals);
    let matrices: Vec<[[f32; 4]; 4]> = rig
        .matrices()
        .iter()
        .map(|matrix| {
            [
                matrix.x.into(),
                matrix.y.into(),
                matrix.z.into(),
                matrix.w.into(),
            ]
        })
        .collect();
    batch
        .vertices
        .iter()
        .map(|vertex| {
            let mut out = *vertex;
            let mut total = 0.0f32;
            let mut position = [0.0f32; 3];
            let mut normal = [0.0f32; 3];
            for corner in 0..4 {
                let weight = vertex.weights[corner];
                if weight <= 0.0 {
                    continue;
                }
                let Some(matrix) = matrices.get(usize::from(vertex.bones[corner])) else {
                    continue;
                };
                total += weight;
                for axis in 0..3 {
                    position[axis] += weight
                        * (matrix[0][axis] * vertex.position[0]
                            + matrix[1][axis] * vertex.position[1]
                            + matrix[2][axis] * vertex.position[2]
                            + matrix[3][axis]);
                    normal[axis] += weight
                        * (matrix[0][axis] * vertex.normal[0]
                            + matrix[1][axis] * vertex.normal[1]
                            + matrix[2][axis] * vertex.normal[2]);
                }
            }
            if total > 0.0 {
                out.position = position;
                let length =
                    (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                if length > 1e-9 {
                    out.normal = [normal[0] / length, normal[1] / length, normal[2] / length];
                }
            }
            out
        })
        .collect()
}

/// Writes `scene` as one `.glb`; with a clip, at `time` seconds.
///
/// # Errors
/// The file could not be written.
pub fn write_glb(scene: &Scene, time: f32, path: &str) -> Result<Summary, Box<dyn Error>> {
    let mut binary: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    let mut images: Vec<Value> = Vec::new();
    let mut textures: Vec<Value> = Vec::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();
    let mut summary = Summary {
        posed: scene.clip.is_some(),
        low: [f64::INFINITY; 3],
        high: [f64::NEG_INFINITY; 3],
        ..Summary::default()
    };
    let mut texture_of: HashMap<usize, usize> = HashMap::new();
    let view =
        |binary: &mut Vec<u8>, buffer_views: &mut Vec<Value>, bytes: &[u8], target: Option<u32>| {
            while !binary.len().is_multiple_of(4) {
                binary.push(0);
            }
            let offset = binary.len();
            binary.extend_from_slice(bytes);
            let mut view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": bytes.len() });
            if let Some(target) = target {
                view["target"] = json!(target);
            }
            buffer_views.push(view);
            buffer_views.len() - 1
        };
    for batch in &scene.batches {
        if batch.vertices.is_empty() {
            continue;
        }
        let vertices = posed_vertices(scene, batch, time);
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        let mut positions: Vec<u8> = Vec::with_capacity(vertices.len() * 12);
        let mut normals: Vec<u8> = Vec::with_capacity(vertices.len() * 12);
        let mut uvs: Vec<u8> = Vec::with_capacity(vertices.len() * 8);
        for vertex in &vertices {
            for (axis, value) in vertex.position.iter().enumerate() {
                positions.extend_from_slice(&value.to_le_bytes());
                low[axis] = low[axis].min(f64::from(*value));
                high[axis] = high[axis].max(f64::from(*value));
            }
            for value in &vertex.normal {
                normals.extend_from_slice(&value.to_le_bytes());
            }
            for value in &vertex.uv {
                uvs.extend_from_slice(&value.to_le_bytes());
            }
        }
        for axis in 0..3 {
            summary.low[axis] = summary.low[axis].min(low[axis]);
            summary.high[axis] = summary.high[axis].max(low[axis].max(high[axis]));
        }
        let indices: Vec<u8> = (0..u32::try_from(vertices.len()).unwrap_or(0))
            .flat_map(u32::to_le_bytes)
            .collect();
        let position_view = view(&mut binary, &mut buffer_views, &positions, Some(34962));
        let normal_view = view(&mut binary, &mut buffer_views, &normals, Some(34962));
        let uv_view = view(&mut binary, &mut buffer_views, &uvs, Some(34962));
        let index_view = view(&mut binary, &mut buffer_views, &indices, Some(34963));
        let position = accessors.len();
        accessors.push(json!({
            "bufferView": position_view, "componentType": 5126, "count": vertices.len(),
            "type": "VEC3", "min": low, "max": high,
        }));
        let normal = accessors.len();
        accessors.push(json!({
            "bufferView": normal_view, "componentType": 5126, "count": vertices.len(),
            "type": "VEC3",
        }));
        let uv = accessors.len();
        accessors.push(json!({
            "bufferView": uv_view, "componentType": 5126, "count": vertices.len(),
            "type": "VEC2",
        }));
        let index = accessors.len();
        accessors.push(json!({
            "bufferView": index_view, "componentType": 5125, "count": vertices.len(),
            "type": "SCALAR",
        }));
        // The material: the plate's own PNG when the batch has one, else the
        // first dye layer's colour as a flat factor.
        let material = materials.len();
        let mut pbr = json!({ "metallicFactor": 0.0, "roughnessFactor": 0.9 });
        if let Some(image) = &batch.material.diffuse {
            let key = std::sync::Arc::as_ptr(image) as usize;
            let texture = *texture_of.entry(key).or_insert_with(|| {
                let mut png: Vec<u8> = Vec::new();
                let encoded =
                    image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone())
                        .map_or(Err("bad plate size"), |image| {
                            let mut cursor = std::io::Cursor::new(&mut png);
                            image
                                .write_to(&mut cursor, image::ImageFormat::Png)
                                .map_err(|_| "png encode failed")
                        });
                let _ = encoded;
                let view = view(&mut binary, &mut buffer_views, &png, None);
                images.push(json!({ "bufferView": view, "mimeType": "image/png" }));
                textures.push(json!({ "source": images.len() - 1 }));
                textures.len() - 1
            });
            pbr["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
            pbr["baseColorTexture"] = json!({ "index": texture });
        } else {
            let color = batch.material.layers[0].color;
            pbr["baseColorFactor"] = json!([color[0], color[1], color[2], 1.0]);
        }
        materials.push(json!({ "name": format!("{} {:?}", batch.item, batch.stage), "pbrMetallicRoughness": pbr, "doubleSided": true }));
        let name = format!("{} {:?}", batch.item, batch.stage);
        meshes.push(json!({
            "name": name,
            "primitives": [{
                "attributes": { "POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv },
                "indices": index,
                "material": material,
            }],
        }));
        nodes.push(json!({ "name": name, "mesh": meshes.len() - 1 }));
        summary.meshes += 1;
        summary.vertices += vertices.len();
        summary.triangles += vertices.len() / 3;
    }
    let document = json!({
        "asset": { "version": "2.0", "generator": "native-poc" },
        "scene": 0,
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "images": images,
        "textures": textures,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": binary.len() }],
    });
    let mut json_bytes = serde_json::to_vec(&document)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    while !binary.len().is_multiple_of(4) {
        binary.push(0);
    }
    let mut glb: Vec<u8> = Vec::new();
    let total = 12 + 8 + json_bytes.len() + 8 + binary.len();
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&u32::try_from(total).unwrap_or(0).to_le_bytes());
    glb.extend_from_slice(&u32::try_from(json_bytes.len()).unwrap_or(0).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&u32::try_from(binary.len()).unwrap_or(0).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&binary);
    std::fs::write(path, &glb)?;
    summary.bytes = glb.len();
    Ok(summary)
}

/// Reads a `.glb` back: meshes, triangles, vertices and the bbox from the
/// POSITION accessors, so the file can be checked against the scene.
///
/// # Errors
/// The file is not a GLB or holds no meshes.
pub fn read_glb(path: &str) -> Result<Summary, Box<dyn Error>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 20 || &bytes[..4] != b"glTF" {
        return Err("not a glb".into());
    }
    let json_len = u32::from_le_bytes(bytes[12..16].try_into()?) as usize;
    let json = serde_json::from_slice::<Value>(&bytes[20..20 + json_len])?;
    let mut summary = Summary {
        bytes: bytes.len(),
        low: [f64::INFINITY; 3],
        high: [f64::NEG_INFINITY; 3],
        ..Summary::default()
    };
    let accessors = json["accessors"].as_array().ok_or("no accessors")?;
    for mesh in json["meshes"].as_array().ok_or("no meshes")? {
        summary.meshes += 1;
        for primitive in mesh["primitives"].as_array().ok_or("no primitives")? {
            if let Some(position) = primitive["attributes"]["POSITION"].as_u64() {
                let accessor = &accessors[position as usize];
                let count = accessor["count"].as_u64().unwrap_or(0) as usize;
                summary.vertices += count;
                summary.triangles += primitive["indices"]
                    .as_u64()
                    .map(|index| {
                        accessors[index as usize]["count"].as_u64().unwrap_or(0) as usize / 3
                    })
                    .unwrap_or(count / 3);
                for axis in 0..3 {
                    let low = accessor["min"][axis].as_f64().unwrap_or(0.0);
                    let high = accessor["max"][axis].as_f64().unwrap_or(0.0);
                    summary.low[axis] = summary.low[axis].min(low);
                    summary.high[axis] = summary.high[axis].max(high);
                }
            }
        }
    }
    Ok(summary)
}
