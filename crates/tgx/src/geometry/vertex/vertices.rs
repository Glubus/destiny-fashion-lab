//! The decoded attributes of a render mesh.

use crate::Skin;

/// Per-vertex attributes of one render mesh, all of the same length.
///
/// Positions, normals and tangents are rotated to Y up: Bungie's
/// `(x, y, z)` is stored as `(y, z, x)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vertices {
    /// Object-space positions, in meters.
    pub positions: Vec<[f32; 3]>,
    /// Unit normals.
    pub normals: Vec<[f32; 3]>,
    /// Tangents; `w` is the handedness.
    pub tangents: Vec<[f32; 4]>,
    /// Main texture coordinates, scaled and offset by the mesh.
    pub uv0: Vec<[f32; 2]>,
    /// Detail texture coordinates: the `texcoord2` attribute when present,
    /// else `uv0 × 4`.
    pub uv2: Vec<[f32; 2]>,
    /// From the data-driven vertex buffer; zero when the mesh has none.
    pub colors: Vec<[f32; 4]>,
    /// Dye slot of each vertex, `0..=7`, from the low bits of the normal's
    /// `w`; for Destiny 1, from the part drawing the vertex.
    pub dye_slots: Vec<u8>,
    /// Skeleton bones moving each vertex.
    pub skin: Vec<Skin>,
}

impl Vertices {
    /// `count` vertices at zero, without skin.
    pub(super) fn zeroed(count: usize) -> Self {
        Self {
            positions: vec![[0.0; 3]; count],
            normals: vec![[0.0; 3]; count],
            tangents: vec![[0.0; 4]; count],
            uv0: vec![[0.0; 2]; count],
            uv2: vec![[0.0; 2]; count],
            colors: vec![[0.0; 4]; count],
            dye_slots: vec![0; count],
            skin: Vec::new(),
        }
    }

    /// Number of vertices.
    #[must_use]
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// Whether the mesh has no vertex.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}
