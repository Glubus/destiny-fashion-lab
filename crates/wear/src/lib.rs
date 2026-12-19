//! Wearing an outfit in game: the ornaments and shaders of an outfit put on
//! the gear a Bungie character has equipped.
//!
//! Bungie's `InsertSocketPlugFree` changes one socket of one item instance
//! at a time, and only with free, reversible plugs the player unlocked
//! (shaders, ornaments). So for each slot of the outfit this finds the item
//! the character wears there (component 205), its ornament socket and its
//! shader socket, and inserts what the outfit holds, or the default plug
//! when it holds none (the base look). The armor itself is never changed.
//!
//! A socket is found by the item's definition, not by what it holds now: a
//! socket's initial plug is the default shader (`4248210736`) for the
//! shader socket and one of the "Default Ornament" plugs for the ornament
//! socket, which holds true for every armor piece and weapon that has
//! those sockets, whatever they hold at the moment.
//!
//! A Destiny 1 piece of an outfit is left out: Bungie's Destiny 2 API has
//! nothing to put on, and its slot keeps what the character wears (the
//! editor says so before the run).

mod config;
mod error;
mod outcome;
mod plan;
mod runner;
#[cfg(test)]
mod test_support;

pub use config::WearPacing;
pub use error::Error;
pub use outcome::{Outcome, Part, Status, Target};
pub use plan::preview::{PartPreview, TargetPreview};
pub use plan::sockets::{CosmeticSockets, DEFAULT_ORNAMENTS, OrnamentSocket, ShaderSocket};

use catalog::items::ModelExt as _;
use catalog::items::{self, Slot};
use dfl_types::game::Game;
use loco_rs::prelude::*;
use wardrobe::outfits::Payload;

use plan::wearer::Wearer;
use plan::{Plan, Planned, PlannedPart};
use runner::{Abort, Runner};

/// Wearing an outfit, planned: what each slot gets, decided from the gear
/// the character wears without changing anything. [`Self::preview`] tells
/// it, [`Self::carry_out`] makes the changes.
#[derive(Debug)]
pub struct Wear {
    targets: Vec<Planned>,
}

impl Wear {
    /// Plans putting the ornaments and shaders of `payload` on the gear
    /// `character_id` wears now; its Destiny 1 pieces are left out.
    ///
    /// # Errors
    /// [`Error::NoCharacter`] for a character that is not on the
    /// account, [`Error::WrongClass`] for an outfit of another class,
    /// and Bungie failures while reading the gear and database errors.
    pub async fn plan(
        db: &DatabaseConnection,
        client: &bungie::Client,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        payload: &Payload,
    ) -> Result<Self, Error> {
        let profile = client
            .profile(access_token, membership, "200,205,305")
            .await?;
        let character = profile.character(character_id).ok_or(Error::NoCharacter)?;
        if character.class() != Some(payload.class) {
            return Err(Error::WrongClass {
                outfit: payload.class,
                character: character.class(),
            });
        }
        let payload = &payload.destiny2_only();
        let hashes: Vec<u32> = payload
            .slots
            .values()
            .flat_map(|piece| [Some(piece.item), piece.ornament, piece.shader])
            .chain(payload.weapon.iter().map(|weapon| weapon.shader))
            .flatten()
            // The equipped pieces too: an ornament is judged against its piece.
            .chain(
                profile
                    .equipment(character_id)
                    .iter()
                    .filter(|item| {
                        Slot::from_bucket(item.bucket_hash)
                            .is_some_and(|slot| payload.slots.contains_key(&slot))
                    })
                    .map(|item| item.item_hash),
            )
            .collect();
        let catalog = items::Model::find_by_hashes(db, Game::Destiny2, &hashes).await?;
        let wearer = Wearer {
            profile: &profile,
            character,
            catalog: &catalog,
        };
        Ok(Self {
            targets: wearer.plan_payload(client, payload).await,
        })
    }

    /// Makes the changes the preview left waiting, one call to Bungie after
    /// the other in the preview's order, and hands each outcome to `done`
    /// as it comes. Bungie refusing wholesale stops the calls: what is left
    /// is skipped, and the status says why.
    pub async fn carry_out(
        self,
        client: &bungie::Client,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        pacing: WearPacing,
        mut done: impl FnMut(Target, Part, Outcome),
    ) -> Status {
        let mut runner = Runner {
            client,
            access_token,
            membership,
            character_id,
            pacing,
            calls: 0,
            abort: None,
        };
        for planned in self.targets {
            let parts = planned
                .ornament
                .map(|ornament| (Part::Ornament, ornament))
                .into_iter()
                .chain([(Part::Shader, planned.shader)]);
            for (part, PlannedPart { plan, .. }) in parts {
                if let Plan::Insert(insert) = plan {
                    done(planned.target, part, runner.carry_out(insert).await);
                }
            }
        }
        match runner.abort {
            None => Status::Done,
            Some(Abort::MissingScope) => Status::MissingScope,
            Some(Abort::CharacterBusy) => Status::CharacterBusy,
        }
    }
}
