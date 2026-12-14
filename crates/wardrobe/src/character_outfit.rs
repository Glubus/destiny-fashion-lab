//! The outfit a Bungie character wears, in this site's format.
//!
//! Bungie reports the equipped item of each bucket (component 205) and, per
//! item instance, the plug held by each socket (component 305). An applied
//! ornament or shader is a plug; the equipped item stays the base armor.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bungie::{Character, Item, Profile, Socket};
use dfl_types::guardian::{Body, Class};
use loco_rs::prelude::*;

use super::outfits::{Payload, Piece, V1, WeaponPiece};
use crate::{Error, OutfitError};
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};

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
        let catalog = items::Model::find_by_hashes(db, &worn_hashes(profile, id)).await?;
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

/// The catalog entries among a gear piece's plugs, with their hashes.
pub type Plugs<'a> = Vec<(u32, &'a items::Model)>;

/// The pieces of an outfit as they are mapped one by one, whatever they
/// come from (the gear a character wears, an in-game loadout).
///
/// An armor piece is kept when it is armor of the class for its slot in
/// the catalog. Among its plugs, the first that is an ornament fitting the
/// slot (the rules of `NewOutfit::problems`) and the first shader come
/// along. Plugs the catalog does not know are not reported: nearly all of
/// them are perks and mods.
#[derive(Debug, Default)]
pub struct Assembly {
    slots: BTreeMap<Slot, Piece>,
    weapon: Option<WeaponPiece>,
    skipped: Vec<String>,
    /// Armor slots that had a piece the catalog could not take.
    refused: BTreeSet<Slot>,
    gone: BTreeSet<Slot>,
}

impl Assembly {
    /// Puts `item` in `slot`, or says why it cannot be.
    pub fn armor(
        &mut self,
        class: Class,
        slot: Slot,
        item: Option<&items::Model>,
        plugs: &[(u32, &items::Model)],
    ) {
        match armor_piece(class, slot, item, plugs) {
            Ok(piece) => {
                self.slots.insert(slot, piece);
            }
            Err(reason) => {
                self.refused.insert(slot);
                self.skipped.push(format!("{}: {reason}", slot.label()));
            }
        }
    }

    /// Makes `item` the kinetic weapon, or says why it cannot be.
    pub fn kinetic(&mut self, item: Option<&items::Model>, plugs: &[(u32, &items::Model)]) {
        match weapon_piece(item, plugs) {
            Ok(piece) => self.weapon = Some(piece),
            Err(reason) => self.skipped.push(format!("Kinetic weapon: {reason}")),
        }
    }

    /// Notes something that was left out.
    pub fn skip(&mut self, reason: String) {
        self.skipped.push(reason);
    }

    /// Notes that `count` items of the outfit are no longer anywhere.
    /// An in-game loadout holds a piece in every armor slot, so the armor
    /// slots nothing filled are theirs, when there are no more of them than
    /// items gone (a vaulted piece the catalog lacks also leaves its slot
    /// empty, without a word); the rest, weapons, are only counted.
    pub fn gone(&mut self, count: usize) {
        let empty: Vec<Slot> = Slot::ALL
            .into_iter()
            .filter(|slot| !self.slots.contains_key(slot) && !self.refused.contains(slot))
            .collect();
        let mut uncounted = count;
        if !empty.is_empty() && empty.len() <= count {
            for slot in empty {
                self.skipped
                    .push(format!("{}: {NOT_ANYWHERE}", slot.label()));
                self.gone.insert(slot);
            }
            uncounted = count - self.gone.len();
        }
        if uncounted > 0 {
            let other = if uncounted < count { " other" } else { "" };
            self.skipped.push(if uncounted == 1 {
                format!("1{other} item of this loadout is {NOT_ANYWHERE}")
            } else {
                format!("{uncounted}{other} items of this loadout are {NOT_ANYWHERE}")
            });
        }
    }

    #[must_use]
    pub fn finish(self, class: Class, body: Body) -> CharacterOutfit {
        CharacterOutfit {
            payload: Payload {
                v: V1,
                class,
                body,
                slots: self.slots,
                weapon: self.weapon,
                pose: None,
                animation: None,
            },
            skipped: self.skipped,
            gone: self.gone,
        }
    }
}

/// Where a piece gone from the account is not.
const NOT_ANYWHERE: &str = "no longer in your inventory or vault";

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

/// The catalog entries among `hashes`.
pub fn known_plugs(
    hashes: impl IntoIterator<Item = u32>,
    catalog: &HashMap<u32, items::Model>,
) -> Plugs<'_> {
    hashes
        .into_iter()
        .filter_map(|hash| Some((hash, catalog.get(&hash)?)))
        .collect()
}

fn shader(plugs: &[(u32, &items::Model)]) -> Option<u32> {
    plugs
        .iter()
        .find(|(hash, plug)| plug.kind == Kind::Shader.as_str() && *hash != DEFAULT_SHADER)
        .map(|(hash, _)| *hash)
}

fn armor_piece(
    class: Class,
    slot: Slot,
    item: Option<&items::Model>,
    plugs: &[(u32, &items::Model)],
) -> Result<Piece, OutfitError> {
    let item = item
        .filter(|item| item.kind == Kind::Armor.as_str())
        .ok_or(OutfitError::ArmorNotInCatalog)?;
    if item.class.as_deref() != Some(class.as_str()) || item.slot.as_deref() != Some(slot.as_str())
    {
        return Err(OutfitError::ArmorMisfit {
            name: item.name.clone(),
            class,
        });
    }
    // An ornament, or another legendary piece's look (transmog).
    let ornament = plugs
        .iter()
        .find(|(_, plug)| plug.ornament_misfit(item).is_none())
        .map(|(hash, _)| *hash);
    Ok(Piece {
        item: hash_of(item)?,
        ornament,
        shader: shader(plugs),
    })
}

fn weapon_piece(
    item: Option<&items::Model>,
    plugs: &[(u32, &items::Model)],
) -> Result<WeaponPiece, OutfitError> {
    let item = item
        .filter(|item| item.kind == Kind::Weapon.as_str())
        .ok_or(OutfitError::WeaponNotInCatalog)?;
    Ok(WeaponPiece {
        item: hash_of(item)?,
        shader: shader(plugs),
    })
}

/// Catalog hashes are stored signed; ours all fit a `u32`.
fn hash_of(item: &items::Model) -> Result<u32, OutfitError> {
    u32::try_from(item.hash).map_err(|source| OutfitError::UnusableHash {
        name: item.name.clone(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const HELMET_BUCKET: u32 = 3_448_274_439;
    const ARMS_BUCKET: u32 = 3_551_918_588;
    const CHEST_BUCKET: u32 = 14_239_492;
    const LEGS_BUCKET: u32 = 20_886_954;

    fn entry(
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
        }
    }

    fn catalog() -> HashMap<u32, items::Model> {
        let titan = Some(Class::Titan);
        let hunter = Some(Class::Hunter);
        let helmet = Some(Slot::Helmet);
        [
            entry(1001, Kind::Armor, titan, helmet, true),
            entry(1002, Kind::Armor, titan, helmet, false),
            entry(1003, Kind::Armor, hunter, helmet, false),
            entry(1004, Kind::Armor, titan, Some(Slot::Arms), false),
            entry(1005, Kind::Armor, titan, Some(Slot::Arms), false),
            entry(1006, Kind::Armor, titan, Some(Slot::Arms), true),
            entry(2001, Kind::Ornament, titan, helmet, true),
            entry(2002, Kind::Ornament, None, helmet, false),
            entry(2003, Kind::Ornament, titan, Some(Slot::Arms), false),
            entry(3001, Kind::Shader, None, None, false),
            entry(4001, Kind::Weapon, None, None, true),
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
