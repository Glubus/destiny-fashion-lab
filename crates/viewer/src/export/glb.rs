//! The glTF binary container, and the buffers it carries.

use serde_json::{Value, json};
use tgx::Mesh;
use three_d::Mat4;

use super::skin::posed;

/// `glTF`, little endian.
const MAGIC: u32 = 0x4654_6C67;
const VERSION: u32 = 2;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;

const ARRAY_BUFFER: u32 = 34_962;
const ELEMENT_ARRAY_BUFFER: u32 = 34_963;
const FLOAT: u32 = 5_126;
const UNSIGNED_INT: u32 = 5_125;

/// The binary chunk being filled, with the views and accessors into it.
#[derive(Default)]
pub(super) struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

/// The accessors of a mesh's vertices.
pub(super) struct Attributes {
    position: usize,
    normal: usize,
    uv: usize,
}

impl Attributes {
    pub(super) fn attributes(&self) -> Value {
        json!({
            "POSITION": self.position,
            "NORMAL": self.normal,
            "TEXCOORD_0": self.uv,
        })
    }
}

impl Buffer {
    /// A view of `data` and an accessor over it; its index.
    fn push(
        &mut self,
        data: &[u8],
        target: u32,
        component: u32,
        kind: &str,
        count: usize,
        bounds: Option<([f32; 3], [f32; 3])>,
    ) -> usize {
        let view = json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": data.len(),
            "target": target,
        });
        self.bytes.extend_from_slice(data);
        let mut accessor = json!({
            "bufferView": self.views.len(),
            "componentType": component,
            "count": count,
            "type": kind,
        });
        if let Some((min, max)) = bounds {
            accessor["min"] = json!(min);
            accessor["max"] = json!(max);
        }
        self.views.push(view);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// The positions, normals and UVs of `mesh`, posed by `bones`.
    pub(super) fn vertices(&mut self, mesh: &Mesh, bones: Option<&[Mat4]>) -> Attributes {
        let (positions, normals) = posed(&mesh.vertices, bones);
        let count = positions.len();
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for position in &positions {
            for axis in 0..3 {
                min[axis] = min[axis].min(position[axis]);
                max[axis] = max[axis].max(position[axis]);
            }
        }
        let uvs: Vec<[f32; 2]> = (0..count)
            .map(|at| mesh.vertices.uv0.get(at).copied().unwrap_or_default())
            .collect();
        Attributes {
            position: self.push(
                &floats(&positions),
                ARRAY_BUFFER,
                FLOAT,
                "VEC3",
                count,
                Some((min, max)),
            ),
            normal: self.push(&floats(&normals), ARRAY_BUFFER, FLOAT, "VEC3", count, None),
            uv: self.push(&floats(&uvs), ARRAY_BUFFER, FLOAT, "VEC2", count, None),
        }
    }

    /// A triangle list; the accessor's index.
    pub(super) fn indices(&mut self, triangles: &[u32]) -> usize {
        self.push(
            &bytes_of(triangles),
            ELEMENT_ARRAY_BUFFER,
            UNSIGNED_INT,
            "SCALAR",
            triangles.len(),
            None,
        )
    }

    /// The accessors, the views and the bytes.
    pub(super) fn finish(self) -> (Vec<Value>, Vec<Value>, Vec<u8>) {
        (self.accessors, self.views, self.bytes)
    }
}

/// Little-endian bytes of floats.
fn floats<const N: usize>(values: &[[f32; N]]) -> Vec<u8> {
    values
        .iter()
        .flatten()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// Little-endian bytes of indices.
fn bytes_of(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// A chunk's bytes: `data` padded to a multiple of four with `fill`.
fn chunk(kind: u32, data: &[u8], fill: u8) -> Vec<u8> {
    let padded = data.len().next_multiple_of(4);
    let mut out = Vec::with_capacity(8 + padded);
    out.extend_from_slice(&u32::try_from(padded).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(data);
    out.resize(8 + padded, fill);
    out
}

/// The `.glb` of a glTF document and its binary chunk.
pub(super) fn pack(document: &str, binary: &[u8]) -> Vec<u8> {
    let json = chunk(JSON_CHUNK, document.as_bytes(), b' ');
    let bin = chunk(BIN_CHUNK, binary, 0);
    let length = u32::try_from(12 + json.len() + bin.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(12 + json.len() + bin.len());
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&bin);
    out
}
