//! The side column's tabs and the phone's.

/// The side column's tabs (`PanelTab::SIDE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Outfit,
    Pose,
}

impl Tab {
    pub const ALL: [Self; 2] = [Self::Outfit, Self::Pose];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Outfit => "Outfit",
            Self::Pose => "Pose",
        }
    }
}

/// The phone's tabs (`PanelTab::PHONE`): the slots, the look, the pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneTab {
    Armor,
    Look,
    Pose,
}

impl PhoneTab {
    pub const ALL: [Self; 3] = [Self::Armor, Self::Look, Self::Pose];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Look => "Look",
            Self::Pose => "Pose",
        }
    }
}
