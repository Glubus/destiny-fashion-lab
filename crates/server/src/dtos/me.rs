//! The answers about the signed-in user, in the types of `dfl-types` (the
//! contract the REST routes and the server functions share), made from what
//! the domain crates return.

use bungie::{Character, Withheld};
use dfl_types::{
    account::{self, Imported, Me},
    loadouts::{self, Equipped, LoadoutsStatus},
    outfit::Payload,
    owned::{Inventory, Status as OwnedStatus},
    wear::{Event, Outcome as PartOutcome, PartKind, PlanPart, PlanSlot, Status as WearStatus},
};
use serde::{Deserialize, Serialize};

use wardrobe::{
    character_loadouts::Loadout,
    character_outfit::CharacterOutfit,
    loadouts_overview::{Overview, Shown},
    outfits,
    owned::{self, Owned},
};

use super::outfits::{piece, reread};
use crate::api_error::ApiError;
use wear::{Outcome, Part, PartPreview, Target, TargetPreview};

/// Sign-in is not configured on this server.
#[must_use]
pub const fn unavailable() -> Me {
    Me {
        available: false,
        signed_in: false,
        display_name: None,
        characters: None,
    }
}

/// A character to import the outfit of; `None` for a class this site does
/// not know.
#[must_use]
pub fn character(character: &Character) -> Option<account::Character> {
    Some(account::Character {
        id: character.character_id.clone(),
        class: reread(&character.class()?).ok()?,
        body: reread(&character.body()).ok()?,
        light: character.light,
        emblem_path: character.emblem_path.clone(),
        emblem_background_path: character.emblem_background_path.clone(),
        last_played: Some(character.date_last_played.clone()).filter(|date| !date.is_empty()),
    })
}

fn payload(payload: &outfits::Payload) -> Result<Payload, ApiError> {
    reread(payload)
}

/// The outfit a character wears, as the editor takes it.
///
/// # Errors
/// When the stored payload is not one the editor reads: a fault of ours.
pub fn imported(outfit: CharacterOutfit) -> Result<Imported, ApiError> {
    Ok(Imported {
        payload: payload(&outfit.payload)?,
        skipped: outfit.skipped,
    })
}

/// The outfit to wear, as `POST /api/me/characters/{id}/apply` takes it. The
/// answer is a stream of [`Event`] lines.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WearRequest {
    pub payload: outfits::Payload,
    /// The share code of the outfit on screen, when it comes from one: a
    /// run Bungie lets through counts as a wear of it.
    #[serde(default)]
    pub code: Option<String>,
}

#[must_use]
pub const fn wear_status(status: wear::Status) -> WearStatus {
    match status {
        wear::Status::Done => WearStatus::Done,
        wear::Status::MissingScope => WearStatus::NeedsMoveEquipScope,
        wear::Status::CharacterBusy => WearStatus::CharacterBusy,
    }
}

fn part_state(outcome: Option<Outcome>) -> (PartOutcome, Option<String>) {
    match outcome {
        None => (PartOutcome::Pending, None),
        Some(Outcome::Applied) => (PartOutcome::Applied, None),
        Some(Outcome::AlreadyInPlace) => (PartOutcome::AlreadyInPlace, None),
        Some(Outcome::Skipped(reason)) => (PartOutcome::Skipped, Some(reason)),
    }
}

fn plan_part(part: PartPreview) -> PlanPart {
    let (outcome, reason) = part_state(part.outcome);
    PlanPart {
        name: part.name,
        outcome,
        reason,
    }
}

/// One slot of the plan.
#[must_use]
pub fn plan_slot(preview: TargetPreview) -> PlanSlot {
    PlanSlot {
        slot: preview.target.name().to_owned(),
        label: preview.target.label().to_owned(),
        ornament: preview.ornament.map(plan_part),
        shader: plan_part(preview.shader),
    }
}

/// A pending change is done.
#[must_use]
pub fn part_event(target: Target, part: Part, outcome: Outcome) -> Event {
    let (outcome, reason) = part_state(Some(outcome));
    Event::Part {
        slot: target.name().to_owned(),
        part: match part {
            Part::Ornament => PartKind::Ornament,
            Part::Shader => PartKind::Shader,
        },
        outcome,
        reason,
    }
}

/// What the account owns.
#[must_use]
pub fn inventory(owned: &Owned) -> Inventory {
    Inventory {
        status: match owned.status {
            owned::Status::Ready => OwnedStatus::Ready,
            owned::Status::NeedsInventoryScope => OwnedStatus::NeedsInventoryScope,
            owned::Status::Unavailable => OwnedStatus::Unavailable,
        },
        hashes: owned.hashes.clone(),
    }
}

fn loadout(shown: Shown<Loadout>) -> Result<loadouts::Loadout, ApiError> {
    let loadout = shown.item;
    Ok(loadouts::Loadout {
        index: loadout.index,
        name: loadout.name,
        icon: loadout.icon,
        color: loadout.color,
        payload: payload(&loadout.outfit.payload)?,
        skipped: loadout.outfit.skipped,
        look: shown.look.into_iter().map(piece).collect(),
    })
}

fn equipped(shown: Shown<CharacterOutfit>) -> Result<Equipped, ApiError> {
    Ok(Equipped {
        payload: payload(&shown.item.payload)?,
        skipped: shown.item.skipped,
        look: shown.look.into_iter().map(piece).collect(),
    })
}

/// Every character with what it wears and its loadouts.
///
/// # Errors
/// When a stored payload is not one the editor reads: a fault of ours.
pub fn overview(overview: Overview) -> Result<loadouts::Overview, ApiError> {
    let status = match overview.withheld {
        None => LoadoutsStatus::Ready,
        Some(Withheld::MissingScope) => LoadoutsStatus::NeedsInventoryScope,
        Some(Withheld::Disabled) => LoadoutsStatus::Unavailable,
    };
    let mut characters = Vec::with_capacity(overview.characters.len());
    for entry in overview.characters {
        let Some(character) = character(&entry.character) else {
            continue;
        };
        characters.push(loadouts::Owner {
            character,
            equipped: equipped(entry.equipped)?,
            loadouts: entry
                .loadouts
                .into_iter()
                .map(loadout)
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(loadouts::Overview { status, characters })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn withheld_loadouts_are_a_typed_status_not_an_error() {
        let make = |withheld| Overview {
            withheld,
            characters: Vec::new(),
        };
        let scope = overview(make(Some(Withheld::MissingScope))).expect("converts");
        assert_eq!(
            serde_json::to_value(&scope).expect("serializes"),
            serde_json::json!({ "status": "needs_inventory_scope", "characters": [] })
        );
        let off = overview(make(Some(Withheld::Disabled))).expect("converts");
        assert_eq!(off.status, LoadoutsStatus::Unavailable);
        let ready = overview(make(None)).expect("converts");
        assert_eq!(ready.status, LoadoutsStatus::Ready);
    }

    /// The lines of the run are the ones the stream always had.
    #[test]
    fn a_wear_line_is_what_the_stream_always_said() {
        let applied = part_event(
            Target::Weapon,
            Part::Shader,
            Outcome::Skipped("not owned".to_owned()),
        );
        assert_eq!(
            serde_json::to_string(&applied).expect("serializes"),
            r#"{"event":"part","slot":"weapon","part":"shader","outcome":"skipped","reason":"not owned"}"#
        );
        let applied = part_event(Target::Weapon, Part::Ornament, Outcome::Applied);
        assert_eq!(
            serde_json::to_string(&applied).expect("serializes"),
            r#"{"event":"part","slot":"weapon","part":"ornament","outcome":"applied"}"#
        );
    }
}
