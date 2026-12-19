//! Which dye colors a stage part (the `gear_dye_change_color_index` case
//! of `parseStagePart`).

/// Which dye of the shader colors a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DyeTarget {
    /// Gear dye slot, `0..=3`.
    pub slot: u8,
    /// Primary or secondary color of the slot.
    pub primary: bool,
    /// Whether the part is an investment decal (slot 3).
    pub investment_decal: bool,
}

impl DyeTarget {
    /// From `gear_dye_change_color_index`; unknown values (> 7) keep the
    /// default, primary color of slot 0.
    pub(crate) const fn from_change_color_index(index: u32) -> Self {
        let (slot, primary, investment_decal) = match index {
            1 => (0, false, false),
            2 => (1, true, false),
            3 => (1, false, false),
            4 => (2, true, false),
            5 => (2, false, false),
            6 => (3, true, true),
            7 => (3, false, true),
            _ => (0, true, false),
        };
        Self {
            slot,
            primary,
            investment_decal,
        }
    }

    /// The per-vertex dye slot ([`crate::Vertices::dye_slots`]) naming this
    /// target's dye layer: primary and secondary of each slot in turn, the
    /// investment decal slot past the armor channels (6 and 7).
    pub(crate) const fn vertex_slot(self) -> u8 {
        self.slot * 2 + if self.primary { 0 } else { 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_dye_change_color_indices() {
        let target = DyeTarget::from_change_color_index;
        assert_eq!((target(3).slot, target(3).primary), (1, false));
        assert!(target(6).investment_decal && target(6).primary);
        assert_eq!(target(42), target(0));
    }

    #[test]
    fn vertex_slots_follow_the_change_color_index() {
        let slots: Vec<u8> = (0..8)
            .map(|index| DyeTarget::from_change_color_index(index).vertex_slot())
            .collect();
        assert_eq!(slots, [0, 1, 2, 3, 4, 5, 6, 7]);
    }
}
