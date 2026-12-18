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

mod definitions;
mod map;

pub use definitions::Definitions;
pub use map::map;

use bungie::{Character, Profile, Withheld};
use dfl_types::guardian::Class;
use loco_rs::prelude::*;

use super::character_outfit::CharacterOutfit;
use crate::Error;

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
