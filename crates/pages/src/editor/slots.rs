use super::index_of;
use super::picker::tile::{PickTile, chosen, shown_name};
use super::random::{Settings, WEAPON, place};
use dfl_types::game::Game;
use dfl_types::outfit::{Body, Class, Kind, Slot};
use glubus_ui::{
    ActionButton, ActionKind, Dropdown, LinkField, NoteKind, PageNote, Segmented, SlotCard,
    SlotLine, SlotLock, TileSize,
};
use leptos::prelude::*;
use state::outfit::{Editor, PickerTarget};

/// One armor slot: the piece, its ornament and its shader. The big tile and
/// the name show what the guardian wears: the ornament when there is one,
/// though the tile still changes the piece; the line under them then names
/// the piece. Without an ornament the piece wears its own look ("Default").
#[component]
pub(super) fn ArmorCard(editor: Editor, place: Slot, random: RwSignal<Settings>) -> impl IntoView {
    let slot = place;
    let at = self::place(Some(slot));
    let slot_kept = Signal::derive(move || random.with(|s| s.slot_kept(at)));
    let ornament_kept = Signal::derive(move || random.with(|s| s.keep_ornament[at]));
    let shader_kept = Signal::derive(move || random.with(|s| s.keep_shader[at]));
    let target = |kind| PickerTarget {
        slot: Some(slot),
        kind,
    };
    let armor = target(Kind::Armor);
    let ornament = target(Kind::Ornament);
    let shader = target(Kind::Shader);
    let dressed = Memo::new(move |_| chosen(editor, ornament).is_some());
    let name =
        Signal::derive(move || shown_name(editor, if dressed.get() { ornament } else { armor }));
    let active = Signal::derive(move || {
        editor
            .picker
            .get()
            .is_some_and(|target| target.slot == Some(slot))
    });
    let line =
        move |target| Signal::derive(move || chosen(editor, target).map(|hash| editor.label(hash)));
    let piece_line = Signal::derive(move || Some(shown_name(editor, armor)));
    let default_line = Signal::derive(|| Some("Default".to_owned()));
    view! {
        <SlotCard
            label=slot.label()
            name
            active
            fill=true
            corner=move || {
                view! {
                    <SlotLock
                        label=format!("Keep the {} on random looks", slot.label().to_lowercase())
                        on=slot_kept
                        on_toggle=Callback::new(move |()| random.update(|s| s.toggle_slot(at)))
                    />
                }
            }
            main=move || {
                // The look is what matters: the big tile opens the ornaments.
                view! { <PickTile editor target=armor dressed_by=ornament opens=ornament size=TileSize::Big/> }
            }
            minis=move || {
                view! {
                    <PickTile editor target=ornament size=TileSize::Mini/>
                    <PickTile editor target=shader size=TileSize::Mini/>
                }
            }
            lines=move || {
                let ornament_lock = move || {
                    view! {
                        <SlotLock
                            label="Keep the ornament on random looks"
                            on=ornament_kept
                            on_toggle=Callback::new(move |()| random.update(|s| s.keep_ornament[at] = !s.keep_ornament[at]))
                        />
                    }
                };
                view! {
                    {move || {
                        if dressed.get() {
                            view! { <SlotLine label="Armor" value=piece_line lock=ornament_lock/> }
                                .into_any()
                        } else {
                            view! { <SlotLine label="Ornament" value=default_line lock=ornament_lock/> }
                                .into_any()
                        }
                    }}
                    <SlotLine
                        label="Shader"
                        value=line(shader)
                        lock=move || {
                            view! {
                                <SlotLock
                                    label="Keep the shader on random looks"
                                    on=shader_kept
                                    on_toggle=Callback::new(move |()| random.update(|s| s.keep_shader[at] = !s.keep_shader[at]))
                                />
                            }
                        }
                    />
                }
            }
        />
    }
}

/// The weapon in hand and its shader.
#[component]
pub(super) fn WeaponCard(editor: Editor, random: RwSignal<Settings>) -> impl IntoView {
    let shader_kept = Signal::derive(move || random.with(|s| s.keep_shader[WEAPON]));
    let weapon = PickerTarget {
        slot: None,
        kind: Kind::Weapon,
    };
    let shader = PickerTarget {
        slot: None,
        kind: Kind::Shader,
    };
    let name = Signal::derive(move || shown_name(editor, weapon));
    let active = Signal::derive(move || {
        editor
            .picker
            .get()
            .is_some_and(|target| target.slot.is_none())
    });
    let line = Signal::derive(move || chosen(editor, shader).map(|hash| editor.label(hash)));
    view! {
        <SlotCard
            label="Weapon"
            name
            active
            main=move || view! { <PickTile editor target=weapon size=TileSize::Big/> }
            minis=move || view! { <PickTile editor target=shader size=TileSize::Mini/> }
            lines=move || {
                view! {
                    <SlotLine
                        label="Shader"
                        value=line
                        lock=move || {
                            view! {
                                <SlotLock
                                    label="Keep the weapon's shader on random looks"
                                    on=shader_kept
                                    on_toggle=Callback::new(move |()| random.update(|s| s.keep_shader[WEAPON] = !s.keep_shader[WEAPON]))
                                />
                            }
                        }
                    />
                }
            }
        />
    }
}

/// "New": a blank outfit of the class and body picked in its menu, at
/// `/editor?class=…&body=…` (which leaves a saved outfit's page). `open` is
/// whether the menu is: the bar's phone menu opens it too.
#[component]
pub(super) fn NewOutfit(editor: Editor, open: RwSignal<bool>) -> impl IntoView {
    let class = RwSignal::new(editor.class.get_untracked());
    let body = RwSignal::new(editor.body.get_untracked());
    let game = RwSignal::new(Game::Destiny2);
    #[cfg(feature = "hydrate")]
    let navigate = leptos_router::hooks::use_navigate();
    let start = Callback::new(move |()| {
        let (class, body, game) = (
            class.get_untracked(),
            body.get_untracked(),
            game.get_untracked(),
        );
        editor.start(class, body, game);
        open.set(false);
        #[cfg(feature = "hydrate")]
        navigate(
            &new_address(class, body, game),
            leptos_router::NavigateOptions::default(),
        );
    });
    // The menu opens on the guardian shown: Destiny 1 when it wears a
    // Destiny 1 piece, else Destiny 2.
    Effect::new(move |_| {
        if open.get() {
            class.set(editor.class.get_untracked());
            body.set(editor.body.get_untracked());
            game.set(if untrack(|| editor.wears_destiny1()) {
                Game::Destiny1
            } else {
                Game::Destiny2
            });
        }
    });
    let toggle = Callback::new(move |()| open.update(|open| *open = !*open));
    let dim_link = RwSignal::new(String::new());
    let importing = RwSignal::new(false);
    let dim_error = RwSignal::new(None::<String>);
    #[cfg(feature = "hydrate")]
    let state::account::ImportNotice(notice) = expect_context();
    let import_dim = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        {
            importing.set(true);
            dim_error.set(None);
            let link = dim_link.get_untracked();
            leptos::task::spawn_local(async move {
                match state::api::import_dim(link).await {
                    Ok(imported) => {
                        editor.load(&imported.payload);
                        notice.set(state::account::Notice::Imported(imported.skipped));
                        dim_link.set(String::new());
                        open.set(false);
                    }
                    Err(message) => dim_error.set(Some(message)),
                }
                importing.set(false);
            });
        }
    });
    view! {
        <Dropdown
            open
            leftward=true
            trigger=move || {
                view! {
                    <ActionButton expanded=open on_press=toggle>
                        "New"
                    </ActionButton>
                }
            }
        >
            <Segmented
                label="Class"
                glass=true
                options=Class::ALL.map(|class| class.label().to_owned()).to_vec()
                selected=Signal::derive(move || index_of(&Class::ALL, class.get()))
                on_select=Callback::new(move |index: usize| {
                    if let Some(choice) = Class::ALL.get(index) {
                        class.set(*choice);
                    }
                })
            />
            <Segmented
                label="Body"
                glass=true
                options=Body::ALL.map(|body| body.label().to_owned()).to_vec()
                selected=Signal::derive(move || index_of(&Body::ALL, body.get()))
                on_select=Callback::new(move |index: usize| {
                    if let Some(choice) = Body::ALL.get(index) {
                        body.set(*choice);
                    }
                })
            />
            <Segmented
                label="Game"
                glass=true
                options=Game::ALL.map(|game| game.short().to_owned()).to_vec()
                selected=Signal::derive(move || index_of(&Game::ALL, game.get()))
                on_select=Callback::new(move |index: usize| {
                    if let Some(choice) = Game::ALL.get(index) {
                        game.set(*choice);
                    }
                })
            />
            <ActionButton kind=ActionKind::Primary on_press=start>
                "Start"
            </ActionButton>
            // DIM knows Destiny 2 loadouts only.
            <Show
                when=move || game.get() == Game::Destiny2
                fallback=|| {
                    view! {
                        <PageNote kind=NoteKind::Small>
                            "DIM import brings Destiny 2 loadouts: switch to D2 to use it."
                        </PageNote>
                    }
                }
            >
                <LinkField
                    heading="Or import from DIM"
                    value=dim_link
                    placeholder="dim.gg/… or a DIM loadout link"
                    label="DIM loadout link"
                    action="Import"
                    busy=importing
                    error=dim_error
                    on_submit=import_dim
                />
            </Show>
        </Dropdown>
    }
}

/// Where "New" goes: the class and the body, and the game when it is
/// Destiny 1 (a Destiny 2 outfit keeps the address it always had).
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn new_address(class: Class, body: Body, game: Game) -> String {
    let address = format!("/editor?class={}&body={}", class.as_str(), body.as_str());
    match game {
        Game::Destiny2 => address,
        Game::Destiny1 => format!("{address}&game={}", game.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::new_address;
    use dfl_types::{
        game::Game,
        outfit::{Body, Class},
    };

    #[test]
    fn new_keeps_the_destiny2_address_and_names_destiny1() {
        assert_eq!(
            new_address(Class::Hunter, Body::Female, Game::Destiny2),
            "/editor?class=hunter&body=female"
        );
        assert_eq!(
            new_address(Class::Warlock, Body::Male, Game::Destiny1),
            "/editor?class=warlock&body=male&game=destiny1"
        );
    }
}
