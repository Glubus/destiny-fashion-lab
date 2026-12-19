//! Every character of an account at once: what each wears now and its saved
//! in-game loadouts, each with a `look` for a preview without opening the
//! editor.

mod looks;

pub use looks::{LookPiece, LookSlot, Swatch, Weapon, hashes_of, look};

use bungie::{Character, Profile, Withheld};
use loco_rs::prelude::*;

use super::{
    character_loadouts::{CharacterLoadouts, Loadout},
    character_outfit::CharacterOutfit,
};
use crate::Error;
use catalog::items::ModelExt as _;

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

        let hashes: Vec<dfl_types::game::ItemId> = gathered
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
