//! The plan of a wear as the caller reads it, before the run.

use crate::{
    Wear,
    outcome::{Outcome, Target},
    plan::{Plan, PlannedPart},
};

/// One ornament or shader of a slot before the run: the name of what goes
/// in, and its outcome when it was decided without Bungie (`None`: it
/// waits for its call).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartPreview {
    pub name: String,
    pub outcome: Option<Outcome>,
}

/// One slot before the run; `ornament` is absent for the weapon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPreview {
    pub target: Target,
    pub ornament: Option<PartPreview>,
    pub shader: PartPreview,
}

impl Wear {
    /// Each slot in the order of the run: what goes in, and the outcomes
    /// already decided.
    #[must_use]
    pub fn preview(&self) -> Vec<TargetPreview> {
        let part = |planned: &PlannedPart| PartPreview {
            name: planned.name.clone(),
            outcome: match &planned.plan {
                Plan::Settled(outcome) => Some(outcome.clone()),
                Plan::Insert(_) => None,
            },
        };
        self.targets
            .iter()
            .map(|planned| TargetPreview {
                target: planned.target,
                ornament: planned.ornament.as_ref().map(part),
                shader: part(&planned.shader),
            })
            .collect()
    }
}
