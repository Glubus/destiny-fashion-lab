use dfl_types::catalog::{DyePalette, ShaderColor};
use dfl_types::outfit::{DEFAULT_WEAPON, Kind, Label, Slot};
use dfl_types::query::catalog::CatalogQuery;
use glubus_ui::{
    FilterMenu, FilterRow, Flyout, FlyoutAction, Icon, ItemResults, ItemTile, NoteKind, PageNote,
    PaletteGroup, Placeholder, SearchBox, Segmented, Swatch, Swatches, TileSize, Toggle,
};
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use leptos::{
    ev,
    wasm_bindgen::{JsCast, JsValue},
};
use state::{
    api::icon_url,
    outfit::{Editor, PickerTarget},
    owned::Owned,
};

/// A shader's dye colors as its card shows them, part by part of the armor.
fn palette_groups(palette: Option<&DyePalette>) -> Vec<PaletteGroup> {
    palette.map_or_else(Vec::new, |palette| {
        [
            ("Plate", &palette.plate),
            ("Cloth", &palette.cloth),
            ("Suit", &palette.suit),
        ]
        .into_iter()
        .map(|(label, colors)| PaletteGroup {
            label: label.to_owned(),
            colors: colors.clone(),
        })
        .collect()
    })
}

/// Chooses `color` or lets it go: past [`CatalogQuery::MAX_COLORS`] chosen,
/// the first chosen one goes.
pub(super) fn toggle_color(colors: &mut Vec<ShaderColor>, color: ShaderColor) {
    if let Some(at) = colors.iter().position(|chosen| *chosen == color) {
        colors.remove(at);
        return;
    }
    colors.push(color);
    if colors.len() > CatalogQuery::MAX_COLORS {
        colors.remove(0);
    }
}

/// How long the search waits after the last key, in milliseconds.
#[cfg(feature = "hydrate")]
const SEARCH_WAIT_MS: i32 = 200;

/// What `target` holds, when something is picked.
pub(super) fn chosen(editor: Editor, target: PickerTarget) -> Option<u32> {
    match target.slot {
        Some(slot) => {
            let pick = editor.slot(slot).get();
            match target.kind {
                Kind::Ornament => pick.ornament,
                Kind::Shader => pick.shader,
                Kind::Armor | Kind::Weapon => pick.item,
            }
        }
        None => {
            let pick = editor.weapon.get();
            if target.kind == Kind::Shader {
                pick.shader
            } else {
                pick.item
            }
        }
    }
}

/// Puts entry `hash` of a list on `target`, naming it in the editor first,
/// as a press on its tile does.
pub(super) fn wear(editor: Editor, target: PickerTarget, hash: u32, label: &Label) {
    editor.labels.update(|labels| {
        labels.insert(hash, label.clone());
    });
    editor.choose(target, Some(hash));
}

/// What the stage shows when `target` holds nothing: the class's default
/// armor or weapon.
fn fallback(editor: Editor, target: PickerTarget) -> Option<u32> {
    match (target.slot, target.kind) {
        (Some(slot), Kind::Armor) => Some(editor.class.get().default_armor(slot)),
        (None, Kind::Weapon) => Some(DEFAULT_WEAPON),
        _ => None,
    }
}

/// Whether the armor piece of `slot` counts in what the visitor must own:
/// without an ornament it is the look; under one only an exotic piece does,
/// as its ornaments fit it alone, while any legendary piece of the slot
/// wears a legendary ornament.
pub(super) fn piece_counts(editor: Editor, slot: Slot) -> bool {
    let target = |kind| PickerTarget {
        slot: Some(slot),
        kind,
    };
    chosen(editor, target(Kind::Ornament)).is_none()
        || chosen(editor, target(Kind::Armor)).is_some_and(|hash| {
            editor
                .labels
                .with(|labels| labels.get(&hash).is_some_and(|label| label.exotic))
        })
}

/// Name of the item shown for `target`.
pub(super) fn shown_name(editor: Editor, target: PickerTarget) -> String {
    chosen(editor, target)
        .or_else(|| fallback(editor, target))
        .map_or_else(String::new, |hash| editor.label(hash))
}

/// A tile of what `target` holds that opens the picker on it, or on `opens`
/// when given. With `dressed_by`, the tile pictures what that target holds
/// when it holds something (the ornament over a piece). A tile of something
/// the visitor does not own is marked, and stays usable.
#[component]
pub(super) fn PickTile(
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
        let label = hash.and_then(|hash| editor.labels.with(|labels| labels.get(&hash).cloned()));
        let name = match hash {
            Some(_) if default_look => "Default ornament".to_owned(),
            Some(hash) => editor.label(hash),
            None => format!("Add {}", target.kind.label().to_lowercase()),
        };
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
            .find(|hash| owned.lacks(*hash))
            .or(hash);
        let note = sourced
            .and_then(|hash| {
                editor
                    .labels
                    .with(|labels| labels.get(&hash).and_then(|label| label.source.clone()))
            })
            .map(|source| format!("Source: {source}"));
        let palette = hash
            .map(|hash| {
                editor.labels.with(|labels| {
                    palette_groups(labels.get(&hash).and_then(|label| label.palette.as_ref()))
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
                kind=Some(kind_line(target, exotic))
                placeholder=hash.is_none().then_some(Placeholder::Pick)
                on_press=Callback::new(move |()| editor.picker.set(Some(opens)))
            />
        }
    }
}

/// What an item of `target` is, as its card says under its name: "Exotic
/// helmet", "Gauntlets ornament", "Shader".
fn kind_line(target: PickerTarget, exotic: bool) -> String {
    let place = target.slot.map_or("Weapon", Slot::label);
    let what = match target.kind {
        Kind::Shader => Kind::Shader.label().to_owned(),
        Kind::Ornament => format!("{place} ornament"),
        Kind::Armor | Kind::Weapon => place.to_owned(),
    };
    if exotic {
        format!("Exotic {}", what.to_lowercase())
    } else {
        what
    }
}

/// What the flyout's title says: "Helmet ornament", "Weapon".
fn picker_title(target: PickerTarget) -> String {
    let place = target.slot.map_or("Weapon", Slot::label);
    if target.kind == Kind::Weapon {
        place.to_owned()
    } else {
        format!("{place} {}", target.kind.label().to_lowercase())
    }
}

/// The entry an arrow key steps to among `len` entries: with nothing chosen,
/// the first going forward and the last going back; at either end it stays.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn step(len: usize, at: Option<usize>, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let Some(at) = at else {
        return Some(if forward { 0 } else { len - 1 });
    };
    let at = at.min(len - 1);
    Some(if forward {
        (at + 1).min(len - 1)
    } else {
        at.saturating_sub(1)
    })
}

/// Where an arrow step lands: its place among the entries of the whole find,
/// the page and the place the grid shows it on, and its hash and name when
/// that page is already read.
#[cfg(feature = "hydrate")]
struct Landing {
    at: Option<usize>,
    to: usize,
    page: u64,
    place: usize,
    entry: Option<(u32, Label)>,
}

/// Which way an arrow key steps: `None` for any other key, a held modifier,
/// a press already handled and a visitor typing in a field.
#[cfg(feature = "hydrate")]
fn arrow(event: &ev::KeyboardEvent) -> Option<bool> {
    let forward = match event.key().as_str() {
        "ArrowRight" | "ArrowDown" => true,
        "ArrowLeft" | "ArrowUp" => false,
        _ => return None,
    };
    let held = event.ctrl_key() || event.alt_key() || event.meta_key() || event.shift_key();
    (!held && !event.default_prevented() && !typing()).then_some(forward)
}

/// Whether focus is in something that keeps the arrows for its caret: an
/// input, a textarea, a select or an editable element.
#[cfg(feature = "hydrate")]
fn typing() -> bool {
    let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
    else {
        return false;
    };
    matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
        || element
            .closest("[contenteditable]:not([contenteditable=\"false\"])")
            .ok()
            .flatten()
            .is_some()
}

/// Scrolls the grid's chosen tile into view once it is drawn: a step may
/// land past the edge of the list.
#[cfg(feature = "hydrate")]
fn reveal_chosen() {
    glubus_ui::after(0, || {
        let Some(tile) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector(".gu-item-results .gu-tile.sel")
                    .ok()
                    .flatten()
            })
        else {
            return;
        };
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &options,
            &JsValue::from_str("block"),
            &JsValue::from_str("nearest"),
        );
        let _ = js_sys::Reflect::set(
            &options,
            &JsValue::from_str("behavior"),
            &JsValue::from_str("smooth"),
        );
        if let Ok(scroll) = js_sys::Reflect::get(&tile, &JsValue::from_str("scrollIntoView"))
            && let Some(scroll) = scroll.dyn_ref::<js_sys::Function>()
        {
            let _ = scroll.call1(&tile, &options);
        }
    });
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
    // The search waits for a pause in the typing.
    let typing = RwSignal::new(None::<i32>);
    let page = RwSignal::new(1u64);
    // A step onto a page the grid has not read yet: where its entry sits.
    let stepping = RwSignal::new(None::<(u64, usize)>);
    // The last page read. Kept while the next is read, but not across a change
    // of tab or filter: its tiles would be of the wrong kind.
    let last = RwSignal::new(None::<dfl_types::catalog::CatalogPage>);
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
        narrowing.track();
        with_effect.track();
        colors.track();
        page.set(1);
        stepping.set(None);
        last.set(None);
    });
    // "Owned only" is offered while the account can say what it owns.
    let can_own = move || owned.ready() && !refused.get();
    let has_filters = move || can_own() || on_shaders.get();
    let active = Signal::derive(move || {
        let shaders = on_shaders.get();
        usize::from(can_own() && only_owned.get())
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
            kind: target.get().kind,
            class: editor.class.get(),
            slot,
            text: text.get(),
            page: page.get(),
            owned: narrowing.get(),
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
    let flashed = RwSignal::new(None::<u32>);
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

    // The arrow keys step through the list as a press on a tile does. A step
    // onto another page waits for the grid to read that page, then takes the
    // entry there.
    #[cfg(feature = "hydrate")]
    {
        let listener = window_event_listener(ev::keydown, move |event| {
            let Some(forward) = arrow(&event) else {
                return;
            };
            if stepping.get_untracked().is_some() {
                return;
            }
            let target = target.get_untracked();
            let chosen = chosen(editor, target);
            let shown = page.get_untracked();
            let size = usize::try_from(CatalogQuery::PAGE_SIZE).unwrap_or(1);
            let landing = results
                .map(|found| {
                    let found = found.as_ref().ok()?;
                    // The grid shows the page before while it reads another.
                    if found.page != shown {
                        return None;
                    }
                    let total = usize::try_from(found.total_items).ok()?;
                    let at = chosen.and_then(|hash| {
                        let place = found.items.iter().position(|entry| entry.hash == hash)?;
                        usize::try_from(found.page.saturating_sub(1))
                            .ok()?
                            .checked_mul(size)?
                            .checked_add(place)
                    });
                    let to = step(total, at, forward)?;
                    let on = u64::try_from(to / size + 1).unwrap_or(u64::MAX);
                    let place = to % size;
                    let entry = (on == found.page)
                        .then(|| {
                            found
                                .items
                                .get(place)
                                .map(|entry| (entry.hash, entry.label()))
                        })
                        .flatten();
                    Some(Landing {
                        at,
                        to,
                        page: on,
                        place,
                        entry,
                    })
                })
                .flatten();
            let Some(Landing {
                at,
                to,
                page: on,
                place,
                entry,
            }) = landing
            else {
                return;
            };
            event.prevent_default();
            if at == Some(to) {
                // The end of the list: the choice stays where it is.
                return;
            }
            if let Some((hash, label)) = entry {
                wear(editor, target, hash, &label);
                reveal_chosen();
                return;
            }
            page.set(on);
            stepping.set(Some((on, place)));
        });
        on_cleanup(move || listener.remove());
        // The entry of the page just read: the last step's.
        Effect::new(move |_| {
            let Some((on, place)) = stepping.get() else {
                return;
            };
            let arrived = results
                .map(|found| match found {
                    Ok(found) if found.page == on => Some(
                        found
                            .items
                            .get(place)
                            .map(|entry| (entry.hash, entry.label())),
                    ),
                    Ok(_) => None,
                    // The read failed: the arrows are free again.
                    Err(_) => Some(None),
                })
                .flatten();
            let Some(entry) = arrived else {
                return;
            };
            stepping.set(None);
            if let Some((hash, label)) = entry {
                wear(editor, target.get_untracked(), hash, &label);
                reveal_chosen();
            }
        });
    }

    // The page shown stays on screen while the next one is read, instead of
    // the list emptying and refilling at each arrow or page step.
    Effect::new(move |_| {
        if let Some(Ok(found)) = results.get() {
            last.set(Some(found));
        }
    });
    // `last` is read untracked: it follows `results`, and the grid is built
    // once per page read.
    let list = move || {
        results.get().or_else(|| last.get_untracked().map(Ok)).map(|result| match result {
            Err(error) => view! { <PageNote kind=NoteKind::Alert>{error}</PageNote> }.into_any(),
            Ok(found) => {
                let pick = move |hash: Option<u32>| {
                    Callback::new(move |()| {
                        editor.choose(target.get_untracked(), hash);
                        stepping.set(None);
                    })
                };
                let kind = target.get_untracked().kind;
                // No ornament is the piece's own look: the game's "Default
                // ornament".
                let caption = if kind == Kind::Ornament
                    || fallback(editor, PickerTarget { slot, kind }).is_some()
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
                        let hash = entry.hash;
                        let label = entry.label();
                        let icon = entry.icon.as_deref().map(icon_url);
                        let exotic = entry.exotic;
                        let animated = entry.animated;
                        let kind = kind_line(target.get_untracked(), exotic);
                        let note = entry
                            .source
                            .as_ref()
                            .map(|source| format!("Source: {source}"));
                        let name = entry.name;
                        let palette = palette_groups(entry.palette.as_ref());
                        let select = Callback::new(move |()| {
                            wear(editor, target.get_untracked(), hash, &label);
                            stepping.set(None);
                        });
                        move || {
                            view! {
                                <ItemTile
                                    name=name.clone()
                                    caption=name.clone()
                                    icon=icon.clone()
                                    exotic
                                    animated
                                    missing=owned.lacks(hash)
                                    note=note.clone()
                                    kind=Some(kind.clone())
                                    palette=palette.clone()
                                    flash=Signal::derive(move || flashed.get() == Some(hash))
                                    selected=Signal::derive(move || current.get() == Some(hash))
                                    on_press=select
                                />
                            }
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
                .into_any()
            }
        })
    };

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
            <SearchBox
                action=""
                placeholder="Search"
                value=""
                stacked=true
                on_input=Callback::new(move |value: String| {
                    let search = move || {
                        typing.try_set(None);
                        text.try_set(value);
                        page.try_set(1);
                        stepping.try_set(None);
                    };
                    #[cfg(feature = "hydrate")]
                    {
                        if let Some(waiting) = typing.get_untracked() {
                            glubus_ui::clear_timer(waiting);
                        }
                        typing.set(Some(glubus_ui::after(SEARCH_WAIT_MS, search)));
                    }
                    #[cfg(not(feature = "hydrate"))]
                    search();
                })
                trailing=move || {
                    move || {
                        has_filters()
                            .then(|| {
                                view! {
                                    <FilterMenu active on_clear=clear>
                                        <FilterRow>
                                            {can_own()
                                                .then(|| {
                                                    view! {
                                                        <Toggle
                                                            label="Owned only"
                                                            on=only_owned
                                                            on_toggle=Callback::new(move |()| only_owned.update(|on| *on = !*on))
                                                        />
                                                    }
                                                })}
                                            {on_shaders
                                                .get()
                                                .then(|| {
                                                    view! {
                                                        <Toggle
                                                            label="With effect"
                                                            icon=Icon::Sparkles
                                                            on=with_effect
                                                            on_toggle=Callback::new(move |()| with_effect.update(|on| *on = !*on))
                                                        />
                                                    }
                                                })}
                                        </FilterRow>
                                        {on_shaders
                                            .get()
                                            .then(|| {
                                                view! {
                                                    <Swatches
                                                        label="Colors"
                                                        hint="up to 2"
                                                        options=ShaderColor::ALL
                                                            .map(|family| Swatch {
                                                                label: family.label().to_owned(),
                                                                color: family.swatch().to_owned(),
                                                            })
                                                            .to_vec()
                                                        selected=Signal::derive(move || {
                                                            colors.with(|colors| {
                                                                colors
                                                                    .iter()
                                                                    .filter_map(|picked| ShaderColor::ALL.iter().position(|c| c == picked))
                                                                    .collect::<Vec<_>>()
                                                            })
                                                        })
                                                        on_toggle=Callback::new(move |index: usize| {
                                                            if let Some(color) = ShaderColor::ALL.get(index).copied() {
                                                                colors.update(|colors| toggle_color(colors, color));
                                                            }
                                                        })
                                                    />
                                                }
                                            })}
                                    </FilterMenu>
                                }
                            })
                    }
                }
            />
            <Transition fallback=|| view! { <PageNote kind=NoteKind::Small>"Loading…"</PageNote> }>{list}</Transition>
        </Flyout>
    }
}

#[cfg(test)]
mod tests {
    use super::{ShaderColor, step, toggle_color};

    #[test]
    fn an_empty_list_has_no_entry_to_step_to() {
        assert_eq!(step(0, None, true), None);
        assert_eq!(step(0, Some(0), false), None);
    }

    #[test]
    fn with_nothing_chosen_the_ends_are_taken() {
        assert_eq!(step(3, None, true), Some(0));
        assert_eq!(step(3, None, false), Some(2));
    }

    #[test]
    fn a_step_moves_one_entry_each_way() {
        assert_eq!(step(3, Some(1), true), Some(2));
        assert_eq!(step(3, Some(1), false), Some(0));
        assert_eq!(step(1, Some(0), true), Some(0));
    }

    #[test]
    fn the_ends_hold_the_choice() {
        assert_eq!(step(3, Some(2), true), Some(2));
        assert_eq!(step(3, Some(0), false), Some(0));
        // A place left over from a longer list stays inside it.
        assert_eq!(step(3, Some(9), true), Some(2));
    }

    #[test]
    fn a_third_color_lets_the_first_go() {
        let mut colors = Vec::new();
        for color in [ShaderColor::Red, ShaderColor::Black, ShaderColor::Blue] {
            toggle_color(&mut colors, color);
        }
        assert_eq!(colors, [ShaderColor::Black, ShaderColor::Blue]);
    }

    #[test]
    fn a_chosen_color_pressed_again_goes() {
        let mut colors = vec![ShaderColor::Red, ShaderColor::Black];
        toggle_color(&mut colors, ShaderColor::Red);
        assert_eq!(colors, [ShaderColor::Black]);
    }
}
