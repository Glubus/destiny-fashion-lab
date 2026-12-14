use crate::core::outfit::Class;
use serde::{Deserialize, Serialize};

/// Gallery order, as the API's `sort` parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GallerySort {
    #[default]
    Recent,
    Popular,
}

impl GallerySort {
    pub const ALL: [Self; 2] = [Self::Recent, Self::Popular];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Popular => "popular",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Popular => "Popular",
        }
    }
}

/// What the gallery shows: an order, a class, a page (from 1), and
/// optionally one creator's outfits (an account id), which `/creator/{id}`
/// shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryQuery {
    pub sort: GallerySort,
    pub class: Option<Class>,
    pub page: u64,
    pub author: Option<i64>,
}

impl Default for GalleryQuery {
    fn default() -> Self {
        Self {
            sort: GallerySort::default(),
            class: None,
            page: 1,
            author: None,
        }
    }
}

impl GalleryQuery {
    /// Outfits per page.
    pub const PAGE_SIZE: u64 = 12;

    /// Reads the parameters of the `/gallery` URL (`sort`, `class`, `page`);
    /// a missing or unknown value is the default.
    #[must_use]
    pub fn from_params(get: impl Fn(&str) -> Option<String>) -> Self {
        let sort = get("sort")
            .and_then(|s| GallerySort::ALL.into_iter().find(|v| v.as_str() == s))
            .unwrap_or_default();
        let class = get("class").and_then(|c| Class::ALL.into_iter().find(|v| v.as_str() == c));
        let page = get("page")
            .and_then(|p| p.parse().ok())
            .filter(|&p| p >= 1)
            .unwrap_or(1);
        Self {
            sort,
            class,
            page,
            author: None,
        }
    }

    /// Query string of `GET /api/outfits`.
    #[must_use]
    pub fn api_query(&self) -> String {
        let mut query = format!(
            "sort={}&page={}&page_size={}",
            self.sort.as_str(),
            self.page,
            Self::PAGE_SIZE
        );
        if let Some(class) = self.class {
            query.push_str("&class=");
            query.push_str(class.as_str());
        }
        if let Some(author) = self.author {
            query.push_str(&format!("&author={author}"));
        }
        query
    }

    /// The page showing this query, defaults left out: `/gallery`, or
    /// `/creator/{id}` for one creator's.
    #[must_use]
    pub fn href(&self) -> String {
        let mut params = Vec::new();
        if self.sort != GallerySort::default() {
            params.push(format!("sort={}", self.sort.as_str()));
        }
        if let Some(class) = self.class {
            params.push(format!("class={}", class.as_str()));
        }
        if self.page > 1 {
            params.push(format!("page={}", self.page));
        }
        let base = match self.author {
            Some(author) => format!("/creator/{author}"),
            None => "/gallery".to_owned(),
        };
        if params.is_empty() {
            base
        } else {
            format!("{base}?{}", params.join("&"))
        }
    }

    /// The same view of one creator's outfits, back on the first page.
    #[must_use]
    pub fn with_author(self, author: Option<i64>) -> Self {
        Self {
            author,
            page: 1,
            ..self
        }
    }

    /// The same view in another order, back on the first page.
    #[must_use]
    pub fn with_sort(self, sort: GallerySort) -> Self {
        Self {
            sort,
            page: 1,
            ..self
        }
    }

    /// The same view of another class (`None`: all), back on the first page.
    #[must_use]
    pub fn with_class(self, class: Option<Class>) -> Self {
        Self {
            class,
            page: 1,
            ..self
        }
    }

    #[must_use]
    pub fn with_page(self, page: u64) -> Self {
        Self { page, ..self }
    }
}

/// An outfit in the gallery, as `GET /api/outfits` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryEntry {
    pub code: String,
    pub name: String,
    /// `titan`, `hunter` or `warlock`.
    pub class: String,
    /// `male` or `female`.
    pub body: String,
    pub views: u64,
    /// Accounts that saved it.
    pub saves: u64,
    /// Runs of "Wear in game" started from it.
    pub wears: u64,
    /// Path of the preview image on the server, if it has one.
    pub image: Option<String>,
    /// Bungie name of whoever saved it signed in.
    pub author: Option<String>,
    /// Account id of that author: their page is `/creator/{author_id}`.
    #[serde(default)]
    pub author_id: Option<i64>,
    /// The pieces the outfit visibly wears, to tell the viewer which they own.
    #[serde(default)]
    pub look: Vec<Piece>,
}

/// A piece the guardian visibly wears: the ornament when one is applied,
/// else the piece itself, with its shader. The same shape in the gallery's
/// summaries and in `GET /api/me/loadouts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub shader: Option<Swatch>,
    /// Catalog hash of what is shown (the ornament if one is applied), to
    /// test it against what the viewer owns.
    #[serde(default)]
    pub hash: Option<u32>,
    /// A piece of an in-game loadout no longer in the inventory or vault.
    #[serde(default)]
    pub gone: bool,
}

/// A shader on a piece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swatch {
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub hash: Option<u32>,
}

impl GalleryEntry {
    /// The page of the entry's author, when it has one.
    #[must_use]
    pub fn author_href(&self) -> Option<String> {
        self.author_id.map(|id| format!("/creator/{id}"))
    }

    /// "Female Hunter".
    #[must_use]
    pub fn label(&self) -> String {
        fn capitalized(word: &str) -> String {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
        format!("{} {}", capitalized(&self.body), capitalized(&self.class))
    }
}

/// One page of `GET /api/outfits`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryPage {
    pub items: Vec<GalleryEntry>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_urls_round_trip_and_ignore_junk() {
        let query = GalleryQuery {
            sort: GallerySort::Popular,
            class: Some(Class::Warlock),
            page: 3,
            author: None,
        };
        assert_eq!(query.href(), "/gallery?sort=popular&class=warlock&page=3");
        assert_eq!(
            query.api_query(),
            "sort=popular&page=3&page_size=12&class=warlock"
        );
        let params = [("sort", "popular"), ("class", "warlock"), ("page", "3")];
        let read = GalleryQuery::from_params(|key| {
            params
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        });
        assert_eq!(read, query);

        let junk = GalleryQuery::from_params(|key| {
            Some(match key {
                "page" => "0".to_owned(),
                _ => "nonsense".to_owned(),
            })
        });
        assert_eq!(junk, GalleryQuery::default());
        assert_eq!(junk.href(), "/gallery");
        // One creator's outfits live at their own page and ask the API for them.
        let creator = query.with_author(Some(7));
        assert_eq!(creator.href(), "/creator/7?sort=popular&class=warlock");
        assert_eq!(
            creator.api_query(),
            "sort=popular&page=1&page_size=12&class=warlock&author=7"
        );
        // Changing the order or the class goes back to the first page.
        assert_eq!(query.with_sort(GallerySort::Recent).page, 1);
        assert_eq!(query.with_class(None).page, 1);
    }

    #[test]
    fn gallery_entries_are_labelled_by_body_and_class() {
        let entry = GalleryEntry {
            code: "AbCd1234".to_owned(),
            name: "Frost".to_owned(),
            class: "hunter".to_owned(),
            body: "female".to_owned(),
            views: 1,
            saves: 0,
            wears: 0,
            image: None,
            author: Some("Osef".to_owned()),
            author_id: Some(7),
            look: Vec::new(),
        };
        assert_eq!(entry.label(), "Female Hunter");
        assert_eq!(entry.author_href().as_deref(), Some("/creator/7"));
    }

    #[test]
    fn gallery_entries_read_their_look_and_tolerate_its_absence() {
        let entry: GalleryEntry = serde_json::from_str(
            r#"{"code":"a","name":"n","class":"titan","body":"male","views":0,"saves":2,"wears":1,"image":null,"author":null,
                "look":[{"name":"Helm","icon":"/h.jpg","hash":5,"shader":{"name":"Iron","icon":null,"hash":9}},
                        {"name":"Gloves"}]}"#,
        )
        .expect("entry");
        assert_eq!(entry.look[0].hash, Some(5));
        assert_eq!(entry.look[0].shader.as_ref().and_then(|s| s.hash), Some(9));
        assert_eq!(entry.look[1].hash, None);
        let old: GalleryEntry = serde_json::from_str(
            r#"{"code":"a","name":"n","class":"titan","body":"male","views":0,"saves":0,"wears":0,"image":null,"author":null}"#,
        )
        .expect("old entry");
        assert!(old.look.is_empty());
    }
}
