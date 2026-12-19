//! The page of a catalog find as the picker's grid.

pub(super) mod arrows;

use self::arrows::Stepping;
use super::tile::palette::palette_groups;
use super::tile::{fallback, game_badge, kind_line, wear};
use dfl_types::catalog::CatalogPage;
use dfl_types::game::ItemId;
use dfl_types::outfit::{Kind, Slot};
use glubus_ui::{ItemResults, ItemTile, Placeholder};
use leptos::prelude::*;
use state::{
    api::icon_url,
    outfit::{Editor, PickerTarget},
    owned::Owned,
};

/// The tiles of the page `found`, the "None" or "Default" tile first on the
/// first page, and the pager under them. `current` is what the target holds,
/// `flashed` the entry the dice just drew.
#[component]
pub(super) fn PickerResults(
    editor: Editor,
    target: Memo<PickerTarget>,
    place: Option<Slot>,
    current: Memo<Option<ItemId>>,
    flashed: RwSignal<Option<ItemId>>,
    stepping: Stepping,
    page: RwSignal<u64>,
    found: CatalogPage,
) -> impl IntoView {
    let owned: Owned = expect_context();
    let pick = move |id: Option<ItemId>| {
        Callback::new(move |()| {
            editor.choose(target.get_untracked(), id);
            stepping.set(None);
        })
    };
    let kind = target.get_untracked().kind;
    // No ornament is the piece's own look: the game's "Default ornament".
    let caption = if kind == Kind::Ornament
        || fallback(editor, PickerTarget { slot: place, kind }).is_some()
    {
        "Default"
    } else {
        "None"
    };
    let nothing = (found.page == 1).then_some(move || {
        view! {
            <ItemTile
                name=caption
                caption=caption
                placeholder=Some(Placeholder::Clear)
                selected=Signal::derive(move || current.get().is_none())
                on_press=pick(None)
            />
        }
    });
    let entries = found
        .items
        .into_iter()
        .map(|entry| {
            let id = ItemId::new(entry.game, entry.hash);
            let label = entry.label();
            let icon = entry.icon.as_deref().map(icon_url);
            let exotic = entry.exotic;
            let animated = entry.animated;
            let kind = kind_line(target.get_untracked(), exotic, entry.game);
            let badge = game_badge(entry.game);
            let note = entry
                .source
                .as_ref()
                .map(|source| format!("Source: {source}"));
            let name = entry.name;
            let palette = palette_groups(entry.palette.as_ref());
            let select = Callback::new(move |()| {
                wear(editor, target.get_untracked(), id, &label);
                stepping.set(None);
            });
            view! {
                <ItemTile
                    name=name.clone()
                    caption=name
                    icon
                    exotic
                    animated
                    missing=Signal::derive(move || owned.lacks(id))
                    note
                    kind=Some(kind)
                    badge
                    palette
                    flash=Signal::derive(move || flashed.get() == Some(id))
                    selected=Signal::derive(move || current.get() == Some(id))
                    on_press=select
                />
            }
        })
        .collect_view();
    let pages = u32::try_from(found.total_pages.max(1)).unwrap_or(u32::MAX);
    let at = u32::try_from(found.page).unwrap_or(1);
    view! {
        <ItemResults
            count=format!("{} items", found.total_items)
            page=at
            pages
            on_page=Callback::new(move |to: u32| {
                stepping.set(None);
                page.set(u64::from(to));
            })
        >
            {nothing} {entries}
        </ItemResults>
    }
}
