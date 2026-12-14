//! The query strings of the REST routes the hand-written client calls.

use super::url::encode_component;
use dfl_types::{catalog::CatalogQuery, gallery::GalleryQuery};

/// Query string of `GET /api/outfits`.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn gallery(query: &GalleryQuery) -> String {
    let mut text = format!(
        "sort={}&page={}&page_size={}",
        query.sort.as_str(),
        query.page,
        GalleryQuery::PAGE_SIZE
    );
    if let Some(class) = query.class {
        text.push_str("&class=");
        text.push_str(class.as_str());
    }
    if let Some(author) = query.author {
        text.push_str(&format!("&author={author}"));
    }
    text
}

/// Query string of `GET /api/catalog`. Shaders and weapons fit every class
/// and slot.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn catalog(query: &CatalogQuery) -> String {
    let mut text = format!(
        "kind={}&page={}&page_size={}",
        query.kind.as_str(),
        query.page,
        CatalogQuery::PAGE_SIZE
    );
    if let Some((class, slot)) = query.per_slot() {
        text.push_str(&format!("&class={}&slot={}", class.as_str(), slot.as_str()));
    }
    let search = query.text.trim();
    if !search.is_empty() {
        text.push_str("&q=");
        text.push_str(&encode_component(search));
    }
    if query.owned {
        text.push_str("&owned=true");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::{
        gallery::GallerySort,
        outfit::{Class, Kind, Slot},
    };

    #[test]
    fn the_gallery_asks_for_its_class_and_creator() {
        let query = GalleryQuery {
            sort: GallerySort::Popular,
            class: Some(Class::Warlock),
            page: 3,
            author: None,
        };
        assert_eq!(
            gallery(&query),
            "sort=popular&page=3&page_size=12&class=warlock"
        );
        assert_eq!(
            gallery(&query.with_author(Some(7))),
            "sort=popular&page=1&page_size=12&class=warlock&author=7"
        );
    }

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
            catalog(&query),
            "kind=shader&page=2&page_size=48&q=Rouge%20%26%20or"
        );
        let armor = CatalogQuery {
            kind: Kind::Armor,
            text: String::new(),
            ..query
        };
        assert_eq!(
            catalog(&armor),
            "kind=armor&page=2&page_size=48&class=hunter&slot=arms"
        );
        let weapon = CatalogQuery {
            kind: Kind::Weapon,
            slot: None,
            ..armor
        };
        assert_eq!(catalog(&weapon), "kind=weapon&page=2&page_size=48");
        let mine = CatalogQuery {
            owned: true,
            ..weapon
        };
        assert_eq!(catalog(&mine), "kind=weapon&page=2&page_size=48&owned=true");
    }
}
