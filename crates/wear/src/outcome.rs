//! What a wear reports: where a plug goes, what became of it, how the run
//! ended.

use catalog::items::Slot;

/// Where a plug goes: an armor slot, or the kinetic weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Armor(Slot),
    Weapon,
}

impl Target {
    /// Readable name, for messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Armor(slot) => slot.label(),
            Self::Weapon => "Kinetic weapon",
        }
    }

    /// The slot's name, or `weapon`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Armor(slot) => slot.as_str(),
            Self::Weapon => "weapon",
        }
    }
}

/// What happened to one plug of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Bungie put it in.
    Applied,
    /// The socket held it already; nothing was sent.
    AlreadyInPlace,
    /// Left alone, and why, readable.
    Skipped(String),
}

/// Which plug of a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Ornament,
    Shader,
}

/// How the whole run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Every slot was dealt with; see each slot's outcome.
    Done,
    /// Bungie refuses: the site's application lacks the scope "Move or
    /// equip Destiny items" (or the session predates it). Nothing was
    /// changed.
    MissingScope,
    /// The character is in an activity; Bungie only lets the gear change
    /// in orbit, in a social space or offline. The run stopped there.
    CharacterBusy,
}
