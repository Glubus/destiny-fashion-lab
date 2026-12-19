//! The stored outfit, format v1.

use std::collections::BTreeMap;

use catalog::items::Slot;
use dfl_types::game::Game;
use dfl_types::guardian::{Body, Class};
use serde::{Deserialize, Serialize};

use crate::OutfitError;

/// Outfit format version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct V1;

impl TryFrom<u8> for V1 {
    type Error = OutfitError;

    fn try_from(v: u8) -> std::result::Result<Self, Self::Error> {
        if v == 1 {
            Ok(Self)
        } else {
            Err(OutfitError::UnsupportedVersion(v))
        }
    }
}

impl From<V1> for u8 {
    fn from(_: V1) -> Self {
        1
    }
}

/// What a slot wears: the armor piece, and optionally an ornament over it
/// and a shader, all three of one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// The game of the piece, its ornament and its shader: `destiny2` (left
    /// out) or `destiny1`. Destiny 1 pieces have no ornaments, and are not
    /// worn in game.
    #[serde(default, skip_serializing_if = "Game::is_destiny2")]
    pub game: Game,
    /// Hash of an armor piece of the outfit's class and of this slot.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    pub item: u32,
    /// Hash of an ornament that fits this slot and class (or is shared).
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornament: Option<u32>,
    /// Hash of a shader.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon in the guardian's hand, and optionally its shader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct WeaponPiece {
    /// Hash of a weapon.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    pub item: u32,
    /// Hash of a shader.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

impl Payload {
    /// The outfit without its Destiny 1 pieces: what Bungie's Destiny 2 API
    /// can put on a character.
    #[must_use]
    pub fn destiny2_only(&self) -> Self {
        Self {
            v: self.v,
            class: self.class,
            body: self.body,
            slots: self
                .slots
                .iter()
                .filter(|(_, piece)| piece.game == Game::Destiny2)
                .map(|(slot, piece)| (*slot, piece.clone()))
                .collect(),
            weapon: self.weapon.clone(),
            pose: self.pose.clone(),
            animation: self.animation.clone(),
        }
    }
}

/// Joint angles in degrees by skeleton bone name (`b_l_forearm`, …), as
/// the viewer applies them. `f64` so that stored angles read back as the
/// editor wrote them (an `f32` widened on output gains digits).
pub type PoseAngles = BTreeMap<String, [f64; 3]>;

/// The stored outfit, format v1. Every slot is optional; without a
/// weapon the guardian holds the editor's default one, without a pose it
/// stands in its class's pose (an empty pose is the skeleton's rest pose).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct Payload {
    /// Format version: always `1`.
    #[cfg_attr(feature = "openapi", schema(value_type = u8, minimum = 1, maximum = 1, example = 1))]
    pub v: V1,
    pub class: Class,
    /// Body morphology.
    pub body: Body,
    /// What each armor slot wears; an empty slot is left out.
    #[serde(default)]
    pub slots: BTreeMap<Slot, Piece>,
    /// The weapon in hand; without it the guardian holds the editor's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponPiece>,
    /// Joint angles in degrees `[x, y, z]` (at most 360 either way, at most
    /// 128 bones) by skeleton bone name (`b_head`, `b_r_forearm`, …).
    /// Without it the guardian stands in the class's pose.
    #[cfg_attr(feature = "openapi", schema(value_type = Option<BTreeMap<String, [f64; 3]>>))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<PoseAngles>,
    /// An animation the guardian plays instead of `pose`, by id: one of the
    /// editor's (`dfl_types::motion::Animation`). The API document lists them.
    #[cfg_attr(feature = "openapi", schema(example = "wave"))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
}
