//! Writes decoded attribute values into [`Vertices`] (port of
//! `parsePosition`, `parseNormal`, `parseTangent`, `parseTexcoord0` and
//! `parseTexcoord2`).

use super::{
    Vertices,
    element::{Element, Semantic},
    stream::Stream,
    value_type::ValueType,
};
use crate::{
    Game,
    axes::{y_up, y_up_w},
    geometry::{
        metadata::RenderMeshData,
        skin::{self, SkinBuffer, SkinInput},
    },
};

/// Low bits of the normal's `w`: the dye slot.
const DYE_SLOT_MASK: i64 = 0x7;
/// Bits of the normal's `w` above the dye slot: a UV scale stride.
const UV_STRIDE_SHIFT: i64 = 3;
const UV_STRIDE_MASK: i64 = 0xFFF;

/// `value × scale + offset` per axis.
#[derive(Debug, Clone, Copy)]
struct Affine<const N: usize> {
    scale: [f64; N],
    offset: [f64; N],
}

impl<const N: usize> Affine<N> {
    fn apply(&self, values: [f64; N]) -> [f64; N] {
        let mut out = values;
        for ((v, s), o) in out.iter_mut().zip(self.scale).zip(self.offset) {
            *v = *v * s + o;
        }
        out
    }
}

/// Vertices being decoded, and the inputs of the passes that follow.
pub(super) struct Attributes {
    vertices: Vertices,
    /// Whether the vertex has its own `texcoord2`.
    has_uv2: Vec<bool>,
    skin: Vec<SkinInput>,
    position: Affine<3>,
    uv0: Affine<2>,
}

impl Attributes {
    /// `count` zeroed vertices, transformed as `mesh` says.
    pub(super) fn new(count: usize, mesh: &RenderMeshData, streams: &[Stream<'_>]) -> Self {
        let [uv_scale_x, uv_scale_y, uv_offset_x, uv_offset_y] = mesh.texcoord0_scale_offset;
        Self {
            vertices: Vertices::zeroed(count),
            has_uv2: vec![false; count],
            skin: vec![SkinInput::default(); count],
            position: position_transform(mesh, streams),
            uv0: Affine {
                scale: [uv_scale_x, uv_scale_y],
                offset: [uv_offset_x, uv_offset_y],
            },
        }
    }

    /// Colors to fill from the data-driven vertex buffer.
    pub(super) fn colors_mut(&mut self) -> &mut [[f32; 4]] {
        &mut self.vertices.colors
    }

    /// Stores the `raw` value of `element` for vertex `v`.
    #[inline]
    pub(super) fn write(&mut self, v: usize, element: &Element, raw: [f64; 4]) {
        match element.semantic {
            Semantic::Position => self.write_position(v, raw),
            Semantic::Normal => self.write_normal(v, raw, element.normalized(raw)),
            Semantic::Tangent => {
                self.vertices.tangents[v] = to_f32(y_up_w(element.normalized(raw)));
            }
            Semantic::Texcoord0 => {
                let [u, w, ..] = element.normalized(raw);
                self.vertices.uv0[v] = to_f32(self.uv0.apply([u, w]));
            }
            Semantic::Texcoord2 => {
                let [u, w, ..] = element.normalized(raw);
                self.vertices.uv2[v] = to_f32([u, w]);
                self.has_uv2[v] = true;
            }
            Semantic::BlendIndices => self.skin[v].blend_indices = Some(raw),
            Semantic::BlendWeight => self.skin[v].blend_weights = Some(element.normalized(raw)),
            Semantic::Ignored => {}
        }
    }

    fn write_position(&mut self, v: usize, [x, y, z, w]: [f64; 4]) {
        self.vertices.positions[v] = to_f32(y_up(self.position.apply([x, y, z])));
        // `w` names the bones: see `skin`.
        self.skin[v].position_w = w;
    }

    /// `w` packs the dye slot (3 bits) and a UV scale stride (12 bits), read
    /// before normalization so short and ushort agree.
    fn write_normal(&mut self, v: usize, raw: [f64; 4], [x, y, z, _]: [f64; 4]) {
        self.vertices.normals[v] = to_f32(y_up([x, y, z]));
        let w = raw[3] as i64 & 0xFFFF;
        self.vertices.dye_slots[v] = (w & DYE_SLOT_MASK) as u8;
        self.skin[v].uv_stride = Some(((w >> UV_STRIDE_SHIFT) & UV_STRIDE_MASK) as u16);
    }

    /// Skins the vertices and fills the missing `uv2`. A Destiny 1
    /// `texcoord2` is the tiling of the detail textures over `uv0`, which
    /// gives the detail coordinates.
    pub(super) fn finish(self, skin_buffer: Option<SkinBuffer<'_>>, game: Game) -> Vertices {
        let Self {
            mut vertices,
            has_uv2,
            skin,
            ..
        } = self;
        vertices.skin = skin::assign(&skin, skin_buffer);
        let uvs = vertices.uv2.iter_mut().zip(&vertices.uv0).zip(has_uv2);
        for ((uv2, uv0), has) in uvs {
            *uv2 = match (has, game) {
                (false, _) => uv0.map(|c| c * 4.0),
                (true, Game::Destiny1) => [uv0[0] * uv2[0], uv0[1] * uv2[1]],
                (true, Game::Destiny2) => *uv2,
            };
        }
        vertices
    }
}

/// The mesh's position scale and offset, except for float positions.
///
/// Quirk kept from Spasm (Bungie's viewer): float positions ignore them.
/// Dropping it breaks item placement.
fn position_transform(mesh: &RenderMeshData, streams: &[Stream<'_>]) -> Affine<3> {
    let float_positions = streams
        .iter()
        .flat_map(|stream| &stream.elements)
        .any(|e| e.semantic == Semantic::Position && e.ty == ValueType::Float);
    if float_positions {
        Affine {
            scale: [1.0; 3],
            offset: [0.0; 3],
        }
    } else {
        Affine {
            scale: mesh.position_scale,
            offset: mesh.position_offset,
        }
    }
}

fn to_f32<const N: usize>(values: [f64; N]) -> [f32; N] {
    values.map(|v| v as f32)
}
