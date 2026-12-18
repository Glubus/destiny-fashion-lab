//! What a wear decided for each slot, before any call to Bungie.

pub mod preview;
pub mod sockets;
pub(crate) mod wearer;

use crate::outcome::{Outcome, Target};

/// A call to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Insert {
    pub instance: String,
    pub socket: usize,
    pub plug: u32,
}

/// What to do with one plug of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Decided without Bungie.
    Settled(Outcome),
    Insert(Insert),
}

impl Plan {
    pub fn skip(why: impl Into<String>) -> Self {
        Self::Settled(Outcome::Skipped(why.into()))
    }
}

/// A slot's plans.
#[derive(Debug)]
pub struct Planned {
    pub target: Target,
    pub ornament: Option<PlannedPart>,
    pub shader: PlannedPart,
}

/// What goes in one socket, named, and what to do about it.
#[derive(Debug)]
pub struct PlannedPart {
    pub name: String,
    pub plan: Plan,
}
