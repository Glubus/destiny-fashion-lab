use dfl_types::guardian::{Body, Class};
use serde::{Deserialize, Serialize};

use crate::{
    bungie::{Character, Withheld},
    models::{
        apply_outfit::{self, Outcome, Part, PartPreview, Target, TargetPreview},
        character_loadouts::Loadout,
        character_outfit::CharacterOutfit,
        loadouts_overview::{LookPiece, Overview, Shown},
        outfits::Payload,
        owned::{self, Owned},
    },
};

/// `GET /api/me`: whether sign-in is offered, and who is signed in.
#[derive(Debug, Serialize, Deserialize)]
pub struct MeResponse {
    /// Bungie credentials are configured.
    pub available: bool,
    pub signed_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Most recently played first. Absent when Bungie did not answer, so
    /// that "no characters" and "could not read them" differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characters: Option<Vec<CharacterSummary>>,
}

impl MeResponse {
    #[must_use]
    pub const fn unavailable() -> Self {
        Self {
            available: false,
            signed_in: false,
            display_name: None,
            characters: None,
        }
    }

    #[must_use]
    pub const fn signed_out() -> Self {
        Self {
            available: true,
            signed_in: false,
            display_name: None,
            characters: None,
        }
    }
}

/// A character to import the outfit of.
#[derive(Debug, Serialize, Deserialize)]
pub struct CharacterSummary {
    /// Bungie's character id, a decimal string.
    pub id: String,
    pub class: Class,
    pub body: Body,
    pub light: i32,
    /// Path of the emblem icon on the Bungie CDN.
    pub emblem_path: Option<String>,
    /// Path of the emblem's wide banner on the Bungie CDN.
    pub emblem_background_path: Option<String>,
    /// When the character was last played, ISO 8601.
    pub last_played: Option<String>,
}

impl CharacterSummary {
    /// `None` for a class this site does not know.
    #[must_use]
    pub fn new(character: &Character) -> Option<Self> {
        Some(Self {
            id: character.character_id.clone(),
            class: character.class()?,
            body: character.body(),
            light: character.light,
            emblem_path: character.emblem_path.clone(),
            emblem_background_path: character.emblem_background_path.clone(),
            last_played: Some(character.date_last_played.clone()).filter(|date| !date.is_empty()),
        })
    }
}

/// `GET /api/me/characters/{id}/outfit`.
#[derive(Debug, Serialize, Deserialize)]
pub struct ImportedOutfit {
    pub payload: Payload,
    /// What the catalog could not show, one readable line each.
    pub skipped: Vec<String>,
}

impl From<CharacterOutfit> for ImportedOutfit {
    fn from(outfit: CharacterOutfit) -> Self {
        Self {
            payload: outfit.payload,
            skipped: outfit.skipped,
        }
    }
}

/// `POST /api/me/characters/{id}/apply`: the outfit to wear. The answer is
/// a stream of [`WearEvent`] lines.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WearRequest {
    pub payload: Payload,
    /// The share code of the outfit on screen, when it comes from one: a
    /// run Bungie lets through counts as a wear of it.
    #[serde(default)]
    pub code: Option<String>,
}

/// How wearing an outfit in game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WearStatus {
    /// Every slot was dealt with: see each slot's outcome.
    Done,
    /// The Bungie application needs the permission "Move or equip your
    /// Destiny 2 items" (bungie.net/en/Application); the user signs in
    /// again for it to apply. Nothing was changed.
    NeedsMoveEquipScope,
    /// The character is in an activity: Bungie only changes gear in orbit,
    /// in a social space or offline.
    CharacterBusy,
}

impl From<apply_outfit::Status> for WearStatus {
    fn from(status: apply_outfit::Status) -> Self {
        match status {
            apply_outfit::Status::Done => Self::Done,
            apply_outfit::Status::MissingScope => Self::NeedsMoveEquipScope,
            apply_outfit::Status::CharacterBusy => Self::CharacterBusy,
        }
    }
}

/// Where one ornament or shader stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartOutcome {
    /// Waits for its call to Bungie: a `part` line tells how it went.
    Pending,
    Applied,
    AlreadyInPlace,
    Skipped,
}

/// Where one ornament or shader stands, and why when skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartState {
    pub outcome: PartOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl From<Option<Outcome>> for PartState {
    fn from(outcome: Option<Outcome>) -> Self {
        let (outcome, reason) = match outcome {
            None => (PartOutcome::Pending, None),
            Some(Outcome::Applied) => (PartOutcome::Applied, None),
            Some(Outcome::AlreadyInPlace) => (PartOutcome::AlreadyInPlace, None),
            Some(Outcome::Skipped(reason)) => (PartOutcome::Skipped, Some(reason)),
        };
        Self { outcome, reason }
    }
}

/// An ornament or shader of a slot: what goes in ("Default shader" for
/// the base look) and where it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WornPart {
    pub name: String,
    #[serde(flatten)]
    pub state: PartState,
}

impl From<PartPreview> for WornPart {
    fn from(part: PartPreview) -> Self {
        Self {
            name: part.name,
            state: part.outcome.into(),
        }
    }
}

/// One slot of the outfit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WornSlot {
    /// `helmet`, `arms`, `chest`, `legs`, `class_item` or `weapon`.
    pub slot: String,
    pub label: String,
    /// Absent for the weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornament: Option<WornPart>,
    pub shader: WornPart,
}

impl From<TargetPreview> for WornSlot {
    fn from(preview: TargetPreview) -> Self {
        Self {
            slot: preview.target.name().to_owned(),
            label: preview.target.label().to_owned(),
            ornament: preview.ornament.map(Into::into),
            shader: preview.shader.into(),
        }
    }
}

/// `ornament` or `shader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WornPartKind {
    Ornament,
    Shader,
}

/// One line of the answer (newline-delimited JSON, sent as it happens):
/// first `plan`, then one `part` per pending change in the plan's order,
/// as Bungie answers each, then `end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WearEvent {
    /// Every slot, in the order of the changes; the `pending` ones are
    /// made next, one at a time.
    Plan { slots: Vec<WornSlot> },
    /// A pending change is done.
    Part {
        slot: String,
        part: WornPartKind,
        #[serde(flatten)]
        state: PartState,
    },
    /// The run is over.
    End { status: WearStatus },
}

impl WearEvent {
    #[must_use]
    pub fn part(target: Target, part: Part, outcome: Outcome) -> Self {
        Self::Part {
            slot: target.name().to_owned(),
            part: match part {
                Part::Ornament => WornPartKind::Ornament,
                Part::Shader => WornPartKind::Shader,
            },
            state: Some(outcome).into(),
        }
    }
}

/// Whether Bungie let the loadouts be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadoutsStatus {
    /// Each character's `loadouts` lists its saved loadouts, possibly none.
    Ready,
    /// Bungie withholds the vault, inventory and loadouts: the Bungie
    /// application needs the scope "Read your Destiny 2 vault and
    /// inventory" (bungie.net/en/Application); the user may have to sign in
    /// again for it to apply.
    NeedsInventoryScope,
    /// Bungie has switched loadouts off for now.
    Unavailable,
}

/// Whether what the account owns could be worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnedStatus {
    /// `hashes` is what the account owns.
    Ready,
    /// Bungie withholds the vault and inventories (see
    /// [`LoadoutsStatus::NeedsInventoryScope`]); `hashes` is empty.
    NeedsInventoryScope,
    /// Bungie did not answer; `hashes` is empty.
    Unavailable,
}

/// `GET /api/me/owned`: the catalog hashes the account can use, armor,
/// ornaments, shaders and weapons, each widened to every catalog hash with
/// the same look.
#[derive(Debug, Serialize, Deserialize)]
pub struct OwnedResponse {
    pub status: OwnedStatus,
    pub hashes: Vec<u32>,
}

impl From<&Owned> for OwnedResponse {
    fn from(owned: &Owned) -> Self {
        Self {
            status: match owned.status {
                owned::Status::Ready => OwnedStatus::Ready,
                owned::Status::NeedsInventoryScope => OwnedStatus::NeedsInventoryScope,
                owned::Status::Unavailable => OwnedStatus::Unavailable,
            },
            hashes: owned.hashes.clone(),
        }
    }
}

/// `GET /api/me/loadouts`: every character, most recently played first.
#[derive(Debug, Serialize, Deserialize)]
pub struct LoadoutsOverview {
    pub status: LoadoutsStatus,
    pub characters: Vec<CharacterLoadoutsView>,
}

/// A character with what it wears now and its saved loadouts.
#[derive(Debug, Serialize, Deserialize)]
pub struct CharacterLoadoutsView {
    #[serde(flatten)]
    pub character: CharacterSummary,
    pub equipped: EquippedView,
    /// By slot; empty unless `status` is `ready`.
    pub loadouts: Vec<LoadoutView>,
}

/// What a character wears now.
#[derive(Debug, Serialize, Deserialize)]
pub struct EquippedView {
    pub payload: Payload,
    /// What the catalog could not show, one readable line each.
    pub skipped: Vec<String>,
    /// What the guardian visibly wears, for a preview.
    pub look: Vec<LookPiece>,
}

/// One in-game loadout, as an outfit.
#[derive(Debug, Serialize, Deserialize)]
pub struct LoadoutView {
    /// Slot among the character's loadouts, from 0.
    pub index: usize,
    pub name: String,
    pub payload: Payload,
    /// What the catalog could not show, one readable line each.
    pub skipped: Vec<String>,
    /// What the guardian visibly wears, for a preview.
    pub look: Vec<LookPiece>,
}

impl From<Shown<Loadout>> for LoadoutView {
    fn from(shown: Shown<Loadout>) -> Self {
        let loadout = shown.item;
        Self {
            index: loadout.index,
            name: loadout.name,
            payload: loadout.outfit.payload,
            skipped: loadout.outfit.skipped,
            look: shown.look,
        }
    }
}

impl From<Shown<CharacterOutfit>> for EquippedView {
    fn from(shown: Shown<CharacterOutfit>) -> Self {
        Self {
            payload: shown.item.payload,
            skipped: shown.item.skipped,
            look: shown.look,
        }
    }
}

impl From<Overview> for LoadoutsOverview {
    fn from(overview: Overview) -> Self {
        let status = match overview.withheld {
            None => LoadoutsStatus::Ready,
            Some(Withheld::MissingScope) => LoadoutsStatus::NeedsInventoryScope,
            Some(Withheld::Disabled) => LoadoutsStatus::Unavailable,
        };
        let characters = overview
            .characters
            .into_iter()
            .filter_map(|entry| {
                Some(CharacterLoadoutsView {
                    character: CharacterSummary::new(&entry.character)?,
                    equipped: entry.equipped.into(),
                    loadouts: entry.loadouts.into_iter().map(Into::into).collect(),
                })
            })
            .collect();
        Self { status, characters }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn withheld_loadouts_are_a_typed_status_not_an_error() {
        let overview = |withheld| Overview {
            withheld,
            characters: Vec::new(),
        };
        let scope: LoadoutsOverview = overview(Some(Withheld::MissingScope)).into();
        assert_eq!(
            serde_json::to_value(&scope).expect("serializes"),
            serde_json::json!({ "status": "needs_inventory_scope", "characters": [] })
        );
        let off: LoadoutsOverview = overview(Some(Withheld::Disabled)).into();
        assert_eq!(off.status, LoadoutsStatus::Unavailable);
        let ready: LoadoutsOverview = overview(None).into();
        assert_eq!(ready.status, LoadoutsStatus::Ready);
    }
}
