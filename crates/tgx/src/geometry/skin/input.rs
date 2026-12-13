//! Skinning inputs read with the other attributes of a vertex.

use super::Skin;

/// Skinning inputs of one vertex.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SkinInput {
    /// The raw `w` of the position.
    pub(crate) position_w: f64,
    /// UV scale stride from the normal's `w`; only its range matters.
    pub(crate) uv_stride: Option<u16>,
    pub(crate) blend_indices: Option<[f64; 4]>,
    pub(crate) blend_weights: Option<[f64; 4]>,
}

impl SkinInput {
    /// The bone a small position `w` names alone; larger ones name a group
    /// of the skin buffer.
    #[inline]
    pub(super) fn single_bone(&self) -> Option<u16> {
        let w = self.position_w;
        (0.0..=255.0).contains(&w).then(|| to_bone(w))
    }

    /// The blend attributes as they are, zero when absent.
    #[inline]
    pub(super) fn raw(&self) -> Skin {
        Skin {
            bones: self.blend_indices.unwrap_or_default().map(to_bone),
            weights: self.blend_weights.unwrap_or_default().map(|w| w as f32),
        }
    }

    /// The skin without a skin buffer: from the blend attributes, else from
    /// the position's `w`.
    #[inline]
    pub(super) fn attribute_skin(&self) -> Skin {
        match (self.blend_indices, self.blend_weights) {
            (None, None) => Skin {
                bones: [to_bone(self.position_w), 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
            // Two bones packed as `[bone, bone, weight, weight]`.
            (Some(indices), None) => Skin {
                bones: indices.map(to_bone),
                weights: [
                    (indices[2] / f64::from(u8::MAX)) as f32,
                    (indices[3] / f64::from(u8::MAX)) as f32,
                    0.0,
                    0.0,
                ],
            },
            (_, Some(_)) => self.raw(),
        }
    }
}

/// A bone index read as a float; saturates like the original's typed arrays.
fn to_bone(value: f64) -> u16 {
    value as u16
}
