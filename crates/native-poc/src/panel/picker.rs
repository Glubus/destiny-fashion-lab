//! What the picker lists, how it sorts, and the details line.

use dfl_types::catalog::ShaderColor;
use dfl_types::outfit::{Kind, Slot};

use super::SLOTS;

/// What a picker lists, and where it puts the pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// The armor slot, or `None` for the weapon.
    pub slot: Option<usize>,
    pub kind: Kind,
}

impl Target {
    /// The picker's title: "Helmet ornament", "Weapon", "Shader".
    #[must_use]
    pub fn title(self) -> String {
        let place = self.slot.map_or("Weapon", |slot| Slot::ALL[slot].label());
        if self.kind == Kind::Weapon {
            place.to_owned()
        } else {
            format!("{place} {}", self.kind.label().to_lowercase())
        }
    }

    /// The catalog query the picker's list comes from.
    #[must_use]
    pub fn query(self, class: &str) -> String {
        self.query_filtered(class, &[], false)
    }

    /// The same query, narrowed the way the shader tab's filter menu
    /// narrows: only shaders with an in-game effect, and in every one of
    /// `colors` (the API's `effect` and `colors` parameters, which the
    /// server already takes).
    #[must_use]
    pub fn query_filtered(self, class: &str, colors: &[ShaderColor], effect: bool) -> String {
        let mut query = format!("kind={}", self.kind.as_str());
        if self.kind.per_slot()
            && let Some(slot) = self.slot
        {
            query.push_str(&format!("&class={class}&slot={}", SLOTS[slot]));
        }
        if self.kind == Kind::Armor {
            query.push_str("&exotic=false");
        }
        if self.kind == Kind::Shader {
            if effect {
                query.push_str("&effect=true");
            }
            if !colors.is_empty() {
                let names: Vec<&str> = colors.iter().map(|color| color.as_str()).collect();
                query.push_str(&format!("&colors={}", names.join(",")));
            }
        }
        query.push_str("&page_size=100");
        query
    }
}

/// How the picker's list is ordered: the web's `SortControl` names, as its
/// menu offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Name,
    /// Exotics first.
    Rarity,
    /// By where the item comes from.
    Source,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Name, Self::Rarity, Self::Source];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Rarity => "Rarity",
            Self::Source => "Source",
        }
    }
}

/// What an item's own page says, as the picker's details line reads it:
/// the slot, the season, where it comes from, and what the account owns.
/// Owned state needs a signed-in Bungie account, which the app does not
/// have: `None` is "not checked".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    pub hash: u32,
    pub name: String,
    pub kind: String,
    pub slot: Option<String>,
    pub season: Option<i64>,
    pub source: Option<String>,
    pub owned: Option<bool>,
}

impl Detail {
    /// The line under the picker: "Exotic helmet · Season 21 · Eververse".
    #[must_use]
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        let mut kind = self.kind.clone();
        if let Some(first) = kind.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let kind = match self.slot.as_deref() {
            Some(slot) => format!("{kind} {slot}"),
            None => kind,
        };
        parts.push(kind);
        parts.push(self.season.map_or_else(
            || "Season unknown".to_owned(),
            |season| format!("Season {season}"),
        ));
        if let Some(source) = &self.source {
            parts.push(source.clone());
        }
        parts.push(self.owned.map_or_else(
            || "Owned: not checked".to_owned(),
            |owned| {
                if owned {
                    "Owned".to_owned()
                } else {
                    "Not owned".to_owned()
                }
            },
        ));
        parts.join(" · ")
    }
}
