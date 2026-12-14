//! Who is signed in, and what a character of the account wears.

use crate::outfit::{Body, Class, Payload};
use serde::{Deserialize, Serialize};

/// `GET /api/me`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Me {
    /// The server has Bungie credentials: sign-in can be offered.
    pub available: bool,
    pub signed_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Absent when Bungie did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characters: Option<Vec<Character>>,
}

impl Me {
    /// The state right after signing out.
    #[must_use]
    pub fn signed_out() -> Self {
        Self {
            available: true,
            signed_in: false,
            display_name: None,
            characters: None,
        }
    }
}

/// A character of the signed-in account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    pub class: Class,
    pub body: Body,
    pub light: i32,
    /// Bungie paths, shown like item icons.
    #[serde(default)]
    pub emblem_path: Option<String>,
    #[serde(default)]
    pub emblem_background_path: Option<String>,
    /// ISO 8601.
    #[serde(default)]
    pub last_played: Option<String>,
}

impl Character {
    /// "Female Hunter".
    #[must_use]
    pub fn title(&self) -> String {
        format!("{} {}", self.body.label(), self.class.label())
    }
}

/// `GET /api/me/characters/{id}/outfit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Imported {
    pub payload: Payload,
    /// What the catalog cannot show, one readable line each.
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_server_answers() {
        let signed_out: Me =
            serde_json::from_str(r#"{"available":true,"signed_in":false}"#).expect("signed out");
        assert_eq!(signed_out, Me::signed_out());

        let signed_in: Me = serde_json::from_str(
            r#"{"available":true,"signed_in":true,"display_name":"Saint#0042","characters":[
                {"id":"1","class":"hunter","body":"female","light":2010,
                 "emblem_path":"/e.jpg","emblem_background_path":"/b.jpg",
                 "last_played":"2026-12-10T20:00:00Z"}]}"#,
        )
        .expect("signed in");
        let characters = signed_in.characters.expect("characters");
        assert_eq!(characters[0].title(), "Female Hunter");
        assert_eq!(
            characters[0].emblem_background_path.as_deref(),
            Some("/b.jpg")
        );
    }

    #[test]
    fn reads_an_imported_outfit() {
        let imported: Imported = serde_json::from_str(
            r#"{"payload":{"v":1,"class":"titan","body":"male",
                "slots":{"helmet":{"item":1,"ornament":2,"shader":3}},
                "weapon":{"item":4}},
                "skipped":["Leg armor: this armor is not in the catalog"]}"#,
        )
        .expect("imported outfit");
        assert_eq!(imported.payload.slots.len(), 1);
        assert_eq!(imported.skipped.len(), 1);
    }
}
