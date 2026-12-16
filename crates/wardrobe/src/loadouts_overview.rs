//! Every character of an account at once: what each wears now and its saved
//! in-game loadouts, each with a `look` for a preview without opening the
//! editor.

use std::collections::{BTreeSet, HashMap};

use bungie::{Character, Profile, Withheld};
use dfl_types::guardian::Class;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    character_loadouts::{CharacterLoadouts, Loadout},
    character_outfit::CharacterOutfit,
    outfits::Payload,
};
use crate::Error;
use catalog::items::ModelExt as _;
use catalog::items::{Slot, Summary};

/// The place of a visible piece: an armor slot, or the weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LookSlot {
    Helmet,
    Arms,
    Chest,
    Legs,
    ClassItem,
    Weapon,
}

impl From<Slot> for LookSlot {
    fn from(slot: Slot) -> Self {
        match slot {
            Slot::Helmet => Self::Helmet,
            Slot::Arms => Self::Arms,
            Slot::Chest => Self::Chest,
            Slot::Legs => Self::Legs,
            Slot::ClassItem => Self::ClassItem,
        }
    }
}

/// What one piece of an outfit looks like: the ornament when one is
/// applied, else the piece itself, and its shader.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LookPiece {
    pub slot: LookSlot,
    /// Catalog hash of what is shown: the ornament when one is applied;
    /// `null` for a piece gone.
    pub hash: Option<u32>,
    pub name: String,
    /// Path of the icon on the Bungie CDN.
    pub icon: Option<String>,
    pub shader: Option<Swatch>,
    /// The piece of a loadout is no longer in the inventory or the vault
    /// (dismantled): nothing is shown for it. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// A shader, by its name and icon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Swatch {
    /// Catalog hash of the shader.
    pub hash: u32,
    pub name: String,
    pub icon: Option<String>,
}

/// A character's outfit with its look.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown<T> {
    pub item: T,
    pub look: Vec<LookPiece>,
}

/// One character: what it wears now and its saved loadouts, by slot.
#[derive(Debug, Clone)]
pub struct Entry {
    pub character: Character,
    pub equipped: Shown<CharacterOutfit>,
    pub loadouts: Vec<Shown<Loadout>>,
}

/// The characters of an account, most recently played first.
#[derive(Debug, Clone)]
pub struct Overview {
    /// Why the loadouts could not be read, when Bungie withholds them.
    pub withheld: Option<Withheld>,
    pub characters: Vec<Entry>,
}

impl Overview {
    /// `worn` holds components 200, 205 and 305; `stored` 102, 200, 201,
    /// 205 and 206. They are separate profiles because 305 next to the
    /// vault and the inventories is a huge answer.
    ///
    /// # Errors
    /// Database errors.
    pub async fn build(
        db: &DatabaseConnection,
        worn: &Profile,
        stored: &Profile,
    ) -> Result<Self, Error> {
        let mut withheld = None;
        let mut gathered = Vec::new();
        for character in worn.characters() {
            let Some(class) = character.class() else {
                continue;
            };
            let equipped = CharacterOutfit::build(db, worn, character, class).await?;
            let loadouts = match CharacterLoadouts::build(db, stored, character, class).await? {
                CharacterLoadouts::Ready(list) => list,
                CharacterLoadouts::Withheld(why) => {
                    withheld = Some(why);
                    Vec::new()
                }
            };
            gathered.push((character.clone(), equipped, loadouts));
        }

        let hashes: Vec<u32> = gathered
            .iter()
            .flat_map(|(_, equipped, loadouts)| {
                std::iter::once(&equipped.payload).chain(loadouts.iter().map(|l| &l.outfit.payload))
            })
            .flat_map(|payload| hashes_of(payload, Weapon::Shown))
            .collect();
        let catalog = catalog::items::Model::find_summaries(db, &hashes).await?;

        let characters = gathered
            .into_iter()
            .map(|(character, equipped, loadouts)| Entry {
                character,
                equipped: Shown {
                    look: look(&equipped.payload, &catalog, Weapon::Shown, &equipped.gone),
                    item: equipped,
                },
                loadouts: loadouts
                    .into_iter()
                    .map(|loadout| Shown {
                        look: look(
                            &loadout.outfit.payload,
                            &catalog,
                            Weapon::Shown,
                            &loadout.outfit.gone,
                        ),
                        item: loadout,
                    })
                    .collect(),
            })
            .collect();
        Ok(Self {
            withheld,
            characters,
        })
    }
}

/// The armor the editor shows in an empty slot of `class` (never saved):
/// the editor's own table, so both always agree.
fn default_armor(class: Class, slot: Slot) -> u32 {
    use dfl_types::outfit::{Class as Shown, Slot as Place};
    let class = match class {
        Class::Titan => Shown::Titan,
        Class::Hunter => Shown::Hunter,
        Class::Warlock => Shown::Warlock,
    };
    let slot = match slot {
        Slot::Helmet => Place::Helmet,
        Slot::Arms => Place::Arms,
        Slot::Chest => Place::Chest,
        Slot::Legs => Place::Legs,
        Slot::ClassItem => Place::ClassItem,
    };
    class.default_armor(slot)
}

/// What each armor slot shows, `(slot, item, ornament, shader)`: the piece
/// saved, or the class's default armor for an empty slot.
fn armor_shown(
    payload: &Payload,
) -> impl Iterator<Item = (Slot, u32, Option<u32>, Option<u32>)> + '_ {
    Slot::ALL
        .into_iter()
        .map(|slot| match payload.slots.get(&slot) {
            Some(piece) => (slot, piece.item, piece.ornament, piece.shader),
            None => (slot, default_armor(payload.class, slot), None, None),
        })
}

/// What the weapon shows, `(item, shader)`: the one saved, or the editor's
/// default weapon.
fn weapon_shown(payload: &Payload) -> (u32, Option<u32>) {
    payload
        .weapon
        .as_ref()
        .map_or((dfl_types::outfit::DEFAULT_WEAPON, None), |weapon| {
            (weapon.item, weapon.shader)
        })
}

/// Whether a look ends with the weapon: a character's loadout shows what is
/// in hand; a shared outfit's card is about its fashion, armor only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weapon {
    Shown,
    Left,
}

/// Every catalog hash a look of `payload` shows, defaults for empty slots
/// included.
pub fn hashes_of(payload: &Payload, weapon: Weapon) -> Vec<u32> {
    let held = (weapon == Weapon::Shown).then(|| weapon_shown(payload));
    armor_shown(payload)
        .flat_map(|(_, item, ornament, shader)| [Some(item), ornament, shader])
        .chain(
            held.into_iter()
                .flat_map(|(item, shader)| [Some(item), shader]),
        )
        .flatten()
        .collect()
}

/// What `payload` shows, as the editor does: one entry per armor slot in
/// slot order (helmet, gauntlets, chest, legs, class item; the class's
/// default armor when the slot is empty), then with [`Weapon::Shown`] the
/// weapon (the default one when none is saved). A piece the catalog does
/// not know is left out; a slot in `gone` shows the piece missing.
#[must_use]
pub fn look(
    payload: &Payload,
    catalog: &HashMap<u32, Summary>,
    weapon: Weapon,
    gone: &BTreeSet<Slot>,
) -> Vec<LookPiece> {
    let swatch = |shader: Option<u32>| {
        let shader = catalog.get(&shader?)?;
        Some(Swatch {
            hash: u32::try_from(shader.hash).ok()?,
            name: shader.name.clone(),
            icon: shader.icon.clone(),
        })
    };
    let piece = |slot: LookSlot, item: u32, ornament: Option<u32>, shader: Option<u32>| {
        // The ornament is what is seen, when the catalog has it.
        let shown = ornament
            .and_then(|hash| catalog.get(&hash))
            .or_else(|| catalog.get(&item))?;
        Some(LookPiece {
            slot,
            hash: Some(u32::try_from(shown.hash).ok()?),
            name: shown.name.clone(),
            icon: shown.icon.clone(),
            shader: swatch(shader),
            gone: false,
        })
    };
    let held = (weapon == Weapon::Shown).then(|| weapon_shown(payload));
    armor_shown(payload)
        .filter_map(|(slot, item, ornament, shader)| {
            if gone.contains(&slot) {
                return Some(LookPiece {
                    slot: slot.into(),
                    hash: None,
                    name: format!("{}: missing piece", slot.label()),
                    icon: None,
                    shader: None,
                    gone: true,
                });
            }
            piece(slot.into(), item, ornament, shader)
        })
        .chain(held.and_then(|(item, shader)| piece(LookSlot::Weapon, item, None, shader)))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn summary(hash: i64, name: &str, icon: Option<&str>) -> (u32, Summary) {
        (
            u32::try_from(hash).expect("small hash"),
            Summary {
                hash,
                name: name.to_owned(),
                icon: icon.map(str::to_owned),
                kind: "armor".to_owned(),
                class: None,
                slot: None,
                exotic: false,
                source: None,
                dye_slots: serde_json::json!({}),
                palette: None,
                colors: None,
            },
        )
    }

    fn catalog() -> HashMap<u32, Summary> {
        [
            summary(1, "Helm", Some("/h.jpg")),
            summary(2, "Fancy Helm", Some("/fh.jpg")),
            summary(3, "Shader", Some("/s.jpg")),
            summary(4, "Gauntlets", None),
            summary(5, "Legs", Some("/l.jpg")),
            summary(6, "Gun", Some("/g.jpg")),
        ]
        .into()
    }

    fn payload(value: serde_json::Value) -> Payload {
        serde_json::from_value(value).expect("valid payload")
    }

    #[test]
    fn shows_ornaments_and_shaders_in_slot_order_with_the_weapon_last() {
        let found = look(
            &payload(json!({
                "v": 1, "class": "titan", "body": "male",
                "slots": {
                    "legs": { "item": 5 },
                    "helmet": { "item": 1, "ornament": 2, "shader": 3 },
                    "arms": { "item": 4, "shader": 3 },
                },
                "weapon": { "item": 6, "shader": 3 },
            })),
            &catalog(),
            Weapon::Shown,
            &BTreeSet::new(),
        );
        let swatch = Some(Swatch {
            hash: 3,
            name: "Shader".to_owned(),
            icon: Some("/s.jpg".to_owned()),
        });
        let piece =
            |slot, hash, name: &str, icon: Option<&str>, shader: &Option<Swatch>| LookPiece {
                slot,
                hash: Some(hash),
                name: name.to_owned(),
                icon: icon.map(str::to_owned),
                shader: shader.clone(),
                gone: false,
            };
        assert_eq!(
            found,
            [
                piece(LookSlot::Helmet, 2, "Fancy Helm", Some("/fh.jpg"), &swatch),
                piece(LookSlot::Arms, 4, "Gauntlets", None, &swatch),
                piece(LookSlot::Legs, 5, "Legs", Some("/l.jpg"), &None),
                piece(LookSlot::Weapon, 6, "Gun", Some("/g.jpg"), &swatch),
            ]
        );
    }

    #[test]
    fn leaves_out_what_the_catalog_lacks_and_falls_back_to_the_piece() {
        let found = look(
            &payload(json!({
                "v": 1, "class": "titan", "body": "male",
                "slots": {
                    "helmet": { "item": 1, "ornament": 99, "shader": 98 },
                    "chest": { "item": 97 },
                },
            })),
            &catalog(),
            Weapon::Shown,
            &BTreeSet::new(),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Helm");
        assert_eq!(found[0].shader, None);
    }

    #[test]
    fn a_piece_gone_shows_missing_in_its_slot() {
        let found = look(
            &payload(json!({
                "v": 1, "class": "titan", "body": "male",
                "slots": { "arms": { "item": 4 } },
                "weapon": { "item": 6 },
            })),
            &catalog(),
            Weapon::Shown,
            &BTreeSet::from([Slot::Helmet]),
        );
        let shown: Vec<(LookSlot, Option<u32>, &str, bool)> = found
            .iter()
            .map(|piece| (piece.slot, piece.hash, piece.name.as_str(), piece.gone))
            .collect();
        // In the helmet's place, not the class's default helmet; the other
        // empty slots keep their defaults, absent from this catalog.
        assert_eq!(
            shown,
            [
                (LookSlot::Helmet, None, "Helmet: missing piece", true),
                (LookSlot::Arms, Some(4), "Gauntlets", false),
                (LookSlot::Weapon, Some(6), "Gun", false),
            ]
        );
        let gone = serde_json::to_value(&found[0]).expect("json");
        assert_eq!(gone["gone"], true);
        let kept = serde_json::to_value(&found[1]).expect("json");
        assert!(kept.get("gone").is_none(), "{kept}");
    }

    #[test]
    fn lists_every_hash_a_payload_shows() {
        let outfit = payload(json!({
            "v": 1, "class": "titan", "body": "male",
            "slots": { "helmet": { "item": 1, "ornament": 2, "shader": 3 } },
            "weapon": { "item": 6 },
        }));
        // The empty slots show the class's default armor.
        let mut armor = vec![1, 2, 3];
        armor.extend(
            [Slot::Arms, Slot::Chest, Slot::Legs, Slot::ClassItem]
                .map(|slot| default_armor(Class::Titan, slot)),
        );
        armor.sort_unstable();
        let mut hashes = hashes_of(&outfit, Weapon::Left);
        hashes.sort_unstable();
        assert_eq!(hashes, armor);

        let mut with_weapon = armor;
        with_weapon.push(6);
        with_weapon.sort_unstable();
        let mut hashes = hashes_of(&outfit, Weapon::Shown);
        hashes.sort_unstable();
        assert_eq!(hashes, with_weapon);
    }

    #[test]
    fn an_empty_outfit_shows_the_editors_defaults() {
        let defaults: Vec<Option<u32>> = Slot::ALL
            .into_iter()
            .map(|slot| Some(default_armor(Class::Warlock, slot)))
            .collect();
        let catalog: HashMap<u32, Summary> = defaults
            .iter()
            .flatten()
            .chain([&dfl_types::outfit::DEFAULT_WEAPON])
            .map(|&hash| summary(i64::from(hash), "Default", None))
            .collect();
        let empty = payload(json!({ "v": 1, "class": "warlock", "body": "female" }));
        let hashes = |weapon| -> Vec<Option<u32>> {
            look(&empty, &catalog, weapon, &BTreeSet::new())
                .iter()
                .map(|piece| piece.hash)
                .collect()
        };
        // A card leaves the weapon out; a loadout ends with the default one.
        assert_eq!(hashes(Weapon::Left), defaults);
        let mut held = defaults.clone();
        held.push(Some(dfl_types::outfit::DEFAULT_WEAPON));
        assert_eq!(hashes(Weapon::Shown), held);
    }
}
