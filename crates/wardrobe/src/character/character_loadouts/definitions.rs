//! What the mapping of a character's loadouts looks things up in.

use std::collections::HashMap;

use bungie::{self, NO_PLUG, Profile};
use loco_rs::prelude::*;

use crate::{Error, character_outfit::weapon_buckets};
use catalog::items;
use catalog::items::ModelExt as _;
use catalog::manifest::definitions::ModelExt as _;
use catalog::manifest::definitions::{self, Kind as Definition};
use dfl_types::game::Game;

/// What the mapping looks things up in.
#[derive(Debug, Default)]
pub struct Definitions {
    pub catalog: HashMap<u32, items::Model>,
    /// Bucket of the weapons of the catalog.
    pub weapon_buckets: HashMap<u32, u32>,
    pub names: HashMap<u32, String>,
    pub icons: HashMap<u32, String>,
    pub colors: HashMap<u32, String>,
}

impl Definitions {
    pub(super) async fn find(
        db: &DatabaseConnection,
        profile: &Profile,
        character_id: &str,
        saved: &[(usize, &bungie::Loadout)],
    ) -> Result<Self, Error> {
        let mut hashes = Vec::new();
        for (_, loadout) in saved {
            for item in &loadout.items {
                let Some(found) = item
                    .instance()
                    .and_then(|instance| profile.item_of_instance(character_id, instance))
                else {
                    continue;
                };
                hashes.push(found.item_hash);
                hashes.extend(
                    item.plug_item_hashes
                        .iter()
                        .copied()
                        .filter(|h| *h != NO_PLUG),
                );
            }
        }
        hashes.sort_unstable();
        hashes.dedup();
        let catalog = items::Model::find_by_hashes(db, Game::Destiny2, &hashes).await?;

        let weapon_buckets = weapon_buckets(db, &catalog).await?;
        let name_hashes: Vec<u32> = saved.iter().map(|(_, loadout)| loadout.name_hash).collect();
        let icon_hashes: Vec<u32> = saved.iter().map(|(_, loadout)| loadout.icon_hash).collect();
        let color_hashes: Vec<u32> = saved
            .iter()
            .map(|(_, loadout)| loadout.color_hash)
            .collect();
        Ok(Self {
            catalog,
            weapon_buckets,
            names: definitions::Model::values(db, Definition::LoadoutName, &name_hashes).await?,
            icons: definitions::Model::values(db, Definition::LoadoutIcon, &icon_hashes).await?,
            colors: definitions::Model::values(db, Definition::LoadoutColor, &color_hashes).await?,
        })
    }
}
