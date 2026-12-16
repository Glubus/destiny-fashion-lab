//! The outfit as the API stores it (format v1): class, body, one pick per
//! slot, the weapon, the pose. The server's `models::outfits` writes the
//! same JSON.

use crate::pose::PoseAngles;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Titan,
    Hunter,
    Warlock,
}

impl Class {
    pub const ALL: [Self; 3] = [Self::Titan, Self::Hunter, Self::Warlock];

    /// Bungie's `DestinyClass` number, which DIM loadouts carry as `classType`.
    #[must_use]
    pub const fn destiny_class(self) -> u8 {
        self as u8
    }

    /// The class whose [`Self::as_str`] is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == text)
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Titan => "titan",
            Self::Hunter => "hunter",
            Self::Warlock => "warlock",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Titan => "Titan",
            Self::Hunter => "Hunter",
            Self::Warlock => "Warlock",
        }
    }

    /// Armor shown in an empty slot, never saved: the Intrepid sets (early
    /// Destiny 2 legendaries, complete for every class).
    #[must_use]
    pub fn default_armor(self, slot: Slot) -> u32 {
        match (self, slot) {
            (Self::Titan, Slot::Helmet) => 2_882_705_174,
            (Self::Titan, Slot::Arms) => 4_086_798_823,
            (Self::Titan, Slot::Chest) => 3_937_103_377,
            (Self::Titan, Slot::Legs) => 2_839_604_521,
            (Self::Titan, Slot::ClassItem) => 1_837_565_996,
            (Self::Hunter, Slot::Helmet) => 1_394_425_388,
            (Self::Hunter, Slot::Arms) => 590_299_877,
            (Self::Hunter, Slot::Chest) => 1_855_737_147,
            (Self::Hunter, Slot::Legs) => 513_068_903,
            (Self::Hunter, Slot::ClassItem) => 637_013_970,
            (Self::Warlock, Slot::Helmet) => 2_856_645_651,
            (Self::Warlock, Slot::Arms) => 349_652_258,
            (Self::Warlock, Slot::Chest) => 3_876_766_470,
            (Self::Warlock, Slot::Legs) => 2_859_832_156,
            (Self::Warlock, Slot::ClassItem) => 324_248_047,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Male,
    Female,
}

impl Body {
    pub const ALL: [Self; 2] = [Self::Male, Self::Female];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Female => "female",
        }
    }

    /// The body whose [`Self::as_str`] is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|body| body.as_str() == text)
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Male => "Male",
            Self::Female => "Female",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Helmet,
    Arms,
    Chest,
    Legs,
    ClassItem,
}

impl Slot {
    /// In viewer slot order.
    pub const ALL: [Self; 5] = [
        Self::Helmet,
        Self::Arms,
        Self::Chest,
        Self::Legs,
        Self::ClassItem,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Helmet => "helmet",
            Self::Arms => "arms",
            Self::Chest => "chest",
            Self::Legs => "legs",
            Self::ClassItem => "class_item",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Helmet => "Helmet",
            Self::Arms => "Gauntlets",
            Self::Chest => "Chest Armor",
            Self::Legs => "Leg Armor",
            Self::ClassItem => "Class Item",
        }
    }

    /// Position in [`Slot::ALL`] and in the viewer's slots.
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The inventory bucket of the slot's armor.
    #[must_use]
    pub const fn bucket(self) -> u32 {
        match self {
            Self::Helmet => 3_448_274_439,
            Self::Arms => 3_551_918_588,
            Self::Chest => 14_239_492,
            Self::Legs => 20_886_954,
            Self::ClassItem => 1_585_787_867,
        }
    }
}

/// What a slot wears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub item: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornament: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon in the guardian's hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponPiece {
    pub item: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon every guardian holds unless another is chosen: Choir of One.
pub const DEFAULT_WEAPON: u32 = 3_698_448_090;

/// Outfit format v1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payload {
    /// Always 1.
    pub v: u8,
    pub class: Class,
    pub body: Body,
    #[serde(default)]
    pub slots: BTreeMap<Slot, Piece>,
    /// `None`: [`DEFAULT_WEAPON`], undyed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponPiece>,
    /// `None` (with no animation): the default stance, shown as
    /// [`Preset::SHOWCASE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<PoseAngles>,
    /// The id of an animation (see [`Animation`]) that plays on the guardian
    /// instead of `pose`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
}

impl Payload {
    /// The items the stage loads for the filled slots and the weapon: each
    /// model (the ornament's when set) and shader.
    #[must_use]
    pub fn shown_items(&self) -> std::collections::BTreeSet<u32> {
        let weapon = self
            .weapon
            .as_ref()
            .map_or((DEFAULT_WEAPON, None), |w| (w.item, w.shader));
        self.slots
            .values()
            .map(|piece| (piece.ornament.unwrap_or(piece.item), piece.shader))
            .chain(std::iter::once(weapon))
            .flat_map(|(model, shader)| std::iter::once(model).chain(shader))
            .collect()
    }
}

/// A saved outfit, as `GET /api/outfits/{code}` returns it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedOutfit {
    pub code: String,
    pub name: String,
    pub payload: Payload,
    /// Path of the preview image on the server, if it has one.
    #[serde(default)]
    pub image: Option<String>,
}

/// The editor's choice for one slot. Ornament and shader need an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SlotPick {
    pub item: Option<u32>,
    pub ornament: Option<u32>,
    pub shader: Option<u32>,
}

impl From<&Piece> for SlotPick {
    fn from(piece: &Piece) -> Self {
        Self {
            item: Some(piece.item),
            ornament: piece.ornament,
            shader: piece.shader,
        }
    }
}

/// The editor's weapon: `None` holds [`DEFAULT_WEAPON`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeaponPick {
    pub item: Option<u32>,
    pub shader: Option<u32>,
}

impl From<&WeaponPiece> for WeaponPick {
    fn from(weapon: &WeaponPiece) -> Self {
        Self {
            item: Some(weapon.item),
            shader: weapon.shader,
        }
    }
}

impl WeaponPick {
    /// The weapon shown.
    #[must_use]
    pub fn model(self) -> u32 {
        self.item.unwrap_or(DEFAULT_WEAPON)
    }
}

/// What can be picked: for an armor slot, armor, ornament and shader; for
/// the weapon, weapon and shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Armor,
    Ornament,
    Shader,
    Weapon,
}

impl Kind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Ornament => "ornament",
            Self::Shader => "shader",
            Self::Weapon => "weapon",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Ornament => "Ornament",
            Self::Shader => "Shader",
            Self::Weapon => "Weapon",
        }
    }

    /// Searches of this kind are narrowed to the class and slot.
    #[must_use]
    pub fn per_slot(self) -> bool {
        matches!(self, Self::Armor | Self::Ornament)
    }
}

/// Display data of a catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub icon: Option<String>,
    pub exotic: bool,
    /// Where the item comes from, when the catalog knows.
    #[serde(default)]
    pub source: Option<String>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
    /// A shader's dye colors on armor.
    #[serde(default)]
    pub palette: Option<crate::catalog::DyePalette>,
}

/// An outfit to save: what `POST /api/outfits` takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewOutfit {
    pub name: String,
    pub payload: Payload,
    /// Whether the gallery shows it.
    pub listed: bool,
    /// The base64 WebP preview, if the browser made one.
    #[serde(default)]
    pub image: Option<String>,
}

/// What saving an outfit answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedOutfit {
    /// The outfit's page is `/o/{code}`.
    pub code: String,
}
