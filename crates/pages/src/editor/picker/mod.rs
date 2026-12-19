//! The item picker: a catalog search for one slot, as a flyout over the
//! stage.

mod grid;
pub(super) mod search;
pub(super) mod tile;

use self::{
    grid::{PickerResults, arrows::Stepping},
    search::{debounce::after_typing, filters::PickerFilters},
    tile::{PickTile, chosen, fallback},
};
use dfl_types::catalog::ShaderColor;
use dfl_types::game::{Game, ItemId};
use dfl_types::outfit::{Kind, Slot};
use dfl_types::query::catalog::CatalogQuery;
use glubus_ui::{Flyout, FlyoutAction, Icon, NoteKind, PageNote, SearchBox, Segmented, TileSize};
use leptos::prelude::*;
use state::{
    outfit::{Editor, PickerTarget},
    owned::Owned,
};

/// What the flyout's title says: "Helmet ornament", "Weapon".
fn picker_title(target: PickerTarget) -> String {
    let place = target.slot.map_or("Weapon", Slot::label);
    if target.kind == Kind::Weapon {
        place.to_owned()
    } else {
        format!("{place} {}", target.kind.label().to_lowercase())
    }
}

/// Catalog search for one slot (`None`: the weapon), as a flyout over the
/// stage; its tabs switch the kind and keep the slot.
#[component]
pub(super) fn Picker(editor: Editor, place: Option<Slot>) -> impl IntoView {
    let slot = place;
    let kinds: &'static [Kind] = if slot.is_some() {
        &[Kind::Armor, Kind::Ornament, Kind::Shader]
    } else {
        &[Kind::Weapon, Kind::Shader]
    };
    let first = PickerTarget {
        slot,
        kind: kinds[0],
    };
    // Stays on the last target while the flyout closes.
    let target = Memo::new(move |previous: Option<&PickerTarget>| {
        editor.picker.get().or(previous.copied()).unwrap_or(first)
    });
    let text = RwSignal::new(String::new());
    let page = RwSignal::new(1u64);
    // The game whose armor the list shows, as the D2/D1 switch sets it. A
    // slot's ornaments and shaders are its piece's game's, the weapon
    // Destiny 2's: the switch is for the armor alone.
    let browsed = RwSignal::new(Game::Destiny2);
    let game = Memo::new(move |_| {
        editor
            .locked_game(target.get())
            .unwrap_or_else(|| browsed.get())
    });
    // The armor list opens on the game of the piece the slot wears.
    Effect::new(move |_| {
        let target = target.get();
        if let (Some(slot), Kind::Armor) = (target.slot, target.kind) {
            let worn = editor.slot(slot).with_untracked(|pick| {
                if pick.item.is_some() {
                    pick.game
                } else {
                    Game::Destiny2
                }
            });
            browsed.set(worn);
        }
    });
    let on_armor = Memo::new(move |_| slot.is_some() && target.get().kind == Kind::Armor);
    // Destiny 1 armor has no ornaments: the tab says so instead of listing.
    let no_ornaments =
        Memo::new(move |_| target.get().kind == Kind::Ornament && game.get() == Game::Destiny1);
    // A step onto a page the grid has not read yet: where its entry sits.
    let stepping: Stepping = RwSignal::new(None);
    let owned: Owned = expect_context();
    let only_owned = RwSignal::new(false);
    // "Owned only" asks the server for what the account owns. If it cannot
    // say (signed out, Bungie down), the list goes back to everything and the
    // toggle goes away.
    let refused = RwSignal::new(false);
    let narrowing = Memo::new(move |_| only_owned.get() && owned.ready() && !refused.get());
    // The shader tab's filters: shaders with an effect in game, and the
    // color families they have (all of them).
    let with_effect = RwSignal::new(false);
    let colors = RwSignal::new(Vec::<ShaderColor>::new());
    let on_shaders = Memo::new(move |_| target.get().kind == Kind::Shader);
    Effect::new(move |_| {
        target.track();
        game.track();
        narrowing.track();
        with_effect.track();
        colors.track();
        page.set(1);
        stepping.set(None);
    });
    // "Owned only" is offered while the account can say what it owns: of
    // Destiny 2 items only, Bungie tells nothing of Destiny 1.
    let can_own =
        Signal::derive(move || owned.ready() && !refused.get() && game.get() == Game::Destiny2);
    let active = Signal::derive(move || {
        let shaders = on_shaders.get();
        usize::from(can_own.get() && only_owned.get())
            + usize::from(shaders && with_effect.get())
            + if shaders { colors.with(Vec::len) } else { 0 }
    });
    let clear = Callback::new(move |()| {
        only_owned.set(false);
        with_effect.set(false);
        colors.set(Vec::new());
    });
    let query = move || {
        let shaders = on_shaders.get();
        CatalogQuery {
            game: game.get(),
            kind: target.get().kind,
            class: editor.class.get(),
            slot,
            text: text.get(),
            page: page.get(),
            owned: narrowing.get() && game.get() == Game::Destiny2,
            effect: shaders && with_effect.get(),
            colors: if shaders { colors.get() } else { Vec::new() },
            exotic: None,
        }
    };
    let close = Callback::new(move |()| editor.picker.set(None));
    let current = Memo::new(move |_| chosen(editor, target.get()));
    // The dice: one of what the search finds, its filters held. It rests a
    // moment after each draw; the list stays on its page, where the drawn
    // entry flashes if it is there.
    let rolling = RwSignal::new(false);
    let flashed = RwSignal::new(None::<ItemId>);
    let random = FlyoutAction {
        label: "Pick at random".to_owned(),
        icon: Icon::Dice,
        busy: rolling.into(),
        on_press: Callback::new(move |()| {
            let started = super::random::start_rolling(rolling);
            #[cfg(feature = "hydrate")]
            if started {
                super::random::pick_random(
                    editor,
                    target.get_untracked(),
                    CatalogQuery { page: 1, ..query() },
                    move |hash| {
                        flashed.set(Some(hash));
                        glubus_ui::after(super::random::REROLL_MS * 2, move || {
                            flashed.update(|shown| {
                                if *shown == Some(hash) {
                                    *shown = None;
                                }
                            });
                        });
                    },
                );
            }
            #[cfg(not(feature = "hydrate"))]
            let _ = started;
        }),
    };

    #[cfg(feature = "hydrate")]
    let results = LocalResource::new(move || {
        let query = query();
        async move {
            match server_fns::catalog(query.clone()).await {
                Err(error) if query.owned && error.refuses_owned_filter() => {
                    refused.set(true);
                    server_fns::catalog(CatalogQuery {
                        owned: false,
                        ..query
                    })
                    .await
                }
                other => other,
            }
            .map_err(|error| state::text::explain(&error, state::text::Action::Catalog))
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let results = {
        let _ = (query, refused);
        LocalResource::new(|| async {
            Err::<dfl_types::catalog::CatalogPage, String>(String::new())
        })
    };

    #[cfg(feature = "hydrate")]
    grid::arrows::keys::listen(editor, target, page, stepping, results);

    // The resource keeps the page shown while it reads the next one, so the
    // grid is built once per page read.
    let list = move || {
        if no_ornaments.get() {
            return Some(
                view! {
                    <PageNote kind=NoteKind::Small>
                        "Destiny 1 armor takes no ornament."
                    </PageNote>
                }
                .into_any(),
            );
        }
        results.get().map(|result| match result {
            Err(error) => view! { <PageNote kind=NoteKind::Alert>{error}</PageNote> }.into_any(),
            Ok(found) => view! {
                <PickerResults editor target place=slot current flashed stepping page found/>
            }
            .into_any(),
        })
    };
    // Why a Destiny 1 piece's shader list holds Destiny 1 shaders only.
    let locked_note = move || {
        (target.get().kind == Kind::Shader && slot.is_some() && game.get() == Game::Destiny1)
            .then(|| {
                view! {
                    <PageNote kind=NoteKind::Small>
                        "Destiny 1 armor takes Destiny 1 shaders: those of Destiny 2 do not render right on it."
                    </PageNote>
                }
            })
    };
    let games = Game::ALL
        .iter()
        .map(|game| game.short().to_owned())
        .collect::<Vec<_>>();

    let tab_names = kinds
        .iter()
        .map(|kind| kind.label().to_owned())
        .collect::<Vec<_>>();
    view! {
        <Flyout
            title=Signal::derive(move || picker_title(target.get()))
            subtitle=Signal::derive(move || {
                let target = target.get();
                chosen(editor, target)
                    .or_else(|| fallback(editor, target))
                    .map(|hash| format!("Equipped: {}", editor.label(hash)))
            })
            lead=move || {
                move || view! { <PickTile editor target=target.get() size=TileSize::Small/> }
            }
            action=Some(random)
            right=slot.is_none()
            inset_top=58
            sheet=true
            on_close=close
        >
            <Segmented
                label="Kind"
                underline=true
                options=tab_names
                selected=Signal::derive(move || {
                    kinds.iter().position(|kind| *kind == target.get().kind).unwrap_or(0)
                })
                on_select=Callback::new(move |index: usize| {
                    if let Some(kind) = kinds.get(index) {
                        editor.picker.set(Some(PickerTarget { slot, kind: *kind }));
                    }
                })
            />
            <Show when=move || on_armor.get()>
                <Segmented
                    label="Game"
                    options=games.clone()
                    selected=Signal::derive(move || {
                        Game::ALL.iter().position(|game| *game == browsed.get()).unwrap_or(0)
                    })
                    on_select=Callback::new(move |index: usize| {
                        if let Some(game) = Game::ALL.get(index) {
                            browsed.set(*game);
                        }
                    })
                />
            </Show>
            {locked_note}
            <SearchBox
                action=""
                placeholder="Search"
                value=""
                stacked=true
                on_input=after_typing(move |value| {
                    text.set(value);
                    page.set(1);
                    stepping.set(None);
                })
                trailing=move || {
                    view! {
                        <PickerFilters can_own on_shaders only_owned with_effect colors active on_clear=clear/>
                    }
                }
            />
            <Transition fallback=|| view! { <PageNote kind=NoteKind::Small>"Loading…"</PageNote> }>{list}</Transition>
        </Flyout>
    }
}
