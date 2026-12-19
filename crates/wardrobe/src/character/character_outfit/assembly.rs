//! Putting the pieces of an outfit together, one by one.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use dfl_types::game::Game;
use dfl_types::guardian::{Body, Class};

use super::{CharacterOutfit, DEFAULT_SHADER};
use crate::OutfitError;
use crate::outfits::{Payload, Piece, V1, WeaponPiece};
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};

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
        game: Game::Destiny2,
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
