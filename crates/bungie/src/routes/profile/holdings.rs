//! Collectibles and plug sets of the profile, and what an account holds.

use std::collections::HashMap;

use crate::prelude::*;

/// Collectible hash (as a string) → state, of component 800.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Collectibles {
    #[serde(default)]
    pub(super) collectibles: HashMap<String, CollectibleState>,
}

#[derive(Debug, Deserialize)]
pub(super) struct CollectibleState {
    #[serde(default)]
    pub(super) state: u32,
}

/// `DestinyCollectibleState.NotAcquired`: the account never got it.
pub(super) const COLLECTIBLE_NOT_ACQUIRED: u32 = 1;

/// What an account has, as hashes of the profile's own vocabulary.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Holdings {
    /// Hashes of the items it carries, wears or stores, and of the plugs it
    /// unlocked (shaders, ornaments).
    pub items: Vec<u32>,
    /// Hashes of the collectibles it acquired.
    pub collectibles: Vec<u32>,
}

/// The reusable plugs of a plug set hash (`DestinyPlugSetDefinition`) and
/// whether the player can use each, as the profile reports them.
#[derive(Debug, Default, Deserialize)]
pub(super) struct PlugSets {
    #[serde(default)]
    pub(super) plugs: HashMap<String, Vec<PlugState>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PlugState {
    pub(super) plug_item_hash: u32,
    #[serde(default)]
    pub(super) enabled: bool,
}
