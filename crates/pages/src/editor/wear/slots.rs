//! The in-game loadout slots of the characters, and the Actions menu entries
//! that set the outfit on them.

use dfl_types::account::Character;
use glubus_ui::{MenuAction, MenuGlyph};
use leptos::prelude::*;
use state::api::icon_url;

/// An in-game loadout slot of a character, as the panel offers it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Slot {
    /// From 0, as Bungie numbers them.
    pub(super) index: usize,
    name: String,
    /// Full URLs of the icon of the loadout and of the color tile behind it.
    glyph: Option<MenuGlyph>,
}

/// The slots of each character, by character id.
pub(super) type Loadouts = Vec<(String, Vec<Slot>)>;

/// The slots of the character `id`: none until they are read.
pub(super) fn slots_of(known: &Loadouts, id: &str) -> Vec<Slot> {
    known
        .iter()
        .find(|(known, _)| known == id)
        .map(|(_, found)| found.clone())
        .unwrap_or_default()
}

/// What the player sees of slot `index`: the name it has, else its number.
pub(super) fn slot_label(slots: &[Slot], index: usize) -> String {
    slots.iter().find(|slot| slot.index == index).map_or_else(
        || format!("loadout {}", index + 1),
        |slot| format!("“{}” (loadout {})", slot.name, index + 1),
    )
}

/// The slots in the loadouts overview of the account.
#[cfg(feature = "hydrate")]
pub(super) fn from_overview(overview: dfl_types::loadouts::Overview) -> Loadouts {
    overview
        .characters
        .into_iter()
        .map(|owner| {
            let found = owner
                .loadouts
                .into_iter()
                .map(|loadout| Slot {
                    index: loadout.index,
                    name: loadout.name,
                    glyph: loadout.icon.as_deref().map(|icon| MenuGlyph {
                        image: icon_url(icon),
                        backdrop: loadout.color.as_deref().map(icon_url),
                        named: true,
                    }),
                })
                .collect();
            (owner.character.id, found)
        })
        .collect()
}

/// `action` with `glyph` on it, if there is one.
fn with_glyph(action: MenuAction, glyph: Option<MenuGlyph>) -> MenuAction {
    match glyph {
        Some(glyph) => action.glyph(glyph),
        None => action,
    }
}

/// The emblem of a character as a glyph; `named` when words follow it.
fn emblem_glyph(emblem: Option<&str>, named: bool) -> Option<MenuGlyph> {
    emblem.map(|emblem| MenuGlyph {
        image: icon_url(emblem),
        backdrop: None,
        named,
    })
}

/// The submenu of one character: what it has equipped, then each of its
/// in-game loadouts (`found`). `go` runs the choice.
fn character_entry(
    character: Character,
    found: &[Slot],
    go: Callback<(Character, Option<usize>)>,
) -> MenuAction {
    let equipped = {
        let emblem = character.emblem_path.clone();
        let character = character.clone();
        let action = MenuAction::new(
            "Equipped",
            Callback::new(move |()| go.run((character.clone(), None))),
        );
        // What the character wears now: its emblem, then the words.
        with_glyph(action, emblem_glyph(emblem.as_deref(), true))
    };
    let loadouts = found.iter().map(|slot| {
        let character = character.clone();
        let index = slot.index;
        let action = MenuAction::new(
            slot_label(found, index),
            Callback::new(move |()| go.run((character.clone(), Some(index)))),
        );
        with_glyph(action, slot.glyph.clone())
    });
    let entries: Vec<MenuAction> = std::iter::once(equipped).chain(loadouts).collect();
    let entry = MenuAction::submenu(character.title(), Signal::stored(entries));
    with_glyph(entry, emblem_glyph(character.emblem_path.as_deref(), false))
}

/// The entries of the Actions menu: each of the `fitting` characters, or the
/// word that none is of the outfit's class.
pub(super) fn menu_entries(
    fitting: Vec<Character>,
    known: &Loadouts,
    go: Callback<(Character, Option<usize>)>,
) -> Vec<MenuAction> {
    if fitting.is_empty() {
        return vec![
            MenuAction::new(
                "None of your characters is of this class",
                Callback::new(|()| {}),
            )
            .disabled(),
        ];
    }
    fitting
        .into_iter()
        .map(|character| {
            let found = slots_of(known, &character.id);
            character_entry(character, &found, go)
        })
        .collect()
}
