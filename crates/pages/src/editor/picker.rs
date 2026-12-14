use dfl_types::outfit::{DEFAULT_WEAPON, Kind, Slot};
use dfl_types::query::catalog::CatalogQuery;
use glubus_ui::{
    Flyout, ItemResults, ItemTile, NoteKind, PageNote, Placeholder, SearchBox, Segmented, SlotNote,
    TileSize, Toggle,
};
use leptos::prelude::*;
use state::{
    api::icon_url,
    outfit::{Editor, PickerTarget},
    owned::{self, Owned},
};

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
        view! {
            <ItemTile
                name
                icon
                size
                exotic
                animated
                selected
                missing
                note
                placeholder=hash.is_none().then_some(Placeholder::Pick)
                on_press=Callback::new(move |()| editor.picker.set(Some(opens)))
            />
        }
    }
}

/// The "Get it" lines of a card holding what `targets` choose: one per
/// chosen thing the visitor does not own and whose source is known.
pub(super) fn get_it(editor: Editor, owned: Owned, targets: &[PickerTarget]) -> Vec<owned::GetIt> {
    let hashes: Vec<u32> = targets
        .iter()
        .filter_map(|target| chosen(editor, *target))
        .collect();
    let owned = owned.hashes();
    editor.labels.with(|labels| {
        owned::get_it(
            hashes.iter().map(|hash| (*hash, labels.get(hash))),
            owned.as_deref(),
        )
    })
}

/// The muted "Get it" lines under a card's lines.
pub(super) fn get_it_view(lines: Vec<owned::GetIt>) -> impl IntoView {
    lines
        .into_iter()
        .map(|line| view! { <SlotNote text=line.text title=line.title/> })
        .collect_view()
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
    let owned: Owned = expect_context();
    let only_owned = RwSignal::new(false);
    // "Owned only" asks the server for what the account owns. If it cannot
    // say (signed out, Bungie down), the list goes back to everything and the
    // toggle goes away.
    let refused = RwSignal::new(false);
    let narrowing = Memo::new(move |_| only_owned.get() && owned.ready() && !refused.get());
    Effect::new(move |_| {
        target.track();
        narrowing.track();
        page.set(1);
    });
    let query = move || CatalogQuery {
        kind: target.get().kind,
        class: editor.class.get(),
        slot,
        text: text.get(),
        page: page.get(),
        owned: narrowing.get(),
    };
    let close = Callback::new(move |()| editor.picker.set(None));
    let current = Memo::new(move |_| chosen(editor, target.get()));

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

    let list = move || {
        results.get().map(|result| match result {
            Err(error) => view! { <PageNote kind=NoteKind::Alert>{error}</PageNote> }.into_any(),
            Ok(found) => {
                let pick = move |hash: Option<u32>| {
                    Callback::new(move |()| editor.choose(target.get_untracked(), hash))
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
                            selected=current.get().is_none()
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
                        let note = entry
                            .source
                            .as_ref()
                            .map(|source| format!("Source: {source}"));
                        let name = entry.name;
                        let select = Callback::new(move |()| {
                            editor.labels.update(|labels| {
                                labels.insert(hash, label.clone());
                            });
                            editor.choose(target.get_untracked(), Some(hash));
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
                                    selected=current.get() == Some(hash)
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
                        on_page=Callback::new(move |to: u32| page.set(u64::from(to)))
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
                    text.set(value);
                    page.set(1);
                })
            />
            {move || {
                (owned.ready() && !refused.get())
                    .then(|| {
                        view! {
                            <Toggle
                                label="Owned only"
                                on=only_owned
                                on_toggle=Callback::new(move |()| only_owned.update(|on| *on = !*on))
                            />
                        }
                    })
            }}
            <Transition fallback=|| view! { <PageNote kind=NoteKind::Small>"Loading…"</PageNote> }>{list}</Transition>
        </Flyout>
    }
}
