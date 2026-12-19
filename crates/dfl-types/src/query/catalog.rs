use serde::{Deserialize, Serialize};

use crate::{
    catalog::ShaderColor,
    game::Game,
    outfit::{Class, Kind, Slot},
};

/// A catalog search. `slot` is `None` for the weapon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogQuery {
    /// Only this game's entries. The weapon is always Destiny 2's.
    #[serde(default)]
    pub game: Game,
    pub kind: Kind,
    pub class: Class,
    pub slot: Option<Slot>,
    pub text: String,
    pub page: u64,
    /// Only what the signed-in account owns (`owned=true`).
    pub owned: bool,
    /// Only shaders with an in-game effect: one of their dyes is animated
    /// (`effect=true`). Shaders only.
    #[serde(default)]
    pub effect: bool,
    /// Only shaders that have every one of these color families (in their
    /// dyes or their icon); past [`Self::MAX_COLORS`] the rest are ignored.
    /// Shaders only.
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
    /// Only exotic entries (`Some(true)`) or only the others (`Some(false)`).
    #[serde(default)]
    pub exotic: Option<bool>,
}

impl CatalogQuery {
    pub const PAGE_SIZE: u64 = 48;
    /// How many color families a search combines.
    pub const MAX_COLORS: usize = 2;

    /// Whether the search is narrowed to a class and slot: shaders and
    /// weapons fit every class and slot.
    #[must_use]
    pub fn per_slot(&self) -> Option<(Class, Slot)> {
        self.slot
            .filter(|_| self.kind.per_slot())
            .map(|slot| (self.class, slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(kind: Kind, slot: Option<Slot>) -> CatalogQuery {
        CatalogQuery {
            game: Game::Destiny2,
            kind,
            class: Class::Hunter,
            slot,
            text: String::new(),
            page: 2,
            owned: false,
            effect: false,
            colors: Vec::new(),
            exotic: None,
        }
    }

    #[test]
    fn shaders_and_weapons_skip_class_and_slot() {
        assert_eq!(
            query(Kind::Armor, Some(Slot::Arms)).per_slot(),
            Some((Class::Hunter, Slot::Arms))
        );
        assert_eq!(query(Kind::Shader, Some(Slot::Arms)).per_slot(), None);
        assert_eq!(query(Kind::Weapon, None).per_slot(), None);
    }
}
