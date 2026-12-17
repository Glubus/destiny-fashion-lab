//! The in-game loadouts of a Bungie character, in this site's format.
//!
//! A loadout (component 206) lists item instances, and for each the plug
//! of every socket (`plugItemHashes`, by socket index). An instance is
//! looked up among what the character wears (205), carries (201) and the
//! vault (102); the loadout's ornament and shader are among the plugs, and
//! are mapped with the rules of [`CharacterOutfit`].
//!
//! Vault items sit in the vault bucket, so the slot of an armor piece
//! comes from the catalog, and a weapon is the kinetic one when its
//! definition says so (`manifest_definitions`), or when it is carried in
//! the kinetic bucket.

use std::collections::HashMap;

use bungie::{self, Character, NO_PLUG, Profile, Withheld};
use dfl_types::guardian::{Body, Class};
use loco_rs::prelude::*;

use super::character_outfit::{Assembly, CharacterOutfit, KINETIC_BUCKET, known_plugs};
use crate::Error;
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
use catalog::manifest::definitions::ModelExt as _;
use catalog::manifest::definitions::{self, Kind as Definition};

/// What a character's in-game loadouts are, or why they cannot be read.
#[derive(Debug, Clone, PartialEq)]
pub enum CharacterLoadouts {
    /// The saved loadouts, by slot.
    Ready(Vec<Loadout>),
    /// Bungie withholds the data they come from.
    Withheld(Withheld),
}

/// One saved loadout.
#[derive(Debug, Clone, PartialEq)]
pub struct Loadout {
    /// Slot among the character's loadouts, from 0.
    pub index: usize,
    /// Its name in the game; "Loadout 3" when the definition is unknown.
    pub name: String,
    /// Bungie path of the icon it shows in game, when its definition is known.
    pub icon: Option<String>,
    /// Bungie path of the color tile behind the icon, when its definition is known.
    pub color: Option<String>,
    /// The fashion of the loadout.
    pub outfit: CharacterOutfit,
}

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

impl CharacterLoadouts {
    /// Maps the loadouts of `character` (of `class`) in `profile`, which
    /// must hold components 200, 205, 201, 102 and 206.
    ///
    /// # Errors
    /// Database errors.
    pub async fn build(
        db: &DatabaseConnection,
        profile: &Profile,
        character: &Character,
        class: Class,
    ) -> Result<Self, Error> {
        let id = &character.character_id;
        let saved = match profile.saved_loadouts(id) {
            Ok(saved) => saved,
            Err(withheld) => return Ok(Self::Withheld(withheld)),
        };
        let definitions = Definitions::find(db, profile, id, &saved).await?;
        Ok(Self::Ready(map(
            class,
            character.body(),
            profile,
            id,
            &saved,
            &definitions,
        )))
    }
}

impl Definitions {
    async fn find(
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
        let catalog = items::Model::find_by_hashes(db, &hashes).await?;

        let weapons: Vec<u32> = catalog
            .iter()
            .filter(|(_, item)| item.kind == Kind::Weapon.as_str())
            .map(|(hash, _)| *hash)
            .collect();
        let weapon_buckets = definitions::Model::values(db, Definition::WeaponBucket, &weapons)
            .await?
            .into_iter()
            .filter_map(|(hash, bucket)| Some((hash, bucket.parse().ok()?)))
            .collect();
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

/// The pure part of [`CharacterLoadouts::build`].
///
/// Each item of a loadout goes by what the catalog says it is: armor to
/// its slot, the kinetic weapon to the weapon. Subclasses, ghosts, the
/// other weapons and everything else the catalog does not hold are left
/// out without a word, because from the vault nothing tells an armor piece
/// that lacks 3D data from a subclass; only what sits in an armor or
/// kinetic bucket (worn or carried) is reported when unknown. An item that
/// is nowhere (dismantled) is reported once for the loadout.
#[must_use]
pub fn map(
    class: Class,
    body: Body,
    profile: &Profile,
    character_id: &str,
    saved: &[(usize, &bungie::Loadout)],
    definitions: &Definitions,
) -> Vec<Loadout> {
    saved
        .iter()
        .map(|&(index, loadout)| {
            let mut assembly = Assembly::default();
            let mut missing = 0_usize;
            for item in &loadout.items {
                let Some(instance) = item.instance() else {
                    continue;
                };
                let Some(found) = profile.item_of_instance(character_id, instance) else {
                    missing += 1;
                    continue;
                };
                let plugs = known_plugs(
                    item.plug_item_hashes
                        .iter()
                        .copied()
                        .filter(|h| *h != NO_PLUG),
                    &definitions.catalog,
                );
                let known = definitions.catalog.get(&found.item_hash);
                let kind = known.map(|item| item.kind.as_str());
                if kind == Some(Kind::Armor.as_str()) {
                    if let Some(slot) = known
                        .and_then(|item| item.slot.as_deref())
                        .and_then(Slot::from_name)
                    {
                        assembly.armor(class, slot, known, &plugs);
                    }
                } else if kind == Some(Kind::Weapon.as_str()) {
                    let bucket = definitions
                        .weapon_buckets
                        .get(&found.item_hash)
                        .copied()
                        .unwrap_or(found.bucket_hash);
                    if bucket == KINETIC_BUCKET {
                        assembly.kinetic(known, &plugs);
                    }
                } else if known.is_none() {
                    if let Some(slot) = Slot::from_bucket(found.bucket_hash) {
                        assembly.armor(class, slot, None, &plugs);
                    } else if found.bucket_hash == KINETIC_BUCKET {
                        assembly.kinetic(None, &plugs);
                    }
                }
            }
            if missing > 0 {
                assembly.gone(missing);
            }
            Loadout {
                index,
                name: definitions
                    .names
                    .get(&loadout.name_hash)
                    .cloned()
                    .unwrap_or_else(|| format!("Loadout {}", index + 1)),
                icon: definitions.icons.get(&loadout.icon_hash).cloned(),
                color: definitions.colors.get(&loadout.color_hash).cloned(),
                outfit: assembly.finish(class, body),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::*;
    use crate::outfits::Payload;

    const HELMET_BUCKET: u32 = 3_448_274_439;
    const VAULT: u32 = 138_197_802;
    const ENERGY_BUCKET: u32 = 2_465_295_065;

    fn entry(hash: i64, kind: Kind, class: Option<Class>, slot: Option<Slot>) -> items::Model {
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
            exotic: false,
            asset: json!({}),
            dye_slots: json!({}),
            look_key: String::new(),
            collectible_hash: None,
            source: None,
            colors: None,
            palette: None,
        }
    }

    fn definitions() -> Definitions {
        let titan = Some(Class::Titan);
        let catalog = [
            entry(1002, Kind::Armor, titan, Some(Slot::Helmet)),
            entry(1004, Kind::Armor, titan, Some(Slot::Arms)),
            entry(1006, Kind::Armor, titan, Some(Slot::Chest)),
            entry(1008, Kind::Armor, titan, Some(Slot::Legs)),
            entry(1010, Kind::Armor, titan, Some(Slot::ClassItem)),
            entry(2002, Kind::Ornament, None, Some(Slot::Helmet)),
            entry(3001, Kind::Shader, None, None),
            entry(4001, Kind::Weapon, None, None),
            entry(4002, Kind::Weapon, None, None),
        ]
        .into_iter()
        .map(|item| (u32::try_from(item.hash).expect("small hash"), item))
        .collect();
        Definitions {
            catalog,
            weapon_buckets: [(4001, KINETIC_BUCKET), (4002, ENERGY_BUCKET)].into(),
            names: [(10, "PvE".to_owned())].into(),
            ..Definitions::default()
        }
    }

    /// Instances: i1 a vaulted helmet, i2 worn gauntlets, i3 a vaulted
    /// kinetic weapon, i4 a vaulted energy weapon, i5 an unknown item in
    /// the vault, i6 an unknown helmet carried by the character, i7 to i9
    /// vaulted chest armor, leg armor and class item.
    fn profile(loadouts: &Value) -> Profile {
        serde_json::from_value(json!({
            "characterEquipment": { "data": { "c1": { "items": [
                { "itemHash": 1004, "bucketHash": 3_551_918_588_u32, "itemInstanceId": "i2" },
            ] } } },
            "characterInventories": { "data": { "c1": { "items": [
                { "itemHash": 9006, "bucketHash": HELMET_BUCKET, "itemInstanceId": "i6" },
            ] } } },
            "profileInventory": { "data": { "items": [
                { "itemHash": 1002, "bucketHash": VAULT, "itemInstanceId": "i1" },
                { "itemHash": 4001, "bucketHash": VAULT, "itemInstanceId": "i3" },
                { "itemHash": 4002, "bucketHash": VAULT, "itemInstanceId": "i4" },
                { "itemHash": 9005, "bucketHash": VAULT, "itemInstanceId": "i5" },
                { "itemHash": 1006, "bucketHash": VAULT, "itemInstanceId": "i7" },
                { "itemHash": 1008, "bucketHash": VAULT, "itemInstanceId": "i8" },
                { "itemHash": 1010, "bucketHash": VAULT, "itemInstanceId": "i9" },
            ] } },
            "characterLoadouts": { "data": { "c1": { "loadouts": loadouts } } },
        }))
        .expect("valid profile")
    }

    fn run(loadouts: &Value) -> Vec<Loadout> {
        let profile = profile(loadouts);
        let saved = profile.saved_loadouts("c1").expect("readable");
        map(
            Class::Titan,
            Body::Female,
            &profile,
            "c1",
            &saved,
            &definitions(),
        )
    }

    #[test]
    fn maps_vault_items_ornaments_shaders_and_the_kinetic_weapon() {
        let found = run(&json!([
            { "colorHash": 0, "iconHash": 0, "nameHash": 0, "items": [] },
            {
                "colorHash": 20, "iconHash": 30, "nameHash": 10,
                "items": [
                    // vaulted helmet: a perk, the ornament, the shader, and a
                    // socket the loadout leaves alone
                    { "itemInstanceId": "i1", "plugItemHashes": [555, 2002, 3001, NO_PLUG] },
                    { "itemInstanceId": "i2", "plugItemHashes": [NO_PLUG] },
                    { "itemInstanceId": "i3", "plugItemHashes": [3001] },
                    { "itemInstanceId": "i4", "plugItemHashes": [3001] },
                    { "itemInstanceId": "i5", "plugItemHashes": [] },
                    { "itemInstanceId": "0", "plugItemHashes": [] },
                ],
            },
        ]));
        assert_eq!(found.len(), 1, "the slot never saved is not listed");
        let loadout = &found[0];
        assert_eq!(loadout.index, 1);
        assert_eq!(loadout.name, "PvE");
        let expected: Payload = serde_json::from_value(json!({
            "v": 1,
            "class": "titan",
            "body": "female",
            "slots": {
                "helmet": { "item": 1002, "ornament": 2002, "shader": 3001 },
                "arms": { "item": 1004 },
            },
            "weapon": { "item": 4001, "shader": 3001 },
        }))
        .expect("valid payload");
        assert_eq!(loadout.outfit.payload, expected);
        assert!(
            loadout.outfit.skipped.is_empty(),
            "{:?}",
            loadout.outfit.skipped
        );
    }

    #[test]
    fn reports_what_it_can_tell_is_missing() {
        let found = run(&json!([{
            "colorHash": 99, "iconHash": 99, "nameHash": 99,
            "items": [
                { "itemInstanceId": "i6", "plugItemHashes": [] }, // carried helmet, unknown
                { "itemInstanceId": "i5", "plugItemHashes": [] }, // vaulted, unknown: silent
                { "itemInstanceId": 777, "plugItemHashes": [] },  // not anywhere
            ],
        }]));
        let loadout = &found[0];
        assert_eq!(loadout.name, "Loadout 1");
        assert_eq!(
            loadout.outfit.skipped,
            [
                "Helmet: this armor is not in the catalog",
                "1 item of this loadout is no longer in your inventory or vault",
            ]
        );
    }

    #[test]
    fn the_armor_slot_left_empty_is_the_piece_gone() {
        let found = run(&json!([{
            "colorHash": 0, "iconHash": 0, "nameHash": 10,
            "items": [
                { "itemInstanceId": "i2", "plugItemHashes": [] },
                { "itemInstanceId": "i7", "plugItemHashes": [] },
                { "itemInstanceId": "i8", "plugItemHashes": [] },
                { "itemInstanceId": "i9", "plugItemHashes": [] },
                { "itemInstanceId": "777", "plugItemHashes": [] }, // the helmet, dismantled
                { "itemInstanceId": "778", "plugItemHashes": [] }, // a weapon, dismantled
            ],
        }]));
        let outfit = &found[0].outfit;
        assert_eq!(outfit.gone, BTreeSet::from([Slot::Helmet]));
        assert!(!outfit.payload.slots.contains_key(&Slot::Helmet));
        assert_eq!(
            outfit.skipped,
            [
                "Helmet: no longer in your inventory or vault",
                "1 other item of this loadout is no longer in your inventory or vault",
            ]
        );
    }

    #[test]
    fn a_slot_with_only_empty_items_is_not_saved() {
        let found = run(&json!([
            { "colorHash": 20, "iconHash": 30, "nameHash": 10,
              "items": [{ "itemInstanceId": "0", "plugItemHashes": [] }] },
        ]));
        assert!(found.is_empty());
    }

    #[test]
    fn says_why_loadouts_are_withheld() {
        let read = |profile: Value| -> Result<usize, Withheld> {
            serde_json::from_value::<Profile>(profile)
                .expect("valid profile")
                .saved_loadouts("c1")
                .map(|saved| saved.len())
        };
        // Present without data: the scope is missing.
        let without_scope = json!({
            "characterLoadouts": { "privacy": 2 },
            "characterInventories": { "privacy": 2 },
            "profileInventory": { "privacy": 2 },
        });
        assert_eq!(read(without_scope), Err(Withheld::MissingScope));
        // The inventories are there but not the loadouts.
        let inventories_only = json!({
            "characterLoadouts": { "privacy": 2 },
            "characterInventories": { "data": {} },
            "profileInventory": { "data": { "items": [] } },
        });
        assert_eq!(read(inventories_only), Err(Withheld::MissingScope));
        // The vault is withheld on its own.
        let no_vault = json!({
            "characterLoadouts": { "data": {} },
            "characterInventories": { "data": {} },
        });
        assert_eq!(read(no_vault), Err(Withheld::MissingScope));
        let disabled = json!({
            "characterLoadouts": { "disabled": true },
            "characterInventories": { "data": {} },
            "profileInventory": { "data": { "items": [] } },
        });
        assert_eq!(read(disabled), Err(Withheld::Disabled));
        let nothing_saved = json!({
            "characterLoadouts": { "data": { "c1": { "loadouts": [
                { "colorHash": 0, "iconHash": 0, "nameHash": 0, "items": [] },
            ] } } },
            "characterInventories": { "data": {} },
            "profileInventory": { "data": { "items": [] } },
        });
        assert_eq!(read(nothing_saved), Ok(0));
    }
}
