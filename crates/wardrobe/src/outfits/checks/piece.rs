//! The rules of the pieces: the armor of a slot, the weapon, and their
//! plugs.

use std::collections::HashMap;

use dfl_types::game::Game;

use crate::outfits::{Payload, Piece, WeaponPiece};
use crate::{Field, OutfitError};
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};

impl Payload {
    /// `catalog` holds the items of the piece's game.
    pub(super) fn check_piece(
        &self,
        slot: Slot,
        piece: &Piece,
        catalog: &HashMap<u32, items::Model>,
    ) -> std::result::Result<(), OutfitError> {
        let field = Field::Slot(slot);
        let find = |hash: u32, kind: Kind| find_kind(catalog, field, hash, kind);

        let item = find(piece.item, Kind::Armor)?;
        if item.class.as_deref() != Some(self.class.as_str())
            || item.slot.as_deref() != Some(slot.as_str())
        {
            return Err(OutfitError::ItemMisfit {
                slot,
                item: piece.item,
                class: self.class,
            });
        }
        if let Some(hash) = piece.ornament {
            if piece.game == Game::Destiny1 {
                return Err(OutfitError::OrnamentMisfit {
                    slot,
                    hash,
                    misfit: "is on Destiny 1 armor, which takes no ornament".to_owned(),
                });
            }
            let ornament = catalog
                .get(&hash)
                .ok_or(OutfitError::UnknownItem { field, hash })?;
            if let Some(misfit) = ornament.ornament_misfit(item) {
                return Err(OutfitError::OrnamentMisfit { slot, hash, misfit });
            }
        }
        if let Some(hash) = piece.shader {
            find(hash, Kind::Shader)?;
        }
        Ok(())
    }
}

fn find_kind(
    catalog: &HashMap<u32, items::Model>,
    field: Field,
    hash: u32,
    kind: Kind,
) -> std::result::Result<&items::Model, OutfitError> {
    match catalog.get(&hash) {
        Some(item) if item.kind == kind.as_str() => Ok(item),
        Some(_) => Err(OutfitError::WrongKind {
            field,
            hash,
            expected: kind.as_str(),
        }),
        None => Err(OutfitError::UnknownItem { field, hash }),
    }
}

pub(super) fn check_weapon(
    weapon: &WeaponPiece,
    catalog: &HashMap<u32, items::Model>,
) -> std::result::Result<(), OutfitError> {
    find_kind(catalog, Field::Weapon, weapon.item, Kind::Weapon)?;
    if let Some(shader) = weapon.shader {
        find_kind(catalog, Field::Weapon, shader, Kind::Shader)?;
    }
    Ok(())
}
