//! `GET /api/me/loadouts`: the characters of the account, what each wears
//! now and its in-game loadouts.

use crate::{account::Character, gallery::Piece, outfit::Payload};
use serde::{Deserialize, Serialize};

/// `GET /api/me/loadouts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    pub status: LoadoutsStatus,
    /// Most recently played first.
    pub characters: Vec<Owner>,
}

/// Whether Bungie let the loadouts be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadoutsStatus {
    Ready,
    /// The Bungie application lacks the scope to read the vault, the
    /// inventories and the loadouts.
    NeedsInventoryScope,
    /// Bungie has switched loadouts off for now.
    Unavailable,
}

impl LoadoutsStatus {
    /// Why the loadouts cannot be listed; empty for `Ready`.
    #[must_use]
    pub fn explanation(self) -> &'static str {
        match self {
            Self::Ready => "",
            Self::NeedsInventoryScope => {
                "Bungie does not let this site read your vault and loadouts: the site's Bungie application needs the permission \u{201c}Read your Destiny 2 vault and inventory\u{201d}, then sign in again."
            }
            Self::Unavailable => "Bungie has switched loadouts off for now, try again later.",
        }
    }
}

/// A character with what it wears and its loadouts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Owner {
    #[serde(flatten)]
    pub character: Character,
    pub equipped: Equipped,
    pub loadouts: Vec<Loadout>,
}

/// What a character wears now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Equipped {
    pub payload: Payload,
    pub skipped: Vec<String>,
    pub look: Vec<Piece>,
}

/// One in-game loadout, as an outfit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loadout {
    /// Slot among the character's loadouts, from 0.
    pub index: usize,
    pub name: String,
    /// The icon the loadout shows in game, a path relative to `https://www.bungie.net`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The color tile behind the icon, a path relative to `https://www.bungie.net`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub payload: Payload,
    /// What the catalog cannot show, one readable line each.
    pub skipped: Vec<String>,
    pub look: Vec<Piece>,
}
