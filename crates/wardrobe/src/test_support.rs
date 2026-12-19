//! Fixtures the tests of several modules share.

use dfl_types::guardian::Class;
use serde_json::json;

use catalog::items::{self, Kind, Slot};

/// Bucket of the helmet.
pub const HELMET_BUCKET: u32 = 3_448_274_439;
/// Bucket of the chest armor.
pub const CHEST_BUCKET: u32 = 14_239_492;
/// Bucket of the energy weapon.
pub const ENERGY_BUCKET: u32 = 2_465_295_065;

/// A catalog row `hash` of this `kind`, named `Item <hash>`.
pub fn model(
    hash: i64,
    kind: Kind,
    class: Option<Class>,
    slot: Option<Slot>,
    exotic: bool,
) -> items::Model {
    items::Model {
        created_at: chrono::Utc::now().into(),
        updated_at: chrono::Utc::now().into(),
        id: hash,
        hash,
        kind: kind.as_str().to_owned(),
        class: class.map(|c| c.as_str().to_owned()),
        slot: slot.map(|s| s.as_str().to_owned()),
        name: format!("Item {hash}"),
        icon: None,
        season: None,
        exotic,
        asset: json!({}),
        dye_slots: json!({}),
        look_key: String::new(),
        collectible_hash: None,
        source: None,
        colors: None,
        palette: None,
        game: "destiny2".to_owned(),
    }
}
