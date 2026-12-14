use serde::{Deserialize, Serialize};

use crate::outfit::{Class, Kind, Slot};

/// A catalog search. `slot` is `None` for the weapon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogQuery {
    pub kind: Kind,
    pub class: Class,
    pub slot: Option<Slot>,
    pub text: String,
    pub page: u64,
    /// Only what the signed-in account owns (`owned=true`).
    pub owned: bool,
}

impl CatalogQuery {
    pub const PAGE_SIZE: u64 = 48;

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
            kind,
            class: Class::Hunter,
            slot,
            text: String::new(),
            page: 2,
            owned: false,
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
