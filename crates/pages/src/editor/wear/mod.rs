//! "Set on one of your loadouts": puts the looks and shaders of the outfit on screen on
//! the armor a character of the signed-in account has equipped, through the
//! server (`POST /api/me/characters/{id}/apply`), and shows each change as
//! it is made: what goes where, the one being made, and how each went.

mod run;
mod slots;

use self::{
    run::Run,
    slots::{Loadouts, menu_entries, slot_label, slots_of},
};
use crate::{
    CharacterBanner,
    account::sign_in::{SignInLink, sign_in_then},
};
use dfl_types::{
    account::{Character, Me},
    wear::Status,
};
use glubus_ui::{
    ActionButton, ActionKind, BarPanel, EmblemList, MenuAction, NoteKind, PageNote, StatusList,
};
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_query_map};
use state::{account::Session, outfit::Editor};

/// Where the panel is. Only the browser goes past choosing and confirming.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
enum Step {
    /// Pick the character.
    Choose,
    /// Pick done, waiting for the go-ahead.
    Confirm(Character),
    /// Sent: the run as the server tells it so far.
    Running(Run),
    Failed(String),
}

/// The characters of a signed-in account: none for a visitor.
fn characters_of(me: &Option<Me>) -> &[Character] {
    match me {
        Some(Me {
            signed_in: true,
            characters: Some(list),
            ..
        }) => list,
        _ => &[],
    }
}

/// Whether [`WearInGame`] has something to offer: the account has characters.
pub fn can_wear(me: &Option<Me>) -> bool {
    !characters_of(me).is_empty()
}

/// The "Set on one of your loadouts" panel of the stage bar, opened from its Actions menu: on what the
/// character has equipped, or saved into one of its in-game loadouts.
/// Nothing for a visitor, or for an account without characters. `saved` is
/// the share code of the outfit on screen, if it comes from a link.
#[component]
pub fn WearInGame(
    editor: Editor,
    saved: Option<String>,
    open: RwSignal<bool>,
    // Filled with the entries of the Actions menu: each character of the outfit's class, and what the outfit can be set on.
    menu: RwSignal<Vec<MenuAction>>,
    // Set once the menu entry is pointed at: the loadouts are read then.
    revealed: RwSignal<bool>,
) -> impl IntoView {
    let saved = StoredValue::new(saved);
    let Session(me) = expect_context();
    let step = RwSignal::new(Step::Choose);
    // A link can ask for an in-game loadout (`?loadout=<slot, from 0>`): the
    // panel opens on it, and asks to sign in first if need be.
    let wanted = StoredValue::new(
        use_query_map()
            .get_untracked()
            .get("loadout")
            .and_then(|slot| slot.parse::<usize>().ok()),
    );
    let location = use_location();
    let sign_in = move || {
        // `search` comes without its `?`.
        let search = location.search.get();
        let next = if search.is_empty() {
            location.pathname.get()
        } else {
            format!("{}?{search}", location.pathname.get())
        };
        sign_in_then(&next)
    };
    let signed_out = move || {
        wanted.get_value().is_some()
            && matches!(
                me.get(),
                Some(Me {
                    available: true,
                    signed_in: false,
                    ..
                })
            )
    };
    let asked = RwSignal::new(false);
    Effect::new(move |_| {
        if wanted.get_value().is_some() && me.get().is_some() && !asked.get_untracked() {
            asked.set(true);
            open.set(true);
        }
    });
    // The in-game loadouts of each character, read once the panel is first
    // opened, or the menu entry first pointed at, by a signed-in account.
    let slots = RwSignal::new(Loadouts::new());
    let read = RwSignal::new(false);
    Effect::new(move |_| {
        if !(open.get() || revealed.get())
            || read.get_untracked()
            || me.with(|me| characters_of(me).is_empty())
        {
            return;
        }
        read.set(true);
        #[cfg(feature = "hydrate")]
        leptos::task::spawn_local(async move {
            if let Ok(overview) = server_fns::loadouts_overview().await
                && overview.status == dfl_types::loadouts::LoadoutsStatus::Ready
            {
                slots.set(slots::from_overview(overview));
            }
        });
    });
    let characters = Memo::new(move |_| me.with(|me| characters_of(me).to_vec()));
    // The characters that can wear it: those of the outfit's class.
    let fitting = Memo::new(move |_| {
        let class = editor.class.get();
        characters
            .get()
            .into_iter()
            .filter(|character| character.class == class)
            .collect::<Vec<_>>()
    });
    // A run that has not ended goes on in the panel.
    let running = move || {
        matches!(
            step.get_untracked(),
            Step::Running(Run { status: None, .. })
        )
    };
    // A new look at the panel starts over, unless a run is going on.
    Effect::new(move |_| {
        if open.get() && !running() {
            step.set(Step::Choose);
        }
    });
    // Another class is another set of characters.
    Effect::new(move |_| {
        editor.class.track();
        if !running() {
            step.set(Step::Choose);
        }
    });

    let choose = Callback::new(move |id: String| {
        if let Some(character) = fitting.get_untracked().into_iter().find(|c| c.id == id) {
            step.set(Step::Confirm(character));
        }
    });
    let start = Callback::new(move |(character, loadout): (Character, Option<usize>)| {
        #[cfg(feature = "hydrate")]
        {
            let payload = editor.payload();
            step.set(Step::Running(Run {
                loadout,
                ..Run::default()
            }));
            let code = saved.get_value();
            leptos::task::spawn_local(async move {
                let told = state::api::wear_outfit(
                    &character.id,
                    &payload,
                    code.as_deref(),
                    loadout,
                    |event| {
                        step.update(|step| {
                            if let Step::Running(run) = step {
                                run.take(event);
                            }
                        });
                    },
                )
                .await;
                let cut = matches!(
                    step.get_untracked(),
                    Step::Running(Run { status: None, .. })
                );
                match told {
                    Err(message) => step.set(Step::Failed(message)),
                    Ok(()) if cut => step.set(Step::Failed(
                        "The answer was cut short: look in game for what changed.".to_owned(),
                    )),
                    Ok(()) => {}
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (character, loadout, editor, saved);
    });
    let back = Callback::new(move |()| step.set(Step::Choose));
    let done = Callback::new(move |()| open.set(false));
    // A run from the Actions menu: the panel shows it as it goes.
    let go = Callback::new(move |(character, loadout): (Character, Option<usize>)| {
        start.run((character, loadout));
        open.set(true);
    });
    Effect::new(move |_| {
        let known = slots.get();
        menu.set(menu_entries(fitting.get(), &known, go));
    });

    // The game takes Destiny 2 gear alone: the run says what stays out.
    let leaves_out = move || {
        editor.wears_destiny1().then(|| {
            view! {
                <PageNote kind=NoteKind::Small>
                    "The Destiny 1 pieces stay out: the game takes Destiny 2 gear only."
                </PageNote>
            }
        })
    };
    let panel = move || match step.get() {
        Step::Choose => {
            let list = fitting.get();
            if list.is_empty() {
                view! { <PageNote kind=NoteKind::Small>"None of your characters is of this class."</PageNote> }
                    .into_any()
            } else {
                view! {
                    <PageNote kind=NoteKind::Small>"Which character wears this outfit?"</PageNote>
                    <EmblemList>
                        {list
                            .into_iter()
                            .map(|character| view! { <li><CharacterBanner character pick=choose/></li> })
                            .collect_view()}
                    </EmblemList>
                }
                .into_any()
            }
        }
        Step::Confirm(character) => {
            let title = character.title();
            let known = slots.with(|all| slots_of(all, &character.id));
            let on_gear = {
                let character = character.clone();
                Callback::new(move |()| start.run((character.clone(), None)))
            };
            let into = |index: usize| {
                let character = character.clone();
                Callback::new(move |()| start.run((character.clone(), Some(index))))
            };
            if let Some(index) = wanted.get_value() {
                let label = slot_label(&known, index);
                let note_label = label.clone();
                view! {
                    <PageNote kind=NoteKind::Small>
                        "Put the looks and shaders of this outfit in your in-game loadout " {note_label} " of " {title}
                        "? Bungie equips that loadout first, the outfit goes on its gear, then the loadout is saved again under the same name and icon. The armor itself does not change: a legendary piece of the outfit goes on as its transmog, an exotic one has to be equipped. The character has to be in orbit or a social space."
                    </PageNote>
                    {leaves_out}
                    <ActionButton kind=ActionKind::Primary on_press=into(index)>
                        "Save into " {label}
                    </ActionButton>
                    <ActionButton on_press=on_gear>"Equipped only, keep the loadout"</ActionButton>
                    <ActionButton on_press=back>"Back"</ActionButton>
                }
                .into_any()
            } else {
                // Without a loadout asked for by the link, the Actions menu is where a run starts.
                ().into_any()
            }
        }
        Step::Running(run) => {
            let headline = run.headline();
            let over = run.status.is_some();
            let items = (run.status != Some(Status::NeedsMoveEquipScope)).then(|| run.items());
            view! {
                <PageNote kind=NoteKind::Small>{headline}</PageNote>
                {leaves_out}
                {items.map(|items| view! { <StatusList items/> })}
                {over.then(|| view! { <ActionButton on_press=done>"Done"</ActionButton> })}
            }
            .into_any()
        }
        Step::Failed(message) => view! {
            <PageNote kind=NoteKind::Small>{message}</PageNote>
            <ActionButton on_press=done>"Close"</ActionButton>
        }
        .into_any(),
    };

    view! {
        <Show when=move || !characters.get().is_empty()>
            <BarPanel open>{panel}</BarPanel>
        </Show>
        <Show when=signed_out>
            <BarPanel open>
                <PageNote kind=NoteKind::Small>
                    "Sign in with Bungie to save this outfit into your in-game loadout."
                </PageNote>
                <SignInLink href=sign_in()/>
            </BarPanel>
        </Show>
    }
}
