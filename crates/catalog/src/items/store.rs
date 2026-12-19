use std::collections::BTreeMap;

use dfl_types::game::Game;
use sea_orm::ActiveValue;

use super::{ActiveModel, look::look_key};
use crate::manifest::placement::Placement;

/// A catalog row ready to be inserted.
#[derive(Debug, Clone)]
pub struct Entry {
    pub game: Game,
    pub hash: u32,
    pub placement: Placement,
    pub name: String,
    pub icon: Option<String>,
    /// The season number (23 is the Season of the Wish), see `Seasons`.
    pub season: Option<u32>,
    pub collectible_hash: Option<u32>,
    /// Where the item comes from, see [`clean_source`].
    pub source: Option<String>,
    pub asset: serde_json::Value,
    /// Dye investment hash → dye channel: 0 plate, 1 cloth, 2 suit for armor,
    /// ornaments and shaders; 0..2 = Weapon1..3 for weapons.
    pub dye_slots: BTreeMap<u32, u8>,
}

impl From<Entry> for ActiveModel {
    fn from(entry: Entry) -> Self {
        let Placement {
            kind,
            class,
            slot,
            exotic,
        } = entry.placement;
        let look_key = look_key(entry.placement, &entry.name, &entry.asset);
        Self {
            game: ActiveValue::Set(entry.game.as_str().to_owned()),
            hash: ActiveValue::Set(i64::from(entry.hash)),
            kind: ActiveValue::Set(kind.as_str().to_owned()),
            class: ActiveValue::Set(class.map(|c| c.as_str().to_owned())),
            slot: ActiveValue::Set(slot.map(|s| s.as_str().to_owned())),
            name: ActiveValue::Set(entry.name),
            icon: ActiveValue::Set(entry.icon),
            season: ActiveValue::Set(entry.season.map(i64::from)),
            exotic: ActiveValue::Set(exotic),
            look_key: ActiveValue::Set(look_key),
            collectible_hash: ActiveValue::Set(entry.collectible_hash.map(i64::from)),
            source: ActiveValue::Set(entry.source),
            asset: ActiveValue::Set(entry.asset),
            dye_slots: ActiveValue::Set(serde_json::json!(entry.dye_slots)),
            ..Default::default()
        }
    }
}
