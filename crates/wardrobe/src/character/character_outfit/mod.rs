//! The outfit a Bungie character wears, in this site's format.
//!
//! Bungie reports the equipped item of each bucket (component 205) and, per
//! item instance, the plug held by each socket (component 305). An applied
//! ornament or shader is a plug; the equipped item stays the base armor.

mod assembly;

pub use assembly::{Assembly, Plugs, known_plugs};

use std::collections::{BTreeSet, HashMap};

use bungie::{Character, Item, Profile, Socket};
use dfl_types::game::Game;
use dfl_types::guardian::{Body, Class};
use loco_rs::prelude::*;

use crate::Error;
use crate::outfits::Payload;
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
use catalog::manifest::definitions::ModelExt as _;
use catalog::manifest::definitions::{self, Kind as Definition};

/// Bucket of the kinetic weapon, the one the guardian holds in the viewer.
pub const KINETIC_BUCKET: u32 = 1_498_876_634;
/// The plug of an empty shader socket: it renders like no shader.
pub const DEFAULT_SHADER: u32 = 4_248_210_736;

/// What of a character's gear the catalog can show.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterOutfit {
    pub payload: Payload,
    /// What was left out and why, for display.
    pub skipped: Vec<String>,
    /// Armor slots whose piece is no longer anywhere (dismantled): they
    /// are empty in the payload.
    pub gone: BTreeSet<Slot>,
}

impl CharacterOutfit {
    /// Maps the gear of `character` (of `class`) in `profile`, which must
    /// hold components 205 and 305, onto the catalog.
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
        let catalog =
            items::Model::find_by_hashes(db, Game::Destiny2, &worn_hashes(profile, id)).await?;
        Ok(Self::map(class, character.body(), profile, id, &catalog))
    }

    /// The pure part of [`Self::build`]: the equipped item of each armor
    /// bucket and of the kinetic bucket, through [`Assembly`]'s rules.
    #[must_use]
    pub fn map(
        class: Class,
        body: Body,
        profile: &Profile,
        character_id: &str,
        catalog: &HashMap<u32, items::Model>,
    ) -> Self {
        let mut assembly = Assembly::default();
        for worn in profile.equipment(character_id) {
            let plugs = known_plugs(socket_plugs(profile, worn), catalog);
            let known = catalog.get(&worn.item_hash);
            if let Some(slot) = Slot::from_bucket(worn.bucket_hash) {
                assembly.armor(class, slot, known, &plugs);
            } else if worn.bucket_hash == KINETIC_BUCKET {
                assembly.kinetic(known, &plugs);
            }
        }
        assembly.finish(class, body)
    }
}

/// The bucket of each weapon of `catalog`, by weapon hash, from the
/// manifest: a weapon of a loadout is the kinetic one by its definition.
pub(crate) async fn weapon_buckets(
    db: &DatabaseConnection,
    catalog: &HashMap<u32, items::Model>,
) -> Result<HashMap<u32, u32>, Error> {
    let weapons: Vec<u32> = catalog
        .iter()
        .filter(|(_, item)| item.kind == Kind::Weapon.as_str())
        .map(|(hash, _)| *hash)
        .collect();
    Ok(
        definitions::Model::values(db, Definition::WeaponBucket, &weapons)
            .await?
            .into_iter()
            .filter_map(|(hash, bucket)| Some((hash, bucket.parse().ok()?)))
            .collect(),
    )
}

/// Hashes of the items worn in the buckets we show, and of their plugs.
fn worn_hashes(profile: &Profile, character_id: &str) -> Vec<u32> {
    profile
        .equipment(character_id)
        .iter()
        .filter(|worn| shown(worn.bucket_hash))
        .flat_map(|worn| std::iter::once(worn.item_hash).chain(socket_plugs(profile, worn)))
        .collect()
}

fn shown(bucket: u32) -> bool {
    bucket == KINETIC_BUCKET || Slot::from_bucket(bucket).is_some()
}

fn sockets<'a>(profile: &'a Profile, worn: &Item) -> &'a [Socket] {
    worn.item_instance_id
        .as_deref()
        .map_or(&[], |instance| profile.sockets(instance))
}

/// The plugs the enabled sockets of an item hold.
fn socket_plugs<'a>(profile: &'a Profile, worn: &Item) -> impl Iterator<Item = u32> + 'a {
    sockets(profile, worn)
        .iter()
        .filter(|socket| socket.is_enabled)
        .filter_map(|socket| socket.plug_hash)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::{CHEST_BUCKET, HELMET_BUCKET, model};

    const ARMS_BUCKET: u32 = 3_551_918_588;
    const LEGS_BUCKET: u32 = 20_886_954;

    fn catalog() -> HashMap<u32, items::Model> {
        let titan = Some(Class::Titan);
        let hunter = Some(Class::Hunter);
        let helmet = Some(Slot::Helmet);
        [
            model(1001, Kind::Armor, titan, helmet, true),
            model(1002, Kind::Armor, titan, helmet, false),
            model(1003, Kind::Armor, hunter, helmet, false),
            model(1004, Kind::Armor, titan, Some(Slot::Arms), false),
            model(1005, Kind::Armor, titan, Some(Slot::Arms), false),
            model(1006, Kind::Armor, titan, Some(Slot::Arms), true),
            model(2001, Kind::Ornament, titan, helmet, true),
            model(2002, Kind::Ornament, None, helmet, false),
            model(2003, Kind::Ornament, titan, Some(Slot::Arms), false),
            model(3001, Kind::Shader, None, None, false),
            model(4001, Kind::Weapon, None, None, true),
        ]
        .into_iter()
        .map(|item| (u32::try_from(item.hash).expect("small hash"), item))
        .collect()
    }

    fn profile(items: &serde_json::Value, sockets: &serde_json::Value) -> Profile {
        serde_json::from_value(json!({
            "characterEquipment": { "data": { "c1": { "items": items } } },
            "itemComponents": { "sockets": { "data": sockets } },
        }))
        .expect("valid profile")
    }

    fn worn(hash: u32, bucket: u32, instance: &str) -> serde_json::Value {
        json!({ "itemHash": hash, "bucketHash": bucket, "itemInstanceId": instance })
    }

    fn plugs(hashes: &[u32]) -> serde_json::Value {
        let sockets: Vec<_> = hashes
            .iter()
            .map(|hash| json!({ "plugHash": hash, "isEnabled": true, "isVisible": true }))
            .collect();
        json!({ "sockets": sockets })
    }

    #[test]
    fn maps_armor_ornament_shader_and_weapon() {
        let profile = profile(
            &json!([
                worn(1001, HELMET_BUCKET, "i1"),
                worn(1004, ARMS_BUCKET, "i2"),
                worn(4001, KINETIC_BUCKET, "i3"),
            ]),
            &json!({
                // perks the catalog does not know, an ornament, a shader
                "i1": plugs(&[555, 2001, 3001]),
                "i2": plugs(&[DEFAULT_SHADER, 2003]),
                "i3": plugs(&[3001]),
            }),
        );
        let outfit = CharacterOutfit::map(Class::Titan, Body::Female, &profile, "c1", &catalog());
        let expected: Payload = serde_json::from_value(json!({
            "v": 1,
            "class": "titan",
            "body": "female",
            "slots": {
                "helmet": { "item": 1001, "ornament": 2001, "shader": 3001 },
                "arms": { "item": 1004, "ornament": 2003 },
            },
            "weapon": { "item": 4001, "shader": 3001 },
        }))
        .expect("valid payload");
        assert_eq!(outfit.payload, expected);
        assert!(outfit.skipped.is_empty(), "{:?}", outfit.skipped);
    }

    #[test]
    fn lists_what_the_catalog_cannot_show() {
        let profile = profile(
            &json!([
                worn(9999, HELMET_BUCKET, "i1"),  // unknown armor
                worn(1003, CHEST_BUCKET, "i2"),   // hunter armor on a titan
                worn(1002, LEGS_BUCKET, "i3"),    // titan helmet in the legs bucket
                worn(9998, KINETIC_BUCKET, "i4"), // unknown weapon
                worn(1004, ARMS_BUCKET, "i5"),    // fine
            ]),
            &json!({}),
        );
        let outfit = CharacterOutfit::map(Class::Titan, Body::Male, &profile, "c1", &catalog());
        assert_eq!(
            outfit.payload.slots.keys().copied().collect::<Vec<_>>(),
            [Slot::Arms]
        );
        assert_eq!(outfit.payload.weapon, None);
        assert_eq!(outfit.skipped.len(), 4, "{:?}", outfit.skipped);
        assert!(outfit.skipped[0].starts_with("Helmet: "));
        assert!(outfit.skipped[3].starts_with("Kinetic weapon: "));
    }

    #[test]
    fn ornaments_must_fit_the_slot_the_class_and_the_item() {
        // 2001 is an exotic ornament, 2003 is for the gauntlets: neither
        // fits a legendary helmet; the shared ornament 2002 does.
        let profile = profile(
            &json!([worn(1002, HELMET_BUCKET, "i1")]),
            &json!({ "i1": plugs(&[2001, 2003, 2002]) }),
        );
        let outfit = CharacterOutfit::map(Class::Titan, Body::Male, &profile, "c1", &catalog());
        assert_eq!(outfit.payload.slots[&Slot::Helmet].ornament, Some(2002));
    }

    #[test]
    fn another_legendary_pieces_look_is_an_ornament() {
        // Transmog: the ornament socket holds an armor piece. Another
        // legendary piece of the slot counts; an exotic one, or the piece
        // itself, does not.
        let ornament_among = |hashes: &[u32]| {
            let wearing = profile(
                &json!([worn(1004, ARMS_BUCKET, "i1")]),
                &json!({ "i1": plugs(hashes) }),
            );
            CharacterOutfit::map(Class::Titan, Body::Male, &wearing, "c1", &catalog())
                .payload
                .slots[&Slot::Arms]
                .ornament
        };
        assert_eq!(ornament_among(&[1006, 1004, 1005]), Some(1005));
        assert_eq!(ornament_among(&[1006, 1004]), None);
    }
}
