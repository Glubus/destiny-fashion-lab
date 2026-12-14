//! "Wear in game": puts the looks and shaders of the outfit on screen on
//! the armor a character of the signed-in account has equipped, through the
//! server (`POST /api/me/characters/{id}/apply`), and shows each change as
//! it is made: what goes where, the one being made, and how each went.

use glubus_ui::{
    ActionButton, ActionKind, Dropdown, EmblemList, NoteKind, PageNote, StatusItem, StatusList,
    StatusState,
};
use leptos::prelude::*;
use serde::Deserialize;

use crate::{
    account::{Character, CharacterBanner, Me, Session},
    outfit::Editor,
};

/// How the run ended, as the server reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Done,
    /// Bungie refuses: the site's application lacks the permission to move
    /// or equip items.
    NeedsMoveEquipScope,
    /// The character is in an activity.
    CharacterBusy,
}

/// Where one ornament or shader stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Waits for its turn with Bungie.
    Pending,
    Applied,
    AlreadyInPlace,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Ornament,
    Shader,
}

#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
impl PartKind {
    const fn word(self) -> &'static str {
        match self {
            Self::Ornament => "ornament",
            Self::Shader => "shader",
        }
    }
}

/// An ornament or a shader of a slot in the plan: what goes in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub struct PlanPart {
    pub name: String,
    pub outcome: Outcome,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub struct PlanSlot {
    pub slot: String,
    pub label: String,
    /// Absent for the weapon.
    #[serde(default)]
    pub ornament: Option<PlanPart>,
    pub shader: PlanPart,
}

/// One line of the server's answer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub enum Event {
    /// Every change, in the order they are made.
    Plan {
        slots: Vec<PlanSlot>,
    },
    /// A pending change is done.
    Part {
        slot: String,
        part: PartKind,
        outcome: Outcome,
        #[serde(default)]
        reason: Option<String>,
    },
    End {
        status: Status,
    },
}

/// One ornament or shader of the run.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    slot: String,
    part: PartKind,
    /// "Helmet ornament".
    label: String,
    /// What goes in.
    name: String,
    outcome: Outcome,
    reason: Option<String>,
}

/// A run as the server tells it: the lines in the order of the changes,
/// and the status once it is over.
#[derive(Debug, Clone, PartialEq, Default)]
struct Run {
    lines: Vec<Line>,
    status: Option<Status>,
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
            None => "Changing your gear, one change at a time…".to_owned(),
            Some(Status::NeedsMoveEquipScope) => "The site's Bungie application needs the permission “Move or equip your Destiny 2 items”, then sign in again. Nothing was changed.".to_owned(),
            Some(Status::CharacterBusy) => "Your character is in an activity: go to orbit or a social space, then try again.".to_owned(),
            Some(Status::Done) => {
                let count = |outcome| self.lines.iter().filter(|line| line.outcome == outcome).count();
                format!(
                    "{} applied, {} already in place, {} skipped.",
                    count(Outcome::Applied),
                    count(Outcome::AlreadyInPlace),
                    count(Outcome::Skipped)
                )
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

/// The "Wear in game" button of the stage bar and its panel. Nothing for a
/// visitor, or for an account without characters. `saved` is the share
/// code of the outfit on screen, if it comes from a link. `open` is whether
/// the panel is: the bar's phone menu opens it too.
#[component]
pub fn WearInGame(editor: Editor, saved: Option<String>, open: RwSignal<bool>) -> impl IntoView {
    let saved = StoredValue::new(saved);
    let Session(me) = expect_context();
    let step = RwSignal::new(Step::Choose);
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
    let start = Callback::new(move |character: Character| {
        #[cfg(feature = "hydrate")]
        {
            let payload = editor.payload();
            step.set(Step::Running(Run::default()));
            let code = saved.get_value();
            leptos::task::spawn_local(async move {
                let told = crate::api::client::wear_outfit(
                    &character.id,
                    &payload,
                    code.as_deref(),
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
        let _ = (character, editor, saved);
    });
    let back = Callback::new(move |()| step.set(Step::Choose));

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
            view! {
                <PageNote kind=NoteKind::Small>
                    "Put the looks and shaders of this outfit on the armor and the kinetic weapon " {title}
                    " wears now? The armor itself does not change: a legendary piece of the outfit goes on as its transmog, an exotic one has to be equipped. The character has to be in orbit or a social space."
                </PageNote>
                <ActionButton kind=ActionKind::Primary on_press=Callback::new(move |()| start.run(character.clone()))>
                    "Wear it"
                </ActionButton>
                <ActionButton on_press=back>"Back"</ActionButton>
            }
            .into_any()
        }
        Step::Running(run) => {
            let headline = run.headline();
            let over = run.status.is_some();
            let items = (run.status != Some(Status::NeedsMoveEquipScope)).then(|| run.items());
            view! {
                <PageNote kind=NoteKind::Small>{headline}</PageNote>
                {items.map(|items| view! { <StatusList items/> })}
                {over.then(|| view! { <ActionButton on_press=back>"Done"</ActionButton> })}
            }
            .into_any()
        }
        Step::Failed(message) => view! {
            <PageNote kind=NoteKind::Small>{message}</PageNote>
            <ActionButton on_press=back>"Back"</ActionButton>
        }
        .into_any(),
    };

    view! {
        <Show when=move || !characters.get().is_empty()>
            <Dropdown
                open
                entry=true
                trigger=move || {
                    view! {
                        <ActionButton
                            expanded=open
                            on_press=Callback::new(move |()| open.update(|open| *open = !*open))
                        >
                            "Wear in game"
                        </ActionButton>
                    }
                }
            >
                {panel}
            </Dropdown>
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
