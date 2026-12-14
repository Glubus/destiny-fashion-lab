use super::model::{Kind, Slot};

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
/// the other two in the side column; the phone layout shows one of the
/// three at a time in the panel under the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Armor,
    Outfit,
    Pose,
}

impl PanelTab {
    /// The tabs of the wide layout's side column.
    pub const SIDE: [Self; 2] = [Self::Outfit, Self::Pose];
    /// The tabs of the phone layout, in order.
    pub const PHONE: [Self; 3] = [Self::Armor, Self::Outfit, Self::Pose];

    /// The tab's name in the side column.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Outfit => "Outfit",
            Self::Pose => "Pose",
        }
    }

    /// The tab's name on the phone.
    #[must_use]
    pub fn phone_label(self) -> &'static str {
        match self {
            Self::Outfit => "Look",
            Self::Armor | Self::Pose => self.label(),
        }
    }

    /// The tab the side column shows while this one is current: the armor
    /// has no tab there, the column keeps to the outfit.
    #[must_use]
    pub fn side(self) -> Self {
        match self {
            Self::Armor => Self::Outfit,
            Self::Outfit | Self::Pose => self,
        }
    }

    /// The name the phone layout's styles pick the panel by.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Outfit => "look",
            Self::Pose => "pose",
        }
    }
}
