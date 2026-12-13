//! The single-pass skin buffer, parsed like `parseSkinBuffer`.

use super::SkinInput;

/// The single-pass skin buffer of a mesh.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SkinBuffer<'a> {
    pub(crate) bytes: &'a [u8],
    /// Number of 4-byte strides the metadata declares.
    pub(crate) strides: usize,
}

/// One 4-byte stride of the skin buffer, as the original reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Entry {
    pub(super) bones: [u8; 4],
    pub(super) weights: [f32; 4],
}

impl Entry {
    const EMPTY: Self = Self {
        bones: [0; 4],
        weights: [0.0; 4],
    };

    /// Bones the original counts as present: index 0 counts as absent.
    #[inline]
    pub(super) fn bone_count(&self) -> usize {
        self.bones.iter().filter(|&&b| b > 0).count()
    }
}

impl SkinBuffer<'_> {
    /// The 4 bytes of stride `i`, if the buffer holds them.
    fn stride(&self, i: usize) -> Option<[u8; 4]> {
        let start = i.checked_mul(4)?;
        self.bytes.get(start..)?.first_chunk::<4>().copied()
    }

    /// The buffer's strides, indexed like the original's arrays: the UV
    /// scale strides (`min..=max` of the normals' stride indices, never
    /// used for skinning) come first, then one entry per stride.
    pub(super) fn entries(&self, inputs: &[SkinInput]) -> Vec<Entry> {
        let (uv_strides, first_skin_stride) = uv_block(inputs);
        let mut entries = vec![Entry::EMPTY; uv_strides];
        let mut i = first_skin_stride;
        while i < self.strides {
            let Some([b0, b1, w0, w1]) = self.stride(i) else {
                break;
            };
            if [b0, b1, w0, w1] == [0; 4] {
                entries.push(Entry::EMPTY);
            } else if u16::from(w0) + u16::from(w1) < 255 {
                // Four bones: the next stride holds the other two.
                i += 1;
                let Some([b2, b3, w2, w3]) = self.stride(i) else {
                    break;
                };
                entries.push(Entry {
                    bones: [b0, b1, b2, b3],
                    weights: [w0, w1, w2, w3].map(ubyte_weight),
                });
                entries.push(Entry::EMPTY);
            } else {
                entries.push(Entry {
                    bones: [b0, b1, 0, 0],
                    weights: [ubyte_weight(w0), ubyte_weight(w1), 0.0, 0.0],
                });
            }
            i += 1;
        }
        entries
    }
}

/// The number of UV scale strides, and the first skin stride after them.
///
/// The original's bounds start at 1e11 and 0: with no normal at all, the
/// UV block is empty and the skin block starts at stride 1.
fn uv_block(inputs: &[SkinInput]) -> (usize, usize) {
    let (min, max) = inputs
        .iter()
        .filter_map(|input| input.uv_stride)
        .map(usize::from)
        .fold((None, 0), |(min, max), s| {
            (Some(min.map_or(s, |m: usize| m.min(s))), max.max(s))
        });
    let uv_strides = min.map_or(0, |min| max + 1 - min);
    (uv_strides, max + 1)
}

fn ubyte_weight(w: u8) -> f32 {
    f32::from(w) / f32::from(u8::MAX)
}
