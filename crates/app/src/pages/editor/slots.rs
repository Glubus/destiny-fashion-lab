use super::index_of;
use super::picker::{PickTile, chosen, get_it, get_it_view, piece_counts, shown_name};
use crate::core::{
    outfit::{Body, Class, Editor, Kind, PickerTarget, Slot},
    owned::Owned,
};
use glubus_ui::{ActionButton, ActionKind, Dropdown, Segmented, SlotCard, SlotLine, TileSize};
use leptos::prelude::*;

/// One armor slot: the piece, its ornament and its shader. The big tile and
/// the name show what the guardian wears: the ornament when there is one,
/// though the tile still changes the piece; the line under them then names
/// the piece. Without an ornament the piece wears its own look ("Default").
#[component]
pub(super) fn ArmorCard(editor: Editor, place: Slot) -> impl IntoView {
    let slot = place;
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
    // Under an ornament the stage loads the ornament's model, not the
    // piece's, so it never learns the piece's name and icon: fetch them.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(hash) = chosen(editor, armor).filter(|_| chosen(editor, ornament).is_some())
        else {
            return;
        };
        if editor
            .labels
            .with_untracked(|labels| labels.contains_key(&hash))
        {
            return;
        }
        leptos::task::spawn_local(async move {
            if let Ok((label, _)) = crate::core::api::client::item(hash).await {
                editor.labels.update(|labels| {
                    labels.insert(hash, label);
                });
            }
        });
    });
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
    let owned: Owned = expect_context();
    view! {
        <SlotCard
            label=slot.label()
            name
            active
            fill=true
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
                view! {
                    {move || {
                        if dressed.get() {
                            view! { <SlotLine label="Armor" value=piece_line/> }.into_any()
                        } else {
                            view! { <SlotLine label="Ornament" value=default_line/> }.into_any()
                        }
                    }}
                    <SlotLine label="Shader" value=line(shader)/>
                    {move || {
                        let held = [armor, ornament, shader];
                        let counted = if piece_counts(editor, slot) { &held[..] } else { &held[1..] };
                        get_it_view(get_it(editor, owned, counted))
                    }}
                }
            }
        />
    }
}

/// The weapon in hand and its shader.
#[component]
pub(super) fn WeaponCard(editor: Editor) -> impl IntoView {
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
    let owned: Owned = expect_context();
    view! {
        <SlotCard
            label="Weapon"
            name
            active
            main=move || view! { <PickTile editor target=weapon size=TileSize::Big/> }
            minis=move || view! { <PickTile editor target=shader size=TileSize::Mini/> }
            lines=move || {
                view! {
                    <SlotLine label="Shader" value=line/>
                    {move || get_it_view(get_it(editor, owned, &[weapon, shader]))}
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
    #[cfg(feature = "hydrate")]
    let navigate = leptos_router::hooks::use_navigate();
    let start = Callback::new(move |()| {
        let (class, body) = (class.get_untracked(), body.get_untracked());
        editor.start(class, body);
        open.set(false);
        #[cfg(feature = "hydrate")]
        navigate(
            &format!("/editor?class={}&body={}", class.as_str(), body.as_str()),
            leptos_router::NavigateOptions::default(),
        );
    });
    // The menu opens on the guardian shown.
    Effect::new(move |_| {
        if open.get() {
            class.set(editor.class.get_untracked());
            body.set(editor.body.get_untracked());
        }
    });
    let toggle = Callback::new(move |()| open.update(|open| *open = !*open));
    view! {
        <Dropdown
            open
            leftward=true
            entry=true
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
            <ActionButton kind=ActionKind::Primary on_press=start>
                "Start"
            </ActionButton>
        </Dropdown>
    }
}
