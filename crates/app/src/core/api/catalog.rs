use super::url::encode_component;
use crate::core::outfit::{Class, Kind, Label, Slot};
use serde::{Deserialize, Serialize};

/// A catalog entry in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub hash: u32,
    pub name: String,
    pub icon: Option<String>,
    pub exotic: bool,
    /// Where the item comes from; `null` when unknown.
    #[serde(default)]
    pub source: Option<String>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
}

impl CatalogEntry {
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
        }
    }
}

/// One page of `GET /api/catalog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<CatalogEntry>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

/// A catalog search. `slot` is `None` for the weapon.
#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Query string of `GET /api/catalog`. Shaders and weapons fit every
    /// class and slot.
    #[must_use]
    pub fn query_string(&self) -> String {
        let mut query = format!(
            "kind={}&page={}&page_size={}",
            self.kind.as_str(),
            self.page,
            Self::PAGE_SIZE
        );
        if let Some(slot) = self.slot
            && self.kind.per_slot()
        {
            query.push_str(&format!(
                "&class={}&slot={}",
                self.class.as_str(),
                slot.as_str()
            ));
        }
        let text = self.text.trim();
        if !text.is_empty() {
            query.push_str("&q=");
            query.push_str(&encode_component(text));
        }
        if self.owned {
            query.push_str("&owned=true");
        }
        query
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_searches_skip_class_and_slot_and_encode_text() {
        let query = CatalogQuery {
            kind: Kind::Shader,
            class: Class::Hunter,
            slot: Some(Slot::Arms),
            text: " Rouge & or ".to_owned(),
            page: 2,
            owned: false,
        };
        assert_eq!(
            query.query_string(),
            "kind=shader&page=2&page_size=48&q=Rouge%20%26%20or"
        );
        let armor = CatalogQuery {
            kind: Kind::Armor,
            text: String::new(),
            ..query
        };
        assert_eq!(
            armor.query_string(),
            "kind=armor&page=2&page_size=48&class=hunter&slot=arms"
        );
        let weapon = CatalogQuery {
            kind: Kind::Weapon,
            slot: None,
            ..armor
        };
        assert_eq!(weapon.query_string(), "kind=weapon&page=2&page_size=48");
        let mine = CatalogQuery {
            owned: true,
            ..weapon
        };
        assert_eq!(
            mine.query_string(),
            "kind=weapon&page=2&page_size=48&owned=true"
        );
    }
}
