//! What a target holds, and the tile that shows it and opens the picker.

pub(super) mod palette;

use self::palette::palette_groups;
use dfl_types::game::{Game, ItemId};
use dfl_types::outfit::{DEFAULT_WEAPON, Kind, Label, Slot};
use glubus_ui::{ItemTile, Placeholder, TileSize};
use leptos::prelude::*;
use state::{
    api::icon_url,
    outfit::{Editor, PickerTarget},
    owned::Owned,
};

/// What `target` holds, when something is picked.
pub(in crate::editor) fn chosen(editor: Editor, target: PickerTarget) -> Option<ItemId> {
    match target.slot {
        Some(slot) => {
            let pick = editor.slot(slot).get();
            let hash = match target.kind {
                Kind::Ornament => pick.ornament,
                Kind::Shader => pick.shader,
                Kind::Armor | Kind::Weapon => pick.item,
            };
            hash.map(|hash| pick.id(hash))
        }
        None => {
            let pick = editor.weapon.get();
            if target.kind == Kind::Shader {
                pick.shader
            } else {
                pick.item
            }
            .map(ItemId::destiny2)
        }
    }
}

/// Puts entry `id` of a list on `target`, naming it in the editor first,
/// as a press on its tile does.
pub(in crate::editor) fn wear(editor: Editor, target: PickerTarget, id: ItemId, label: &Label) {
    editor.labels.update(|labels| {
        labels.insert(id, label.clone());
    });
    editor.choose(target, Some(id));
}

/// What the stage shows when `target` holds nothing: the class's default
/// armor or weapon, Destiny 2's.
pub(super) fn fallback(editor: Editor, target: PickerTarget) -> Option<ItemId> {
    match (target.slot, target.kind) {
        (Some(slot), Kind::Armor) => Some(editor.class.get().default_armor(slot)),
        (None, Kind::Weapon) => Some(DEFAULT_WEAPON),
        _ => None,
    }
    .map(ItemId::destiny2)
}

/// The badge of an item of `game`: Destiny 2's need none.
pub(super) fn game_badge(game: Game) -> Option<String> {
    (game != Game::Destiny2).then(|| game.short().to_owned())
}

/// Whether the armor piece of `slot` counts in what the visitor must own:
/// without an ornament it is the look; under one only an exotic piece does,
/// as its ornaments fit it alone, while any legendary piece of the slot
/// wears a legendary ornament.
fn piece_counts(editor: Editor, slot: Slot) -> bool {
    let target = |kind| PickerTarget {
        slot: Some(slot),
        kind,
    };
    chosen(editor, target(Kind::Ornament)).is_none()
        || chosen(editor, target(Kind::Armor)).is_some_and(|id| {
            editor
                .labels
                .with(|labels| labels.get(&id).is_some_and(|label| label.exotic))
        })
}

/// Name of the item shown for `target`.
pub(in crate::editor) fn shown_name(editor: Editor, target: PickerTarget) -> String {
    chosen(editor, target)
        .or_else(|| fallback(editor, target))
        .map_or_else(String::new, |id| editor.label(id))
}

/// A tile of what `target` holds that opens the picker on it, or on `opens`
/// when given. With `dressed_by`, the tile pictures what that target holds
/// when it holds something (the ornament over a piece). A tile of something
/// the visitor does not own is marked, and stays usable.
#[component]
pub(in crate::editor) fn PickTile(
    editor: Editor,
    target: PickerTarget,
    size: TileSize,
    #[prop(optional)] dressed_by: Option<PickerTarget>,
    #[prop(optional)] opens: Option<PickerTarget>,
) -> impl IntoView {
    let opens = opens.unwrap_or(target);
    let owned: Owned = expect_context();
    move || {
        let held = dressed_by
            .and_then(|over| chosen(editor, over))
            .or_else(|| chosen(editor, target));
        // An empty ornament socket shows the piece's own look, as the
        // game's "Default ornament" does.
        let default_look = held.is_none() && target.kind == Kind::Ornament;
        let hash = held.or_else(|| fallback(editor, target)).or_else(|| {
            let piece = PickerTarget {
                slot: target.slot,
                kind: Kind::Armor,
            };
            default_look
                .then(|| chosen(editor, piece).or_else(|| fallback(editor, piece)))
                .flatten()
        });
        let label = hash.and_then(|id| editor.labels.with(|labels| labels.get(&id).cloned()));
        let name = match hash {
            Some(_) if default_look => "Default ornament".to_owned(),
            Some(id) => editor.label(id),
            None => format!("Add {}", target.kind.label().to_lowercase()),
        };
        let game = hash.map_or(Game::Destiny2, |id| id.game);
        let icon = label
            .as_ref()
            .and_then(|label| label.icon.as_deref().map(icon_url));
        let exotic = label.as_ref().is_some_and(|label| label.exotic);
        let animated = !default_look && label.as_ref().is_some_and(|label| label.animated);
        let selected = editor.picker.get() == Some(opens);
        // What is shown, and the piece under an ornament or a default look.
        let base = PickerTarget {
            slot: target.slot,
            kind: Kind::Armor,
        };
        let under = (default_look || (dressed_by.is_some() && target.kind == Kind::Armor))
            .then(|| chosen(editor, base))
            .flatten()
            .filter(|_| target.slot.is_some_and(|slot| piece_counts(editor, slot)));
        let missing = owned.lacks_any(held.into_iter().chain(under));
        // Where to get what is missing, else what the tile shows.
        let sourced = held
            .into_iter()
            .chain(under)
            .find(|id| owned.lacks(*id))
            .or(hash);
        let note = sourced
            .and_then(|id| {
                editor
                    .labels
                    .with(|labels| labels.get(&id).and_then(|label| label.source.clone()))
            })
            .map(|source| format!("Source: {source}"));
        let palette = hash
            .map(|id| {
                editor.labels.with(|labels| {
                    palette_groups(labels.get(&id).and_then(|label| label.palette.as_ref()))
                })
            })
            .unwrap_or_default();
        view! {
            <ItemTile
                name
                icon
                size
                palette
                exotic
                animated
                selected
                missing
                note
                kind=Some(kind_line(target, exotic, game))
                badge=game_badge(game)
                placeholder=hash.is_none().then_some(Placeholder::Pick)
                on_press=Callback::new(move |()| editor.picker.set(Some(opens)))
            />
        }
    }
}

/// What an item of `target` and `game` is, as its card says under its name:
/// "Exotic helmet", "Gauntlets ornament", "Shader", "Destiny 1 shader".
pub(super) fn kind_line(target: PickerTarget, exotic: bool, game: Game) -> String {
    let place = target.slot.map_or("Weapon", Slot::label);
    let what = match target.kind {
        Kind::Shader => Kind::Shader.label().to_owned(),
        Kind::Ornament => format!("{place} ornament"),
        Kind::Armor | Kind::Weapon => place.to_owned(),
    };
    let what = if exotic {
        format!("Exotic {}", what.to_lowercase())
    } else {
        what
    };
    if game == Game::Destiny2 {
        what
    } else {
        format!("{} {}", game.label(), what.to_lowercase())
    }
}
