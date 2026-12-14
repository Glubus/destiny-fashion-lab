//! `GET /Destiny2/Manifest/DestinyInventoryItemDefinition/{hash}/`.

use crate::prelude::*;

/// The parts of an item's `DestinyInventoryItemDefinition` that wearing an
/// outfit needs.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDefinition {
    /// 0 Titan, 1 Hunter, 2 Warlock, 3 any.
    #[serde(default)]
    pub class_type: i32,
    #[serde(default)]
    pub inventory: DefinitionInventory,
    #[serde(default)]
    pub sockets: DefinitionSockets,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionInventory {
    #[serde(default)]
    pub tier_type: i32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionSockets {
    /// By socket index, as the sockets of the item instances (305).
    #[serde(default)]
    pub socket_entries: Vec<SocketEntry>,
}

/// What an item's definition says of one socket.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocketEntry {
    /// The plug the socket holds when nothing was chosen: the default
    /// shader, the default ornament, a perk; 0 for none.
    #[serde(default)]
    pub single_initial_item_hash: u32,
    /// The plug set (`DestinyPlugSetDefinition`) that lists what can go in.
    pub reusable_plug_set_hash: Option<u32>,
}

impl ItemDefinition {
    /// `inventory.tierType` of exotic items.
    const EXOTIC: i32 = 6;

    #[must_use]
    pub const fn is_exotic(&self) -> bool {
        self.inventory.tier_type == Self::EXOTIC
    }
}

impl Client {
    /// The static definition of an item (`DestinyInventoryItemDefinition`),
    /// from Bungie's live manifest.
    ///
    /// # Errors
    /// [`Error`].
    pub async fn item_definition(&self, hash: u32) -> Result<ItemDefinition, Error> {
        self.api(
            format!("/Platform/Destiny2/Manifest/DestinyInventoryItemDefinition/{hash}/"),
            "",
        )
        .await
    }
}
