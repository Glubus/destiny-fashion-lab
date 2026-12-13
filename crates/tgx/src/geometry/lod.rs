//! Levels of detail (port of `LODToValues`).

/// Level of detail, `L0` the finest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lod {
    /// The finest level.
    #[default]
    L0,
    /// Second level.
    L1,
    /// Third level.
    L2,
    /// The coarsest level.
    L3,
}

impl Lod {
    /// `lod_category.value`s drawn at this level: a part tagged
    /// `lod_category_012` (value 2) is drawn at levels 0, 1 and 2.
    const fn categories(self) -> &'static [u32] {
        match self {
            Self::L0 => &[0, 1, 2, 3],
            Self::L1 => &[1, 2, 3, 4, 5, 6],
            Self::L2 => &[2, 3, 5, 6, 7, 8],
            Self::L3 => &[3, 6, 8, 9],
        }
    }

    /// Whether parts of category `value` are drawn at this level.
    pub(super) fn draws(self, value: u32) -> bool {
        self.categories().contains(&value)
    }
}
