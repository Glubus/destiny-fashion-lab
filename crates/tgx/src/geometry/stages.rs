//! Render stages of stage parts, as bit sets.

use crate::geometry::metadata::RenderMeshData;

/// Number of render stages (`GenerateGbuffer` … `ComputeSkinning`).
const RENDER_STAGE_COUNT: usize = 24;

/// A set of render stages, one bit each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Stages(u32);

const _: () = assert!(RENDER_STAGE_COUNT <= u32::BITS as usize);

impl Stages {
    /// The stages of `list`; values past the last stage are no stage.
    pub(super) fn from_list(list: &[u8]) -> Self {
        Self(
            list.iter()
                .filter(|&&stage| usize::from(stage) < RENDER_STAGE_COUNT)
                .fold(0, |bits, &stage| bits | 1 << stage),
        )
    }

    /// For each stage part of `mesh`, the stages it is drawn in: stage `s`
    /// draws parts `stage_part_offsets[s]..stage_part_offsets[s + 1]`.
    pub(super) fn of_parts(mesh: &RenderMeshData) -> Vec<Self> {
        let mut parts = vec![Self::default(); mesh.stage_part_list.len()];
        let bounds = mesh.stage_part_offsets.windows(2).take(RENDER_STAGE_COUNT);
        for (stage, bounds) in bounds.enumerate() {
            for part in parts.iter_mut().take(bounds[1]).skip(bounds[0]) {
                part.0 |= 1 << stage;
            }
        }
        parts
    }

    /// Whether the sets share a stage.
    pub(super) const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// The stages, ascending.
    pub(super) fn to_vec(self) -> Vec<u8> {
        (0..RENDER_STAGE_COUNT as u8)
            .filter(|&stage| self.0 & 1 << stage != 0)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_round_trip_and_ignore_unknown_stages() {
        let stages = Stages::from_list(&[7, 0, 23, 24, 200, 7]);
        assert_eq!(stages.to_vec(), [0, 7, 23]);
        assert!(stages.intersects(Stages::from_list(&[23])));
        assert!(!stages.intersects(Stages::from_list(&[1, 24])));
    }
}
