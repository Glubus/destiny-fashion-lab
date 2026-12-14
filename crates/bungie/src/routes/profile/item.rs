//! Items of the equipment, the inventory and the vault.

use crate::prelude::*;

#[derive(Debug, Deserialize)]
pub(super) struct ItemList {
    #[serde(default)]
    pub(super) items: Vec<Item>,
}

/// An item of the character's equipment (205), carried inventory (201) or
/// of the vault (102). Vault items sit in the vault bucket, whatever they
/// are.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub item_hash: u32,
    pub item_instance_id: Option<String>,
    pub bucket_hash: u32,
}
