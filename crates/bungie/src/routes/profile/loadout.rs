//! In-game loadouts (component 206).

use crate::prelude::*;

/// The loadouts of one character (component 206): one entry for each
/// in-game slot, saved or not.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Loadouts {
    #[serde(default)]
    pub(super) loadouts: Vec<Loadout>,
}

/// One in-game loadout slot.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    /// `DestinyLoadoutNameDefinition`; 0 on a slot never saved.
    #[serde(default)]
    pub name_hash: u32,
    /// `DestinyLoadoutColorDefinition`; 0 on a slot never saved.
    #[serde(default)]
    pub color_hash: u32,
    /// `DestinyLoadoutIconDefinition`; 0 on a slot never saved.
    #[serde(default)]
    pub icon_hash: u32,
    #[serde(default)]
    pub items: Vec<LoadoutItem>,
}

impl Loadout {
    /// Slots never saved have no items; a slot saved without one of its
    /// items has an entry with instance id 0 there.
    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.items.iter().any(|item| item.instance().is_some())
    }
}

/// An item of a loadout, by instance, with the plug of each of its sockets.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadoutItem {
    /// A decimal string in Bungie's JSON; "0" for no item.
    #[serde(default, deserialize_with = "instance_id")]
    pub(super) item_instance_id: String,
    /// By socket index; [`NO_PLUG`] where the loadout leaves the socket as
    /// it is.
    #[serde(default)]
    pub plug_item_hashes: Vec<u32>,
}

impl LoadoutItem {
    /// The item instance, `None` for an empty entry.
    #[must_use]
    pub fn instance(&self) -> Option<&str> {
        Some(self.item_instance_id.as_str()).filter(|id| !matches!(*id, "" | "0"))
    }
}

/// What `plugItemHashes` holds for a socket the loadout does not set (the
/// FNV-1 offset basis, Bungie's "no hash").
pub const NO_PLUG: u32 = 2_166_136_261;

/// An `int64` that Bungie writes as a string, a number or not at all.
fn instance_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(u64),
    }
    Ok(match Option::<Id>::deserialize(deserializer)? {
        Some(Id::Text(text)) => text,
        Some(Id::Number(number)) => number.to_string(),
        None => String::new(),
    })
}
