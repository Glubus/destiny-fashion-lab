use serde::{Deserialize, Serialize};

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
    /// `helmet`, `arms`, `chest`, `legs`, `class_item` or `weapon`; absent
    /// where the place is not told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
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
    /// Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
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
