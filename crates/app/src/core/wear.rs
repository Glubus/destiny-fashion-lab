//! What `POST /api/me/characters/{id}/apply` reports while it runs: the plan,
//! each change as it is made, how the run ended.

use serde::Deserialize;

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
    pub const fn word(self) -> &'static str {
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
