//! The random look's settings, under a button beside its dice.

use super::settings::{Chosen, Settings, Shared, Spread};
use dfl_types::catalog::ShaderColor;
#[cfg(feature = "hydrate")]
use dfl_types::{outfit::Kind, query::catalog::CatalogQuery};
use glubus_ui::{
    ActionButton, Dropdown, FilterRow, Icon, IconAction, ItemTile, NoteKind, PageNote, SearchBox,
    Segmented, Swatch, Swatches, TileSize, Toggle,
};
use leptos::prelude::*;
use state::{api::icon_url, outfit::Editor, owned::Owned};

/// How many shaders a search in the panel shows.
const SHOWN: usize = 18;

/// A small tile of `shader` that `on_press` takes in or out of the chosen.
fn shader_tile(shader: Chosen, selected: Signal<bool>, on_press: Callback<()>) -> impl IntoView {
    view! {
        <ItemTile
            name=shader.label.name.clone()
            icon=shader.label.icon.as_deref().map(icon_url)
            size=TileSize::Mini
            animated=shader.label.animated
            selected
            on_press
        />
    }
}

/// The settings button and its panel: what the dice draws, how many
/// shaders and how their colors go together, and the shaders it draws
/// among. The locks are on the armor cards.
#[component]
pub(in crate::editor) fn RandomSettings(
    editor: Editor,
    settings: RwSignal<Settings>,
    open: RwSignal<bool>,
) -> impl IntoView {
    let owned = use_context::<Owned>();
    let can_own = move || owned.is_some_and(|owned| owned.ready());
    let flag = move |read: fn(&Settings) -> bool| Signal::derive(move || settings.with(read));
    let flip = move |write: fn(&mut Settings)| Callback::new(move |()| settings.update(write));
    let text = RwSignal::new(String::new());

    #[cfg(feature = "hydrate")]
    let found = LocalResource::new(move || {
        // Read while the panel is open, not with the page.
        let shown = open.get();
        let query = CatalogQuery {
            game: dfl_types::game::Game::Destiny2,
            kind: Kind::Shader,
            class: editor.class.get(),
            slot: None,
            text: text.get(),
            page: 1,
            owned: false,
            effect: false,
            colors: Vec::new(),
            exotic: None,
        };
        async move {
            if !shown {
                return (Vec::new(), 0);
            }
            server_fns::catalog(query)
                .await
                .map(|page| (page.items, page.total_items))
                .unwrap_or_default()
        }
    });
    // Nothing to search on the server, and no `LocalResource` there.
    #[cfg(not(feature = "hydrate"))]
    let found = {
        let _ = editor;
        Signal::stored(None::<(Vec<dfl_types::catalog::CatalogEntry>, u64)>)
    };
    let toggle = move |shader: Chosen| {
        Callback::new(move |()| settings.update(|s| s.toggle_chosen(shader.clone())))
    };
    // Built once per search: a press only flips the tile's mark.
    let results = move || {
        found
            .get()
            .unwrap_or_default()
            .0
            .into_iter()
            .take(SHOWN)
            .map(|entry| {
                let shader = Chosen {
                    hash: entry.hash,
                    label: entry.label(),
                    colors: entry.colors,
                };
                let hash = shader.hash;
                let selected = Signal::derive(move || {
                    settings.with(|s| s.chosen.iter().any(|chosen| chosen.hash == hash))
                });
                shader_tile(shader.clone(), selected, toggle(shader))
            })
            .collect_view()
    };
    // The shaders the search found beyond the tiles shown.
    let more = move || {
        let (items, total) = found.get().unwrap_or_default();
        let hidden = total.saturating_sub(items.len().min(SHOWN) as u64);
        (hidden > 0).then(|| {
            view! {
                <PageNote kind=NoteKind::Small>{format!("+{hidden} more: type to narrow the search.")}</PageNote>
            }
        })
    };
    // Rebuilt when the chosen shaders change, not at every other setting.
    let chosen_list = Memo::new(move |_| settings.with(|s| s.chosen.clone()));
    let chosen = move || {
        chosen_list
            .get()
            .into_iter()
            .map(|shader| shader_tile(shader.clone(), true.into(), toggle(shader)))
            .collect_view()
    };

    view! {
        <Dropdown
            open
            leftward=true
            wide=true
            scroll=true
            trigger=move || {
                view! {
                    <IconAction
                        label="Random look settings"
                        which=Icon::SlidersHorizontal
                        on_press=Callback::new(move |()| open.update(|open| *open = !*open))
                    />
                }
            }
        >
            <PageNote kind=NoteKind::Small>
                "What the dice draws. The padlocks on the armor cards keep a slot, its ornament or its shader."
            </PageNote>
            <FilterRow>
                <Toggle label="Ornaments" on=flag(|s| s.ornaments) on_toggle=flip(|s| s.ornaments = !s.ornaments)/>
                <Toggle label="Shaders" on=flag(|s| s.shaders) on_toggle=flip(|s| s.shaders = !s.shaders)/>
                {move || {
                    can_own()
                        .then(|| {
                            view! {
                                <Toggle label="Owned only" on=flag(|s| s.owned) on_toggle=flip(|s| s.owned = !s.owned)/>
                            }
                        })
                }}
            </FilterRow>
            <PageNote kind=NoteKind::Small>"Different shaders in a look"</PageNote>
            <Segmented
                label="Different shaders in a look"
                options=Spread::ALL.map(|spread| spread.label().to_owned()).to_vec()
                selected=Signal::derive(move || {
                    let spread = settings.with(|s| s.spread);
                    Spread::ALL.iter().position(|known| *known == spread).unwrap_or(0)
                })
                on_select=Callback::new(move |index: usize| {
                    if let Some(spread) = Spread::ALL.get(index).copied() {
                        settings.update(|s| s.spread = spread);
                    }
                })
            />
            <PageNote kind=NoteKind::Small>
                "Colors in common with the first shader (or a locked one)"
            </PageNote>
            <Segmented
                label="Colors in common"
                options=Shared::ALL.map(|shared| shared.label().to_owned()).to_vec()
                selected=Signal::derive(move || {
                    let shared = settings.with(|s| s.shared);
                    Shared::ALL.iter().position(|known| *known == shared).unwrap_or(0)
                })
                on_select=Callback::new(move |index: usize| {
                    if let Some(shared) = Shared::ALL.get(index).copied() {
                        settings.update(|s| s.shared = shared);
                    }
                })
            />
            <FilterRow>
                <Toggle
                    label="With effect"
                    icon=Icon::Sparkles
                    on=flag(|s| s.effect)
                    on_toggle=flip(|s| s.effect = !s.effect)
                />
            </FilterRow>
            <Swatches
                label="Every shader has"
                hint="up to 2"
                options=ShaderColor::ALL
                    .map(|family| Swatch {
                        label: family.label().to_owned(),
                        color: family.swatch().to_owned(),
                    })
                    .to_vec()
                selected=Signal::derive(move || {
                    settings.with(|s| {
                        s.colors
                            .iter()
                            .filter_map(|picked| ShaderColor::ALL.iter().position(|c| c == picked))
                            .collect::<Vec<_>>()
                    })
                })
                on_toggle=Callback::new(move |index: usize| {
                    if let Some(color) = ShaderColor::ALL.get(index).copied() {
                        settings.update(|s| crate::editor::picker::search::colors::toggle_color(&mut s.colors, color));
                    }
                })
            />
            <PageNote kind=NoteKind::Small>
                {move || {
                    let count = settings.with(|s| s.chosen.len());
                    if count == 0 {
                        "Only these shaders: none chosen, the dice draws among all of them.".to_owned()
                    } else {
                        format!("Only these shaders ({count}): press one to take it out.")
                    }
                }}
            </PageNote>
            <div class="gu-drop-tiles">{chosen}</div>
            <SearchBox
                action=""
                placeholder="Search shaders to add"
                value=""
                stacked=true
                on_input=crate::editor::picker::search::debounce::after_typing(move |value| text.set(value))
            />
            // Its own boundary: a read of `found` under the editor page's
            // `Suspense` swaps the whole editor for "Loading…" at every
            // search, the panel's opening included.
            <Transition fallback=|| ()>
                <div class="gu-drop-tiles">{results}</div>
                {more}
            </Transition>
            <FilterRow>
                {move || {
                    settings
                        .with(Settings::any_kept)
                        .then(|| {
                            view! {
                                <ActionButton on_press=flip(Settings::keep_nothing)>"Unlock every slot"</ActionButton>
                            }
                        })
                }}
                <ActionButton on_press=Callback::new(move |()| {
                    settings.update(|s| *s = Settings { keep_ornament: s.keep_ornament, keep_shader: s.keep_shader, ..Settings::default() });
                })>"Reset settings"</ActionButton>
            </FilterRow>
        </Dropdown>
    }
}
