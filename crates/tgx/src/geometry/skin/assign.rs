//! Hands out skin buffer strides to vertices, like `assignSkinWeights`.

use super::{Skin, SkinBuffer, SkinInput, buffer::Entry};

/// Strides in one group of the skin buffer.
const GROUP_STRIDES: usize = 8;
/// `|w|` of the position naming the first group.
const FIRST_GROUP_W: i64 = 0x800;

/// The skin of every vertex, from the skin buffer when the mesh has one.
pub(crate) fn assign(inputs: &[SkinInput], buffer: Option<SkinBuffer<'_>>) -> Vec<Skin> {
    match buffer {
        None => inputs.iter().map(SkinInput::attribute_skin).collect(),
        Some(buffer) => from_entries(inputs, &buffer.entries(inputs)),
    }
}

/// Vertices start from their raw blend attributes, zero when absent. A
/// small position `w` then names their first bone; otherwise their group
/// hands them its next stride.
fn from_entries(inputs: &[SkinInput], entries: &[Entry]) -> Vec<Skin> {
    let mut cursor = Cursor::default();
    inputs
        .iter()
        .map(|input| {
            let mut skin = input.raw();
            if let Some(bone) = input.single_bone() {
                skin.bones[0] = bone;
                skin.weights[0] = 1.0;
                return skin;
            }
            // The original loops until it finds a stride with bones; past
            // the end it would throw, here the vertex keeps its defaults
            // (no weight: skinning leaves it in place).
            cursor
                .next(input.position_w, entries)
                .map_or(skin, |entry| Skin {
                    bones: entry.bones.map(u16::from),
                    weights: entry.weights,
                })
        })
        .collect()
}

/// Where the next vertex of the current group looks for its stride.
///
/// Consecutive vertices of one group take its strides in turn, skipping
/// empty ones; a four-bone stride also uses up the empty one after it.
#[derive(Debug, Default)]
struct Cursor {
    group: usize,
    /// Strides of the group already handed out.
    offset: usize,
}

impl Cursor {
    /// The stride for a vertex whose position `w` names a group.
    #[inline]
    fn next(&mut self, position_w: f64, entries: &[Entry]) -> Option<Entry> {
        let group = (position_w.abs() as i64 - FIRST_GROUP_W).max(0) as usize;
        if self.group != group {
            self.offset = 0;
        }
        self.group = group;
        let start = group.saturating_mul(GROUP_STRIDES);
        let found = (start.saturating_add(self.offset)..entries.len())
            .find(|&k| entries[k].bone_count() > 0)?;
        let entry = entries[found];
        let used = if entry.bone_count() > 2 { 2 } else { 1 };
        self.offset = found - start + used;
        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(position_w: f64) -> SkinInput {
        SkinInput {
            position_w,
            uv_stride: Some(0),
            ..SkinInput::default()
        }
    }

    #[test]
    fn small_w_is_a_single_bone() {
        let skins = assign(&[vertex(17.0)], None);
        assert_eq!(skins[0].bones[0], 17);
        assert_eq!(skins[0].weights, [1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn small_w_keeps_the_other_blend_attributes_with_a_buffer() {
        let input = SkinInput {
            blend_indices: Some([1.0, 2.0, 3.0, 4.0]),
            blend_weights: Some([0.5, 0.25, 0.125, 0.125]),
            ..vertex(9.0)
        };
        let buffer = SkinBuffer {
            bytes: &[0; 8],
            strides: 2,
        };
        let skins = assign(&[input], Some(buffer));
        assert_eq!(skins[0].bones, [9, 2, 3, 4]);
        assert_eq!(skins[0].weights, [1.0, 0.25, 0.125, 0.125]);
    }

    #[test]
    fn groups_hand_out_their_strides_in_order() {
        // Stride 0: UV scale. Group 0 spans strides 0..8, so the first
        // vertex skips the UV stride. Stride 1: two bones; strides 2 and 3:
        // four bones; stride 4: two bones.
        let bytes = [
            [9, 9, 9, 9],
            [3, 4, 200, 55],
            [5, 6, 100, 50],
            [7, 8, 60, 45],
            [10, 11, 255, 0],
        ]
        .concat();
        let two = f64::from(0x800);
        let four = -f64::from(0x800);
        let buffer = SkinBuffer {
            bytes: &bytes,
            strides: 5,
        };
        let skins = assign(&[vertex(two), vertex(four), vertex(two)], Some(buffer));

        assert_eq!(skins[0].bones, [3, 4, 0, 0]);
        assert_eq!(skins[0].weights[0], 200.0 / 255.0);
        assert_eq!(skins[1].bones, [5, 6, 7, 8]);
        let total: f32 = skins[1].weights.iter().sum();
        assert!((total - 1.0).abs() < 1e-6, "{total}");
        assert_eq!(skins[2].bones, [10, 11, 0, 0]);
    }

    #[test]
    fn past_the_buffer_a_vertex_keeps_its_attributes() {
        let skins = assign(
            &[vertex(f64::from(0x900))],
            Some(SkinBuffer {
                bytes: &[1, 2, 255, 0],
                strides: 1,
            }),
        );
        assert_eq!(skins[0], Skin::default());
    }
}
