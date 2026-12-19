//! What an outfit looks like: the piece shown in each slot.

use std::collections::{BTreeSet, HashMap};

use dfl_types::game::{Game, ItemId};
use dfl_types::guardian::Class;
use serde::{Deserialize, Serialize};

use crate::outfits::Payload;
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
    /// The game of the piece and its shader: `destiny2` (left out) or
    /// `destiny1`, which no account owns on Bungie's side.
    #[serde(default, skip_serializing_if = "Game::is_destiny2")]
    pub game: Game,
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

/// What each armor slot shows, `(slot, game, item, ornament, shader)`: the
/// piece saved, or the class's default armor (Destiny 2's) for an empty
/// slot.
fn armor_shown(
    payload: &Payload,
) -> impl Iterator<Item = (Slot, Game, u32, Option<u32>, Option<u32>)> + '_ {
    Slot::ALL
        .into_iter()
        .map(|slot| match payload.slots.get(&slot) {
            Some(piece) => (slot, piece.game, piece.item, piece.ornament, piece.shader),
            None => (
                slot,
                Game::Destiny2,
                default_armor(payload.class, slot),
                None,
                None,
            ),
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

/// Every catalog item a look of `payload` shows, defaults for empty slots
/// included.
pub fn hashes_of(payload: &Payload, weapon: Weapon) -> Vec<ItemId> {
    let held = (weapon == Weapon::Shown).then(|| weapon_shown(payload));
    armor_shown(payload)
        .flat_map(|(_, game, item, ornament, shader)| {
            [Some(item), ornament, shader]
                .into_iter()
                .flatten()
                .map(move |hash| ItemId::new(game, hash))
        })
        .chain(held.into_iter().flat_map(|(item, shader)| {
            [Some(item), shader]
                .into_iter()
                .flatten()
                .map(ItemId::destiny2)
        }))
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
    catalog: &HashMap<ItemId, Summary>,
    weapon: Weapon,
    gone: &BTreeSet<Slot>,
) -> Vec<LookPiece> {
    let find = |game, hash| catalog.get(&ItemId::new(game, hash));
    let swatch = |game, shader: Option<u32>| {
        let shader = find(game, shader?)?;
        Some(Swatch {
            hash: u32::try_from(shader.hash).ok()?,
            name: shader.name.clone(),
            icon: shader.icon.clone(),
        })
    };
    let piece =
        |slot: LookSlot, game: Game, item: u32, ornament: Option<u32>, shader: Option<u32>| {
            // The ornament is what is seen, when the catalog has it.
            let shown = ornament
                .and_then(|hash| find(game, hash))
                .or_else(|| find(game, item))?;
            Some(LookPiece {
                slot,
                game,
                hash: Some(u32::try_from(shown.hash).ok()?),
                name: shown.name.clone(),
                icon: shown.icon.clone(),
                shader: swatch(game, shader),
                gone: false,
            })
        };
    let held = (weapon == Weapon::Shown).then(|| weapon_shown(payload));
    armor_shown(payload)
        .filter_map(|(slot, game, item, ornament, shader)| {
            if gone.contains(&slot) {
                return Some(LookPiece {
                    slot: slot.into(),
                    game,
                    hash: None,
                    name: format!("{}: missing piece", slot.label()),
                    icon: None,
                    shader: None,
                    gone: true,
                });
            }
            piece(slot.into(), game, item, ornament, shader)
        })
        .chain(
            held.and_then(|(item, shader)| {
                piece(LookSlot::Weapon, Game::Destiny2, item, None, shader)
            }),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn summary(hash: i64, name: &str, icon: Option<&str>) -> (ItemId, Summary) {
        (
            ItemId::destiny2(u32::try_from(hash).expect("small hash")),
            Summary {
                game: Game::Destiny2.as_str().to_owned(),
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

    fn catalog() -> HashMap<ItemId, Summary> {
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
                game: Game::Destiny2,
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
        let mut armor: Vec<ItemId> = [1, 2, 3]
            .into_iter()
            .chain(
                [Slot::Arms, Slot::Chest, Slot::Legs, Slot::ClassItem]
                    .map(|slot| default_armor(Class::Titan, slot)),
            )
            .map(ItemId::destiny2)
            .collect();
        armor.sort_unstable();
        let mut hashes = hashes_of(&outfit, Weapon::Left);
        hashes.sort_unstable();
        assert_eq!(hashes, armor);

        let mut with_weapon = armor;
        with_weapon.push(ItemId::destiny2(6));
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
        let catalog: HashMap<ItemId, Summary> = defaults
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
