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
    /// Words to look for in names, tags and creators (the `q` parameter),
    /// with their spaces single and at most [`Self::SEARCH_LEN`] characters.
    #[serde(default)]
    pub search: Option<String>,
}

impl Default for GalleryQuery {
    fn default() -> Self {
        Self {
            sort: GallerySort::default(),
            class: None,
            page: 1,
            author: None,
            tag: None,
            search: None,
        }
    }
}

/// `text` with everything but the unreserved characters percent-encoded,
/// for the value of a URL parameter.
fn percent_encoded(text: &str) -> String {
    use std::fmt::Write as _;

    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

impl GalleryQuery {
    /// Outfits per page.
    pub const PAGE_SIZE: u64 = 12;
    /// Longest search, in characters.
    pub const SEARCH_LEN: usize = 40;

    /// `text` as a search: its words single-spaced and cut to
    /// [`Self::SEARCH_LEN`] characters; `None` when it has none.
    #[must_use]
    pub fn normalize_search(text: &str) -> Option<String> {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let cut = words
            .chars()
            .take(Self::SEARCH_LEN)
            .collect::<String>()
            .trim_end()
            .to_owned();
        (!cut.is_empty()).then_some(cut)
    }

    /// Reads the parameters of the `/gallery` URL (`sort`, `class`, `page`,
    /// `tag`, `q`); a missing or unknown value is the default.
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
        let search = get("q").and_then(|text| Self::normalize_search(&text));
        Self {
            sort,
            class,
            page,
            author: None,
            tag,
            search,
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
        if let Some(search) = &self.search {
            params.push(format!("q={}", percent_encoded(search)));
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

    /// The same view of what `text` finds (`None`: everything), back on the
    /// first page.
    #[must_use]
    pub fn with_search(self, search: Option<String>) -> Self {
        Self {
            search,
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
            search: None,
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
                "q" => "  ".to_owned(),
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

    #[test]
    fn a_search_is_cleaned_and_survives_the_url() {
        assert_eq!(
            GalleryQuery::normalize_search("  iron \t banner "),
            Some("iron banner".to_owned())
        );
        assert_eq!(GalleryQuery::normalize_search("   "), None);
        assert_eq!(
            GalleryQuery::normalize_search(&"é".repeat(60)).map(|s| s.chars().count()),
            Some(40)
        );
        let query = GalleryQuery::default().with_search(Some("#iron & @Osef".to_owned()));
        assert_eq!(query.href(), "/gallery?q=%23iron%20%26%20%40Osef");
        let back =
            GalleryQuery::from_params(|key| (key == "q").then(|| "  #iron   & @Osef ".to_owned()));
        assert_eq!(back, query);
    }
}
