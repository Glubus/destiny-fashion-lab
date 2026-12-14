use serde::{Deserialize, Serialize};

/// What a catalog entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Armor,
    Ornament,
    Shader,
    Weapon,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Ornament => "ornament",
            Self::Shader => "shader",
            Self::Weapon => "weapon",
        }
    }
}

/// An armor slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Helmet,
    Arms,
    Chest,
    Legs,
    ClassItem,
}

impl Slot {
    /// Every slot, in the order an outfit lists them.
    pub const ALL: [Self; 5] = [
        Self::Helmet,
        Self::Arms,
        Self::Chest,
        Self::Legs,
        Self::ClassItem,
    ];

    /// Readable name, for messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Helmet => "Helmet",
            Self::Arms => "Gauntlets",
            Self::Chest => "Chest armor",
            Self::Legs => "Leg armor",
            Self::ClassItem => "Class item",
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Helmet => "helmet",
            Self::Arms => "arms",
            Self::Chest => "chest",
            Self::Legs => "legs",
            Self::ClassItem => "class_item",
        }
    }

    /// The slot [`Self::as_str`] names, as the catalog stores it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.as_str() == name)
    }

    /// Slot of an armor piece, from `inventory.bucketTypeHash`.
    #[must_use]
    pub const fn from_bucket(bucket: u32) -> Option<Self> {
        match bucket {
            3_448_274_439 => Some(Self::Helmet),
            3_551_918_588 => Some(Self::Arms),
            14_239_492 => Some(Self::Chest),
            20_886_954 => Some(Self::Legs),
            1_585_787_867 => Some(Self::ClassItem),
            _ => None,
        }
    }

    /// Slot of an ornament, from the last token of its plug category.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        match token {
            "head" => Some(Self::Helmet),
            "arms" => Some(Self::Arms),
            "chest" => Some(Self::Chest),
            "legs" => Some(Self::Legs),
            "class" => Some(Self::ClassItem),
            _ => None,
        }
    }
}
