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

mod config;

pub use config::WearPacing;

use std::{collections::HashMap, time::Duration};

use bungie::{self, Character, Item, ItemDefinition, Profile, Socket, SocketEntry};
use dfl_types::guardian::Class;
use loco_rs::prelude::*;

use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
use wardrobe::{
    character_outfit::{DEFAULT_SHADER, KINETIC_BUCKET},
    outfits::Payload,
};

/// The "Default Ornament" plugs of armor and weapons: what an ornament
/// socket holds when no ornament is applied.
pub const DEFAULT_ORNAMENTS: [u32; 4] = [2_931_483_505, 1_959_648_454, 702_981_643, 3_854_296_178];

/// Why a wear could not be planned.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The character is not on the account.
    #[error("no such character on the account")]
    NoCharacter,
    /// The outfit is for another class than the character's.
    #[error("this outfit is for {}, not for this character", .outfit.as_str())]
    WrongClass {
        outfit: Class,
        /// The class of the character, when Bungie reports one.
        character: Option<Class>,
    },
    #[error(transparent)]
    Bungie(#[from] bungie::Error),
    #[error("the catalog failed")]
    Catalog(#[from] catalog::Error),
}

/// Where a plug goes: an armor slot, or the kinetic weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Armor(Slot),
    Weapon,
}

impl Target {
    /// Readable name, for messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Armor(slot) => slot.label(),
            Self::Weapon => "Kinetic weapon",
        }
    }

    /// The slot's name, or `weapon`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Armor(slot) => slot.as_str(),
            Self::Weapon => "weapon",
        }
    }
}

/// What happened to one plug of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Bungie put it in.
    Applied,
    /// The socket held it already; nothing was sent.
    AlreadyInPlace,
    /// Left alone, and why, readable.
    Skipped(String),
}

/// Which plug of a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Ornament,
    Shader,
}

/// One ornament or shader of a slot before the run: the name of what goes
/// in, and its outcome when it was decided without Bungie (`None`: it
/// waits for its call).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartPreview {
    pub name: String,
    pub outcome: Option<Outcome>,
}

/// One slot before the run; `ornament` is absent for the weapon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPreview {
    pub target: Target,
    pub ornament: Option<PartPreview>,
    pub shader: PartPreview,
}

/// How the whole run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Every slot was dealt with; see each slot's outcome.
    Done,
    /// Bungie refuses: the site's application lacks the scope "Move or
    /// equip Destiny items" (or the session predates it). Nothing was
    /// changed.
    MissingScope,
    /// The character is in an activity; Bungie only lets the gear change
    /// in orbit, in a social space or offline. The run stopped there.
    CharacterBusy,
}

/// Wearing an outfit, planned: what each slot gets, decided from the gear
/// the character wears without changing anything. [`Self::preview`] tells
/// it, [`Self::carry_out`] makes the changes.
#[derive(Debug)]
pub struct Wear {
    targets: Vec<Planned>,
}

impl Wear {
    /// Plans putting the ornaments and shaders of `payload` on the gear
    /// `character_id` wears now.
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
        let catalog = items::Model::find_by_hashes(db, &hashes).await?;
        let wearer = Wearer {
            profile: &profile,
            character,
            catalog: &catalog,
        };

        let mut planned = Vec::new();
        for (&slot, piece) in &payload.slots {
            planned.push(
                wearer
                    .plan(
                        client,
                        Target::Armor(slot),
                        Some(piece.item),
                        piece.ornament,
                        piece.shader,
                    )
                    .await,
            );
        }
        if let Some(weapon) = &payload.weapon {
            planned.push(
                wearer
                    .plan(client, Target::Weapon, None, None, weapon.shader)
                    .await,
            );
        }
        Ok(Self { targets: planned })
    }

    /// Each slot in the order of the run: what goes in, and the outcomes
    /// already decided.
    #[must_use]
    pub fn preview(&self) -> Vec<TargetPreview> {
        let part = |planned: &PlannedPart| PartPreview {
            name: planned.name.clone(),
            outcome: match &planned.plan {
                Plan::Settled(outcome) => Some(outcome.clone()),
                Plan::Insert(_) => None,
            },
        };
        self.targets
            .iter()
            .map(|planned| TargetPreview {
                target: planned.target,
                ornament: planned.ornament.as_ref().map(part),
                shader: part(&planned.shader),
            })
            .collect()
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

/// The sockets of a piece of gear that hold its ornament and its shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosmeticSockets {
    pub ornament: Option<OrnamentSocket>,
    pub shader: Option<ShaderSocket>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrnamentSocket {
    pub index: usize,
    /// The plug that restores the base look.
    pub default_plug: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderSocket {
    pub index: usize,
    /// The plug set listing the shaders the player can put in.
    pub plug_set: Option<u32>,
}

impl CosmeticSockets {
    /// Finds them among the socket entries of an item's definition: the
    /// ornament socket starts with a default ornament, the shader socket
    /// with the default shader.
    #[must_use]
    pub fn find(entries: &[SocketEntry]) -> Self {
        let ornament = entries.iter().enumerate().find_map(|(index, entry)| {
            DEFAULT_ORNAMENTS
                .contains(&entry.single_initial_item_hash)
                .then_some(OrnamentSocket {
                    index,
                    default_plug: entry.single_initial_item_hash,
                })
        });
        let shader = entries.iter().enumerate().find_map(|(index, entry)| {
            (entry.single_initial_item_hash == DEFAULT_SHADER).then_some(ShaderSocket {
                index,
                plug_set: entry.reusable_plug_set_hash,
            })
        });
        Self { ornament, shader }
    }
}

/// An equipped item and what Bungie says of it.
struct Equipped<'a> {
    item_hash: u32,
    instance: &'a str,
    definition: &'a ItemDefinition,
    sockets: &'a [Socket],
}

impl Equipped<'_> {
    fn plug_in(&self, socket: usize) -> Option<u32> {
        self.sockets.get(socket)?.plug_hash
    }

    fn insert(&self, socket: usize, plug: u32) -> Plan {
        Plan::Insert(Insert {
            instance: self.instance.to_owned(),
            socket,
            plug,
        })
    }
}

/// A call to make.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Insert {
    instance: String,
    socket: usize,
    plug: u32,
}

/// What to do with one plug of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Plan {
    /// Decided without Bungie.
    Settled(Outcome),
    Insert(Insert),
}

impl Plan {
    fn skip(why: impl Into<String>) -> Self {
        Self::Settled(Outcome::Skipped(why.into()))
    }
}

/// A slot's plans.
#[derive(Debug)]
struct Planned {
    target: Target,
    ornament: Option<PlannedPart>,
    shader: PlannedPart,
}

/// What goes in one socket, named, and what to do about it.
#[derive(Debug)]
struct PlannedPart {
    name: String,
    plan: Plan,
}

/// What a character wears, and the catalog to judge the outfit's plugs by.
struct Wearer<'a> {
    profile: &'a Profile,
    character: &'a Character,
    catalog: &'a HashMap<u32, items::Model>,
}

impl Wearer<'_> {
    fn equipped(&self, target: Target) -> Option<&Item> {
        self.profile
            .equipment(&self.character.character_id)
            .iter()
            .find(|item| match target {
                Target::Armor(slot) => Slot::from_bucket(item.bucket_hash) == Some(slot),
                Target::Weapon => item.bucket_hash == KINETIC_BUCKET,
            })
    }

    /// Decides what to do for `target`: asks Bungie for the definition of
    /// the equipped item (its sockets). `piece`, `ornament` and `shader` are
    /// what the outfit holds there (see [`Self::plan_ornament`]); no shader
    /// restores the default one.
    async fn plan(
        &self,
        client: &bungie::Client,
        target: Target,
        piece: Option<u32>,
        ornament: Option<u32>,
        shader: Option<u32>,
    ) -> Planned {
        let worn = self.equipped(target);
        let ornament_name = matches!(target, Target::Armor(_)).then(|| {
            self.name_of(
                self.wanted_ornament(piece, ornament, worn.map(|item| item.item_hash)),
                DEFAULT_ORNAMENT_NAME,
            )
        });
        let shader_name = self.name_of(shader, "Default shader");
        let named = |ornament: Option<Plan>, shader: Plan| Planned {
            target,
            ornament: ornament_name
                .clone()
                .zip(ornament)
                .map(|(name, plan)| PlannedPart { name, plan }),
            shader: PlannedPart {
                name: shader_name.clone(),
                plan: shader,
            },
        };
        let all_skipped = |why: &str| named(Some(Plan::skip(why)), Plan::skip(why));
        let Some(item) = worn else {
            return all_skipped("nothing is equipped in this slot");
        };
        let Some(instance) = item.item_instance_id.as_deref() else {
            return all_skipped("the equipped item cannot be changed");
        };
        let definition = match client.item_definition(item.item_hash).await {
            Ok(definition) => definition,
            Err(err) => {
                tracing::warn!(%err, item = item.item_hash, "reading an equipped item's definition");
                return all_skipped("Bungie did not describe the equipped item, try again");
            }
        };
        let equipped = Equipped {
            item_hash: item.item_hash,
            instance,
            definition: &definition,
            sockets: self.profile.sockets(instance),
        };
        let found = CosmeticSockets::find(&definition.sockets.socket_entries);
        named(
            match target {
                Target::Armor(slot) => {
                    Some(self.plan_ornament(slot, piece, ornament, &equipped, &found))
                }
                Target::Weapon => None,
            },
            self.plan_shader(shader, &equipped, &found),
        )
    }

    /// The ornament the outfit asks for on a piece worn as `worn`: its
    /// ornament, else its own piece when that is another look (the game's
    /// transmog). `None`: the base look.
    fn wanted_ornament(
        &self,
        piece: Option<u32>,
        ornament: Option<u32>,
        worn: Option<u32>,
    ) -> Option<u32> {
        ornament
            .or_else(|| piece.filter(|piece| worn.is_none_or(|worn| !self.same_look(*piece, worn))))
    }

    /// The catalog name of `hash`, `default` for none (or a default plug).
    fn name_of(&self, hash: Option<u32>, default: &str) -> String {
        match hash {
            Some(hash) if !DEFAULT_ORNAMENTS.contains(&hash) && hash != DEFAULT_SHADER => self
                .catalog
                .get(&hash)
                .map_or_else(|| format!("Item {hash}"), |item| item.name.clone()),
            _ => default.to_owned(),
        }
    }

    /// The ornament socket of the equipped piece gets the outfit's
    /// ornament. Without one, the outfit's `piece` is the look: on another
    /// piece it goes in the socket as the game's transmog does, and only the
    /// same piece (or one of the same look) keeps its default ornament.
    fn plan_ornament(
        &self,
        slot: Slot,
        piece: Option<u32>,
        wish: Option<u32>,
        equipped: &Equipped,
        found: &CosmeticSockets,
    ) -> Plan {
        let Some(socket) = &found.ornament else {
            return Plan::skip("this piece has no ornament socket");
        };
        let from_piece = wish.is_none();
        let wish = self.wanted_ornament(piece, wish, Some(equipped.item_hash));
        let Some(hash) = wish else {
            // The base look: whatever default the socket holds is it.
            let current = equipped.plug_in(socket.index);
            return if current.is_some_and(|plug| DEFAULT_ORNAMENTS.contains(&plug)) {
                Plan::Settled(Outcome::AlreadyInPlace)
            } else {
                equipped.insert(socket.index, socket.default_plug)
            };
        };
        // An ornament, or an armor piece: the game's transmog puts the
        // armor itself in the ornament socket.
        let Some(ornament) = self.catalog.get(&hash).filter(|plug| {
            plug.kind == Kind::Ornament.as_str() || plug.kind == Kind::Armor.as_str()
        }) else {
            return Plan::skip("this ornament is not in the catalog");
        };
        let misfit = match self.catalog.get(&equipped.item_hash) {
            Some(piece) => ornament.ornament_misfit(piece),
            // The piece is not in the catalog: only what the definition
            // and the character tell, for a true ornament.
            None if ornament.kind == Kind::Ornament.as_str() => {
                let class = self.character.class().map(Class::as_str);
                if ornament.slot.as_deref() != Some(slot.as_str())
                    || ornament.class.as_deref().is_some_and(|c| Some(c) != class)
                {
                    Some("does not fit this piece".to_owned())
                } else if ornament.exotic && !equipped.definition.is_exotic() {
                    Some("is an exotic ornament: it only fits exotic armor".to_owned())
                } else {
                    None
                }
            }
            None => Some("cannot be checked: the equipped piece is not in the catalog".to_owned()),
        };
        if let Some(misfit) = misfit {
            // The outfit's piece itself: say what to wear for its look.
            let worn_exotic = self
                .catalog
                .get(&equipped.item_hash)
                .is_some_and(|worn| worn.exotic);
            return Plan::skip(match (from_piece, ornament.exotic, worn_exotic) {
                (true, true, _) => format!(
                    "{} is exotic: equip it in game, then try again",
                    ornament.name
                ),
                (true, false, true) => format!(
                    "an exotic is worn here: equip a legendary piece to show {}",
                    ornament.name
                ),
                _ => format!("{} {misfit}", ornament.name),
            });
        }
        if equipped.plug_in(socket.index) == Some(hash) {
            return Plan::Settled(Outcome::AlreadyInPlace);
        }
        equipped.insert(socket.index, hash)
    }

    /// Whether `a` and `b` are the same piece, or pieces of the same look.
    fn same_look(&self, a: u32, b: u32) -> bool {
        a == b
            || matches!(
                (self.catalog.get(&a), self.catalog.get(&b)),
                (Some(a), Some(b)) if !a.look_key.is_empty() && a.look_key == b.look_key
            )
    }

    fn plan_shader(&self, wish: Option<u32>, equipped: &Equipped, found: &CosmeticSockets) -> Plan {
        let Some(socket) = &found.shader else {
            return Plan::skip("this item has no shader socket");
        };
        let hash = match wish {
            None => DEFAULT_SHADER,
            Some(hash) => {
                let known = self
                    .catalog
                    .get(&hash)
                    .is_some_and(|plug| plug.kind == Kind::Shader.as_str());
                if !known {
                    return Plan::skip("this shader is not in the catalog");
                }
                hash
            }
        };
        let current = equipped.plug_in(socket.index);
        if current == Some(hash) {
            return Plan::Settled(Outcome::AlreadyInPlace);
        }
        // Bungie lets a shader be replaced whether or not the player has
        // it in their collection, and one that is not cannot be put back:
        // leave it be.
        if let (Some(current), Some(set)) = (current, socket.plug_set)
            && current != DEFAULT_SHADER
            && self
                .profile
                .plug_unlocked(&self.character.character_id, set, current)
                == Some(false)
        {
            return Plan::skip(
                "the shader worn now is not in your collection: replacing it would lose it for good",
            );
        }
        equipped.insert(socket.index, hash)
    }
}

/// Why the run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abort {
    MissingScope,
    CharacterBusy,
}

impl Abort {
    const fn reason(self) -> &'static str {
        match self {
            Self::MissingScope => "not tried: Bungie does not let this site change your gear",
            Self::CharacterBusy => {
                "not tried: your character is in an activity, go to orbit or a social space"
            }
        }
    }
}

/// What the base look is called in reports.
const DEFAULT_ORNAMENT_NAME: &str = "Default ornament";

/// Makes the calls: one at a time, spaced, retried when throttled.
struct Runner<'a> {
    client: &'a bungie::Client,
    access_token: &'a str,
    membership: (i32, &'a str),
    character_id: &'a str,
    pacing: WearPacing,
    calls: u32,
    abort: Option<Abort>,
}

impl Runner<'_> {
    async fn carry_out(&mut self, insert: Insert) -> Outcome {
        match self.abort {
            Some(abort) => Outcome::Skipped(abort.reason().to_owned()),
            None => self.insert(&insert).await,
        }
    }

    async fn insert(&mut self, insert: &Insert) -> Outcome {
        let pause = Duration::from_millis(self.pacing.pause_ms);
        let cap = Duration::from_millis(self.pacing.throttle_wait_cap_ms);
        if self.calls > 0 {
            tokio::time::sleep(pause).await;
        }
        self.calls += 1;
        let mut retries = 0;
        loop {
            let result = self
                .client
                .insert_socket_plug_free(
                    self.access_token,
                    self.membership,
                    self.character_id,
                    &insert.instance,
                    insert.socket,
                    insert.plug,
                )
                .await;
            let err = match result {
                Ok(()) => return Outcome::Applied,
                Err(err) => err,
            };
            if let Some(asked) = err.throttled() {
                if retries >= self.pacing.throttle_retries {
                    return Outcome::Skipped(
                        "Bungie is throttling changes, try again in a moment".to_owned(),
                    );
                }
                retries += 1;
                tokio::time::sleep(asked.max(pause).min(cap)).await;
                continue;
            }
            if err.is_missing_scope() {
                self.abort = Some(Abort::MissingScope);
                return Outcome::Skipped(Abort::MissingScope.reason().to_owned());
            }
            return self.refused(&err);
        }
    }

    /// Reads Bungie's refusal of one change.
    fn refused(&mut self, err: &bungie::Error) -> Outcome {
        tracing::warn!(%err, "Bungie refused a socket change");
        let why = match err {
            bungie::Error::Api { code, message, .. } => match code {
                // DestinySocketAlreadyHasPlug
                1679 => return Outcome::AlreadyInPlace,
                // DestinyPlugItemNotAvailable
                1680 => "not unlocked on your account, or not available for this piece".to_owned(),
                // DestinyFailedPlugInsertionRules
                1676 => "this piece's rules do not accept it".to_owned(),
                // DestinySocketNotFound, DestinySocketActionNotAllowed
                1677 | 1678 => "Bungie does not let this socket be changed".to_owned(),
                // DestinyItemActionForbidden
                1663 => "Bungie forbids changing this item".to_owned(),
                // DestinyItemNotFound
                1623 => "the item is no longer on this character".to_owned(),
                // DestinyCharacterNotInTower, DestinyCannotPerformActionAtThisLocation,
                // DestinyAccountMustBeOffline, DestinyCharacterLoggedInNotAllowed
                1634 | 1671 | 1654 | 1681 => {
                    self.abort = Some(Abort::CharacterBusy);
                    return Outcome::Skipped(Abort::CharacterBusy.reason().to_owned());
                }
                _ => format!("Bungie refused: {message}"),
            },
            bungie::Error::Status { status, .. } => format!("Bungie refused (HTTP {status})"),
            bungie::Error::Unreachable(_)
            | bungie::Error::BadUrl { .. }
            | bungie::Error::Decode(_)
            | bungie::Error::Malformed(_) => "Bungie did not answer, try again".to_owned(),
        };
        Outcome::Skipped(why)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ARMS_BUCKET: u32 = 3_551_918_588;
    /// The sockets of an armor piece as Bungie lists them: perks, the
    /// shader at 4, the ornament at 10.
    fn armor_definition(tier: i32) -> ItemDefinition {
        serde_json::from_value(json!({
            "classType": 0,
            "inventory": { "tierType": tier },
            "sockets": { "socketEntries": [
                { "socketTypeHash": 3_497_077_129_u32, "singleInitialItemHash": 2_805_134_531_u32,
                  "reusablePlugSetHash": 1221 },
                { "socketTypeHash": 1, "singleInitialItemHash": 0 },
                { "socketTypeHash": 2 },
                { "socketTypeHash": 3, "singleInitialItemHash": 0 },
                { "socketTypeHash": 2_321_980_680_u32, "singleInitialItemHash": 4_248_210_736_u32,
                  "reusablePlugSetHash": 236_342_179 },
                { "socketTypeHash": 5, "singleInitialItemHash": 320_680_844, "randomizedPlugSetHash": 7 },
                { "socketTypeHash": 6, "singleInitialItemHash": 0 },
                { "socketTypeHash": 7 },
                { "socketTypeHash": 8 },
                { "socketTypeHash": 9 },
                { "socketTypeHash": 3_615_823_056_u32, "singleInitialItemHash": 702_981_643,
                  "reusablePlugSetHash": 1_300_390_005 },
                { "socketTypeHash": 1_489_351_422_u32, "singleInitialItemHash": 951_340_179 },
            ] },
        }))
        .expect("valid definition")
    }

    fn entries(definition: &ItemDefinition) -> &[SocketEntry] {
        &definition.sockets.socket_entries
    }

    #[test]
    fn finds_the_sockets_by_what_they_start_with() {
        let found = CosmeticSockets::find(entries(&armor_definition(5)));
        assert_eq!(
            found.shader,
            Some(ShaderSocket {
                index: 4,
                plug_set: Some(236_342_179)
            })
        );
        assert_eq!(
            found.ornament,
            Some(OrnamentSocket {
                index: 10,
                default_plug: 702_981_643
            })
        );
    }

    #[test]
    fn a_piece_without_cosmetic_sockets_has_none() {
        let definition: ItemDefinition = serde_json::from_value(json!({
            "sockets": { "socketEntries": [
                { "singleInitialItemHash": 5 }, {}, { "singleInitialItemHash": 951_340_179 },
            ] },
        }))
        .expect("valid definition");
        assert_eq!(
            CosmeticSockets::find(entries(&definition)),
            CosmeticSockets {
                ornament: None,
                shader: None
            }
        );
        // A weapon: a shader socket and the other default ornament.
        let weapon: ItemDefinition = serde_json::from_value(json!({
            "sockets": { "socketEntries": [
                { "singleInitialItemHash": 1_959_648_454_u32 },
                { "singleInitialItemHash": 4_248_210_736_u32 },
            ] },
        }))
        .expect("valid definition");
        let found = CosmeticSockets::find(entries(&weapon));
        assert_eq!(found.shader.map(|s| s.index), Some(1));
        assert_eq!(
            found.ornament.map(|o| (o.index, o.default_plug)),
            Some((0, 1_959_648_454))
        );
    }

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
        let arms = Some(Slot::Arms);
        [
            entry(2001, Kind::Ornament, titan, arms, false),
            entry(2002, Kind::Ornament, Some(Class::Hunter), arms, false),
            entry(2003, Kind::Ornament, titan, Some(Slot::Helmet), false),
            entry(2004, Kind::Ornament, titan, arms, true),
            entry(2005, Kind::Ornament, None, arms, false),
            entry(3001, Kind::Shader, None, None, false),
            entry(3002, Kind::Shader, None, None, false),
            entry(4001, Kind::Weapon, None, None, false),
        ]
        .into_iter()
        .map(|item| (u32::try_from(item.hash).expect("small hash"), item))
        .collect()
    }

    /// A Titan wearing gauntlets `i1` whose shader (socket 4) and ornament
    /// (socket 10) hold `shader` and `ornament`.
    fn wearing(shader: u32, ornament: u32, plug_sets: &serde_json::Value) -> Profile {
        let mut sockets: Vec<serde_json::Value> = (0..12)
            .map(|_| json!({ "plugHash": 1, "isEnabled": true }))
            .collect();
        sockets[4] = json!({ "plugHash": shader, "isEnabled": true });
        sockets[10] = json!({ "plugHash": ornament, "isEnabled": true });
        let mut profile = json!({
            "characters": { "data": { "c1": {
                "characterId": "c1", "classType": 0,
            } } },
            "characterEquipment": { "data": { "c1": { "items": [
                { "itemHash": 77, "bucketHash": ARMS_BUCKET, "itemInstanceId": "i1" },
            ] } } },
            "itemComponents": { "sockets": { "data": { "i1": { "sockets": sockets } } } },
        });
        profile
            .as_object_mut()
            .expect("an object")
            .extend(plug_sets.as_object().cloned().expect("an object"));
        serde_json::from_value(profile).expect("valid profile")
    }

    /// What `plan` would decide for the gauntlets, without asking Bungie.
    fn plan_arms(
        profile: &Profile,
        definition: &ItemDefinition,
        ornament: Option<u32>,
        shader: Option<u32>,
    ) -> (Plan, Plan) {
        plan_arms_in(&catalog(), profile, definition, None, ornament, shader)
    }

    /// The equipped gauntlets are item 77; `piece` is the outfit's.
    fn plan_arms_in(
        catalog: &HashMap<u32, items::Model>,
        profile: &Profile,
        definition: &ItemDefinition,
        piece: Option<u32>,
        ornament: Option<u32>,
        shader: Option<u32>,
    ) -> (Plan, Plan) {
        let character = profile.character("c1").expect("a character");
        let wearer = Wearer {
            profile,
            character,
            catalog,
        };
        let equipped = Equipped {
            item_hash: 77,
            instance: "i1",
            definition,
            sockets: profile.sockets("i1"),
        };
        let found = CosmeticSockets::find(entries(definition));
        (
            wearer.plan_ornament(Slot::Arms, piece, ornament, &equipped, &found),
            wearer.plan_shader(shader, &equipped, &found),
        )
    }

    fn insert(socket: usize, plug: u32) -> Plan {
        Plan::Insert(Insert {
            instance: "i1".to_owned(),
            socket,
            plug,
        })
    }

    fn skipped(plan: &Plan) -> &str {
        match plan {
            Plan::Settled(Outcome::Skipped(why)) => why,
            other => panic!("expected a skip, got {other:?}"),
        }
    }

    #[test]
    fn inserts_the_outfits_ornament_and_shader() {
        let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
        let plans = plan_arms(&profile, &armor_definition(5), Some(2001), Some(3001));
        assert_eq!(plans, (insert(10, 2001), insert(4, 3001)));
    }

    #[test]
    fn leaves_what_is_in_place() {
        let profile = wearing(3001, 2001, &json!({}));
        let plans = plan_arms(&profile, &armor_definition(5), Some(2001), Some(3001));
        assert_eq!(
            plans,
            (
                Plan::Settled(Outcome::AlreadyInPlace),
                Plan::Settled(Outcome::AlreadyInPlace)
            )
        );
    }

    #[test]
    fn no_ornament_and_no_shader_restore_the_defaults() {
        let worn = wearing(3001, 2001, &json!({}));
        let plans = plan_arms(&worn, &armor_definition(5), None, None);
        assert_eq!(plans, (insert(10, 702_981_643), insert(4, DEFAULT_SHADER)));

        // Already default: either default ornament counts.
        let bare = wearing(DEFAULT_SHADER, 3_854_296_178, &json!({}));
        let plans = plan_arms(&bare, &armor_definition(5), None, None);
        assert_eq!(
            plans,
            (
                Plan::Settled(Outcome::AlreadyInPlace),
                Plan::Settled(Outcome::AlreadyInPlace)
            )
        );
    }

    #[test]
    fn an_ornament_must_fit_the_equipped_piece() {
        let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
        let plan =
            |ornament, tier| plan_arms(&profile, &armor_definition(tier), Some(ornament), None).0;
        assert!(
            skipped(&plan(2002, 5)).contains("does not fit"),
            "another class"
        );
        assert!(
            skipped(&plan(2003, 5)).contains("does not fit"),
            "another slot"
        );
        assert!(skipped(&plan(2004, 5)).contains("only fits exotic armor"));
        assert_eq!(plan(2004, 6), insert(10, 2004));
        assert_eq!(
            plan(2005, 5),
            insert(10, 2005),
            "shared ornaments fit every class"
        );
        assert!(skipped(&plan(9999, 5)).contains("not in the catalog"));
        assert!(
            skipped(&plan(3001, 5)).contains("not in the catalog"),
            "a shader is no ornament"
        );
    }

    #[test]
    fn a_legendary_armor_piece_is_a_transmog_ornament() {
        let titan = Some(Class::Titan);
        let arms = Some(Slot::Arms);
        let mut catalog = catalog();
        for entry in [
            entry(77, Kind::Armor, titan, arms, false),
            entry(6001, Kind::Armor, titan, arms, false),
            entry(6002, Kind::Armor, titan, arms, true),
            entry(6003, Kind::Armor, titan, Some(Slot::Helmet), false),
            entry(6004, Kind::Armor, Some(Class::Hunter), arms, false),
        ] {
            catalog.insert(u32::try_from(entry.hash).expect("small hash"), entry);
        }
        let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
        let plan = |ornament, tier| {
            plan_arms_in(
                &catalog,
                &profile,
                &armor_definition(tier),
                None,
                Some(ornament),
                None,
            )
            .0
        };
        assert_eq!(plan(6001, 5), insert(10, 6001), "same class and slot");
        assert!(skipped(&plan(6002, 5)).contains("exotic armor takes no other armor's look"));
        assert!(
            skipped(&plan(6003, 5)).contains("armor for this slot"),
            "another slot"
        );
        assert!(
            skipped(&plan(6004, 5)).contains("armor for this slot"),
            "another class"
        );
        assert!(skipped(&plan(77, 5)).contains("the piece itself"));
        // An armor piece is only judged against a piece we know.
        catalog.remove(&77);
        let plan = plan_arms_in(
            &catalog,
            &profile,
            &armor_definition(5),
            None,
            Some(6001),
            None,
        )
        .0;
        assert!(skipped(&plan).contains("equipped piece is not in the catalog"));
    }

    #[test]
    fn without_an_ornament_the_outfits_piece_is_the_look() {
        let titan = Some(Class::Titan);
        let arms = Some(Slot::Arms);
        let mut catalog = catalog();
        let mut twin = entry(6005, Kind::Armor, titan, arms, false);
        twin.look_key = "same".to_owned();
        let mut worn = entry(77, Kind::Armor, titan, arms, false);
        worn.look_key = "same".to_owned();
        for entry in [
            worn,
            twin,
            entry(6001, Kind::Armor, titan, arms, false),
            entry(6002, Kind::Armor, titan, arms, true),
        ] {
            catalog.insert(u32::try_from(entry.hash).expect("small hash"), entry);
        }
        // The gauntlets wear a default ornament.
        let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
        let plan = |piece| {
            plan_arms_in(
                &catalog,
                &profile,
                &armor_definition(5),
                Some(piece),
                None,
                None,
            )
            .0
        };
        assert_eq!(
            plan(6001,),
            insert(10, 6001),
            "another legendary: its transmog"
        );
        assert!(skipped(&plan(6002)).contains("Item 6002 is exotic: equip it in game"));
        assert_eq!(
            plan(77),
            Plan::Settled(Outcome::AlreadyInPlace),
            "the piece worn"
        );
        assert_eq!(
            plan(6005),
            Plan::Settled(Outcome::AlreadyInPlace),
            "a piece of the same look"
        );
    }

    #[test]
    fn an_unknown_shader_is_refused() {
        let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
        let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(2001));
        assert!(skipped(&shader).contains("not in the catalog"));
    }

    #[test]
    fn pieces_without_the_sockets_are_skipped() {
        let profile = wearing(3001, 2001, &json!({}));
        let bare: ItemDefinition =
            serde_json::from_value(json!({ "sockets": { "socketEntries": [] } }))
                .expect("valid definition");
        let (ornament, shader) = plan_arms(&profile, &bare, Some(2001), Some(3001));
        assert!(skipped(&ornament).contains("no ornament socket"));
        assert!(skipped(&shader).contains("no shader socket"));
    }

    #[test]
    fn a_shader_the_player_lacks_is_not_replaced() {
        // Shader 3001 is worn; the plug set of the socket lists it as locked.
        let locked = json!({ "profilePlugSets": { "data": { "plugs": {
            "236342179": [
                { "plugItemHash": 3001, "enabled": false },
                { "plugItemHash": 3002, "enabled": true },
            ],
        } } } });
        let profile = wearing(3001, 702_981_643, &locked);
        let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(3002));
        assert!(skipped(&shader).contains("would lose it"));

        // Unlocked, or not listed anywhere we can read: replaced.
        let unlocked = json!({ "profilePlugSets": { "data": { "plugs": {
            "236342179": [{ "plugItemHash": 3001, "enabled": true }],
        } } } });
        let profile = wearing(3001, 702_981_643, &unlocked);
        let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(3002));
        assert_eq!(shader, insert(4, 3002));
        let unknown = wearing(3001, 702_981_643, &json!({}));
        let (_, shader) = plan_arms(&unknown, &armor_definition(5), None, Some(3002));
        assert_eq!(shader, insert(4, 3002));

        // The default shader is always free to replace.
        let default = wearing(DEFAULT_SHADER, 702_981_643, &locked);
        let (_, shader) = plan_arms(&default, &armor_definition(5), None, Some(3002));
        assert_eq!(shader, insert(4, 3002));
    }
}
