//! One run of the apply, as the server tells it.

use dfl_types::wear::{Event, Outcome, PartKind, PlanPart, Status};
use glubus_ui::{StatusItem, StatusState};

/// One ornament or shader of the run.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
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
pub(super) struct Run {
    pub(super) lines: Vec<Line>,
    pub(super) status: Option<Status>,
    /// The in-game loadout slot (from 0) the run saves into, if it does.
    pub(super) loadout: Option<usize>,
}

impl Run {
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    pub(super) fn take(&mut self, event: Event) {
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
    pub(super) fn items(&self) -> Vec<StatusItem> {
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
    pub(super) fn headline(&self) -> String {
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
