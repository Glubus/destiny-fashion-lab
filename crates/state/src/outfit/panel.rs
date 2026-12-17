use dfl_types::outfit::{Kind, Slot};

/// The slot (`None`: the weapon) and kind the picker is choosing for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerTarget {
    pub slot: Option<Slot>,
    pub kind: Kind,
}

impl PickerTarget {
    #[must_use]
    pub fn title(self) -> String {
        let place = self.slot.map_or("Weapon", Slot::label);
        if self.kind == Kind::Weapon {
            place.to_owned()
        } else {
            format!("{place}: {}", self.kind.label())
        }
    }
}

/// The editor's tabs. The wide layout keeps the armor slots in view and has
/// the others in the side column; the phone layout shows one at a time in the
/// panel under the stage. `Social` is there only for an outfit with a share
/// code, and is last in both lists so the ids of the others do not move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Armor,
    Outfit,
    Pose,
    Social,
}

impl PanelTab {
    /// The tabs of the wide layout's side column; the last only for a shared
    /// outfit.
    pub const SIDE: [Self; 3] = [Self::Outfit, Self::Pose, Self::Social];
    /// The tabs of the phone layout, in order; the last only for a shared
    /// outfit.
    pub const PHONE: [Self; 4] = [Self::Armor, Self::Outfit, Self::Pose, Self::Social];

    /// The tab's name in the side column.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Outfit => "Outfit",
            Self::Pose => "Pose",
            Self::Social => "Social",
        }
    }

    /// The tab's name on the phone.
    #[must_use]
    pub fn phone_label(self) -> &'static str {
        match self {
            Self::Outfit => "Look",
            Self::Armor | Self::Pose | Self::Social => self.label(),
        }
    }

    /// The tab the side column shows while this one is current: the armor
    /// has no tab there, the column keeps to the outfit.
    #[must_use]
    pub fn side(self) -> Self {
        match self {
            Self::Armor => Self::Outfit,
            Self::Outfit | Self::Pose | Self::Social => self,
        }
    }
}
