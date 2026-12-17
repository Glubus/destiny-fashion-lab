use serde::{Deserialize, Serialize};

use crate::outfit::Class;

/// Gallery order, as the API's `sort` parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
/// shows, and the outfits that carry one tag (a normalized one, see
/// [`crate::social::normalize_tag`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryQuery {
    pub sort: GallerySort,
    pub class: Option<Class>,
    pub page: u64,
    pub author: Option<i64>,
    #[serde(default)]
    pub tag: Option<String>,
}

impl Default for GalleryQuery {
    fn default() -> Self {
        Self {
            sort: GallerySort::default(),
            class: None,
            page: 1,
            author: None,
            tag: None,
        }
    }
}

impl GalleryQuery {
    /// Outfits per page.
    pub const PAGE_SIZE: u64 = 12;

    /// Reads the parameters of the `/gallery` URL (`sort`, `class`, `page`,
    /// `tag`); a missing or unknown value is the default.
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
        let tag = get("tag").and_then(|tag| crate::social::normalize_tag(&tag).ok());
        Self {
            sort,
            class,
            page,
            author: None,
            tag,
        }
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
        if let Some(tag) = &self.tag {
            params.push(format!("tag={tag}"));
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

    /// The same view of the outfits with another tag (`None`: all), back on
    /// the first page.
    #[must_use]
    pub fn with_tag(self, tag: Option<String>) -> Self {
        Self {
            tag,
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
            tag: None,
        };
        assert_eq!(query.href(), "/gallery?sort=popular&class=warlock&page=3");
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
                "tag" => "!".to_owned(),
                _ => "nonsense".to_owned(),
            })
        });
        assert_eq!(junk, GalleryQuery::default());
        assert_eq!(junk.href(), "/gallery");
        // One creator's outfits live at their own page.
        let creator = query.clone().with_author(Some(7));
        assert_eq!(creator.href(), "/creator/7?sort=popular&class=warlock");
        // Changing the order, the class or the tag goes back to the first page.
        assert_eq!(query.clone().with_sort(GallerySort::Recent).page, 1);
        assert_eq!(query.clone().with_class(None).page, 1);
        let tagged = query.with_tag(Some("iron-banner".to_owned()));
        assert_eq!(tagged.page, 1);
        assert_eq!(
            tagged.href(),
            "/gallery?sort=popular&class=warlock&tag=iron-banner"
        );
    }
}
