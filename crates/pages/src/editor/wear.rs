//! "Set on one of your loadouts": puts the looks and shaders of the outfit on screen on
//! the armor a character of the signed-in account has equipped, through the
//! server (`POST /api/me/characters/{id}/apply`), and shows each change as
//! it is made: what goes where, the one being made, and how each went.

use crate::CharacterBanner;
use dfl_types::{
    account::{Character, Me},
    wear::{Event, Outcome, PartKind, PlanPart, Status},
};
use glubus_ui::{
    ActionButton, ActionKind, BarPanel, ButtonKind, EmblemList, LinkButton, MenuAction, MenuGlyph,
    NoteKind, PageNote, StatusItem, StatusList, StatusState,
};
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_query_map};
use state::{account::Session, api::icon_url, outfit::Editor};

/// An in-game loadout slot of a character, as the panel offers it.
#[derive(Debug, Clone, PartialEq)]
struct Slot {
    /// From 0, as Bungie numbers them.
    index: usize,
    name: String,
    /// Full URLs of the icon of the loadout and of the color tile behind it.
    glyph: Option<MenuGlyph>,
}

/// What the player sees of slot `index`: the name it has, else its number.
fn slot_label(slots: &[Slot], index: usize) -> String {
    slots.iter().find(|slot| slot.index == index).map_or_else(
        || format!("loadout {}", index + 1),
        |slot| format!("“{}” (loadout {})", slot.name, index + 1),
    )
}

/// One ornament or shader of the run.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    pub(super) slot: String,
    pub(super) part: PartKind,
    /// "Helmet ornament".
    pub(super) label: String,
    /// What goes in.
    pub(super) name: String,
    pub(super) outcome: Outcome,
    pub(super) reason: Option<String>,
}

/// A run as the server tells it: the lines in the order of the changes,
/// and the status once it is over.
#[derive(Debug, Clone, PartialEq, Default)]
struct Run {
    lines: Vec<Line>,
    pub(super) status: Option<Status>,
    /// The in-game loadout slot (from 0) the run saves into, if it does.
    pub(super) loadout: Option<usize>,
}

impl Run {
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    fn take(&mut self, event: Event) {
        match event {
            Event::Plan { slots } => {
                self.lines = slots
                    .into_iter()
                    .flat_map(|slot| {
                        let line = |part: PartKind, planned: PlanPart| Line {
                            slot: slot.slot.clone(),
                            part,
                            label: format!("{} {}", slot.label, part.word()),
                            name: planned.name,
                            outcome: planned.outcome,
                            reason: planned.reason,
                        };
                        let ornament = slot
                            .ornament
                            .map(|planned| line(PartKind::Ornament, planned));
                        let shader = line(PartKind::Shader, slot.shader);
                        ornament.into_iter().chain(std::iter::once(shader))
                    })
                    .collect();
            }
            Event::Part {
                slot,
                part,
                outcome,
                reason,
            } => {
                if let Some(line) = self
                    .lines
                    .iter_mut()
                    .find(|line| line.slot == slot && line.part == part)
                {
                    line.outcome = outcome;
                    line.reason = reason;
                }
            }
            Event::End { status } => self.status = Some(status),
        }
    }

    /// One item per line; while the run goes on, the first pending line is
    /// the one being made.
    fn items(&self) -> Vec<StatusItem> {
        let working = self
            .status
            .is_none()
            .then(|| {
                self.lines
                    .iter()
                    .position(|line| line.outcome == Outcome::Pending)
            })
            .flatten();
        self.lines
            .iter()
            .enumerate()
            .map(|(index, line)| StatusItem {
                label: line.label.clone(),
                value: Some(line.name.clone()),
                state: match line.outcome {
                    Outcome::Pending if Some(index) == working => StatusState::Working,
                    Outcome::Pending => StatusState::Waiting,
                    Outcome::Applied => StatusState::Done,
                    Outcome::AlreadyInPlace => StatusState::Unchanged,
                    Outcome::Skipped => StatusState::Skipped,
                },
                detail: line.reason.clone(),
            })
            .collect()
    }

    /// What to tell above the lines.
    fn headline(&self) -> String {
        match self.status {
            None => match self.loadout {
                None => "Changing your gear, one change at a time…".to_owned(),
                Some(_) => "Equipping your loadout, changing its gear, saving it again…".to_owned(),
            },
            Some(Status::NeedsMoveEquipScope) => "The site's Bungie application needs the permission “Move or equip your Destiny 2 items”, then sign in again. Nothing was changed.".to_owned(),
            Some(Status::CharacterBusy) => "Your character is in an activity: go to orbit or a social space, then try again.".to_owned(),
            Some(Status::LoadoutNotSaved) => "Your gear was changed, but Bungie did not save it into the loadout: use “Save as in-game loadout” in game or in DIM.".to_owned(),
            Some(Status::Done) => {
                let count = |outcome| self.lines.iter().filter(|line| line.outcome == outcome).count();
                let counted = format!(
                    "{} applied, {} already in place, {} skipped.",
                    count(Outcome::Applied),
                    count(Outcome::AlreadyInPlace),
                    count(Outcome::Skipped)
                );
                match self.loadout {
                    Some(index) if count(Outcome::Applied) > 0 => {
                        format!("{counted} Saved into your loadout {}.", index + 1)
                    }
                    Some(index) => format!("{counted} Nothing to save: your loadout {} already wears this.", index + 1),
                    None => counted,
                }
            }
        }
    }
}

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
        format!("/auth/bungie?next={}", crate::percent_encoded(&next))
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
    let slots = RwSignal::new(Vec::<(String, Vec<Slot>)>::new());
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
                slots.set(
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
                        .collect(),
                );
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
        let list = fitting.get();
        let items = if list.is_empty() {
            vec![
                MenuAction::new(
                    "None of your characters is of this class",
                    Callback::new(|()| {}),
                )
                .disabled(),
            ]
        } else {
            list.into_iter()
                .map(|character| {
                    let found = known
                        .iter()
                        .find(|(id, _)| *id == character.id)
                        .map(|(_, found)| found.clone())
                        .unwrap_or_default();
                    let equipped = {
                        let emblem = character.emblem_path.clone();
                        let character = character.clone();
                        let action = MenuAction::new(
                            "Equipped",
                            Callback::new(move |()| go.run((character.clone(), None))),
                        );
                        // What the character wears now: its emblem, then the words.
                        match emblem.as_deref() {
                            Some(emblem) => action.glyph(MenuGlyph {
                                image: icon_url(emblem),
                                backdrop: None,
                                named: true,
                            }),
                            None => action,
                        }
                    };
                    let loadouts = found.iter().map(|slot| {
                        let character = character.clone();
                        let index = slot.index;
                        let action = MenuAction::new(
                            slot_label(&found, index),
                            Callback::new(move |()| go.run((character.clone(), Some(index)))),
                        );
                        match slot.glyph.clone() {
                            Some(glyph) => action.glyph(glyph),
                            None => action,
                        }
                    });
                    let entries: Vec<MenuAction> =
                        std::iter::once(equipped).chain(loadouts).collect();
                    let entry = MenuAction::submenu(character.title(), Signal::stored(entries));
                    match character.emblem_path.as_deref() {
                        Some(emblem) => entry.glyph(MenuGlyph {
                            image: icon_url(emblem),
                            backdrop: None,
                            named: false,
                        }),
                        None => entry,
                    }
                })
                .collect()
        };
        menu.set(items);
    });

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
            let known = slots.with(|all| {
                all.iter()
                    .find(|(id, _)| *id == character.id)
                    .map(|(_, found)| found.clone())
                    .unwrap_or_default()
            });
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
                <LinkButton href=sign_in() kind=ButtonKind::Pill external=true>
                    "Sign in with Bungie"
                </LinkButton>
            </BarPanel>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(json: serde_json::Value) -> Event {
        serde_json::from_value(json).expect("a line of the server's answer")
    }

    fn lines(run: &Run) -> Vec<(String, Option<String>, StatusState, Option<String>)> {
        run.items()
            .into_iter()
            .map(|item| (item.label, item.value, item.state, item.detail))
            .collect()
    }

    fn line(
        label: &str,
        name: &str,
        state: StatusState,
        detail: Option<&str>,
    ) -> (String, Option<String>, StatusState, Option<String>) {
        (
            label.to_owned(),
            Some(name.to_owned()),
            state,
            detail.map(str::to_owned),
        )
    }

    #[test]
    fn follows_the_run_line_by_line() {
        let mut run = Run::default();
        run.take(event(serde_json::json!({ "event": "plan", "slots": [
            {
                "slot": "helmet", "label": "Helmet",
                "ornament": { "name": "Frosted Retinue", "outcome": "already_in_place" },
                "shader": { "name": "Iron Battalion", "outcome": "pending" },
            },
            {
                "slot": "weapon", "label": "Kinetic weapon",
                "shader": { "name": "Default shader", "outcome": "pending" },
            },
        ] })));
        assert_eq!(
            lines(&run),
            [
                line(
                    "Helmet ornament",
                    "Frosted Retinue",
                    StatusState::Unchanged,
                    None
                ),
                line(
                    "Helmet shader",
                    "Iron Battalion",
                    StatusState::Working,
                    None
                ),
                line(
                    "Kinetic weapon shader",
                    "Default shader",
                    StatusState::Waiting,
                    None
                ),
            ]
        );
        assert_eq!(run.headline(), "Changing your gear, one change at a time…");

        run.take(event(serde_json::json!({
            "event": "part", "slot": "helmet", "part": "shader",
            "outcome": "skipped", "reason": "not unlocked on your account",
        })));
        assert_eq!(
            lines(&run)[1..],
            [
                line(
                    "Helmet shader",
                    "Iron Battalion",
                    StatusState::Skipped,
                    Some("not unlocked on your account")
                ),
                line(
                    "Kinetic weapon shader",
                    "Default shader",
                    StatusState::Working,
                    None
                ),
            ]
        );

        run.take(event(serde_json::json!({ "event": "part", "slot": "weapon", "part": "shader", "outcome": "applied" })));
        run.take(event(
            serde_json::json!({ "event": "end", "status": "done" }),
        ));
        assert_eq!(lines(&run)[2].2, StatusState::Done);
        assert_eq!(run.headline(), "1 applied, 1 already in place, 1 skipped.");
    }

    #[test]
    fn a_missing_permission_is_explained_not_counted() {
        let mut run = Run::default();
        run.take(event(
            serde_json::json!({ "event": "end", "status": "needs_move_equip_scope" }),
        ));
        assert!(
            run.headline()
                .contains("Move or equip your Destiny 2 items")
        );
        assert!(run.headline().contains("sign in again"));
    }
}
