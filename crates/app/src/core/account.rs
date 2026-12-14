//! Sign-in with Bungie and the import of a character's outfit, or of one of
//! its in-game loadouts (`/loadouts` lists them), from the navigation bar.
//! The session lives in a cookie the browser sends on its own; the app only
//! asks the server who is signed in, after hydration (server rendering is
//! the same for everyone).

use crate::core::outfit::{Body, Class, Editor, Payload};
use leptos::prelude::*;
use serde::Deserialize;

/// `GET /api/me`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Me {
    /// The server has Bungie credentials: sign-in can be offered.
    pub available: bool,
    pub signed_in: bool,
    #[serde(default)]
    pub display_name: Option<String>,
    /// Absent when Bungie did not answer.
    #[serde(default)]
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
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

    /// "2 hours ago", empty when unknown (and on the server, which has no
    /// clock worth showing).
    #[must_use]
    pub fn played(&self) -> String {
        self.last_played
            .as_deref()
            .and_then(seconds_since)
            .map(ago)
            .unwrap_or_default()
    }
}

/// Seconds from an ISO 8601 date to now, in the browser.
#[cfg(feature = "hydrate")]
fn seconds_since(iso: &str) -> Option<f64> {
    let then = js_sys::Date::parse(iso);
    (!then.is_nan()).then(|| (js_sys::Date::now() - then) / 1000.0)
}

#[cfg(not(feature = "hydrate"))]
fn seconds_since(_iso: &str) -> Option<f64> {
    None
}

/// "just now", "5 minutes ago", "3 days ago".
fn ago(seconds: f64) -> String {
    let (count, unit) = match seconds {
        s if s < 60.0 => return "just now".to_owned(),
        s if s < 3_600.0 => (s / 60.0, "minute"),
        s if s < 86_400.0 => (s / 3_600.0, "hour"),
        s if s < 7.0 * 86_400.0 => (s / 86_400.0, "day"),
        s if s < 60.0 * 86_400.0 => (s / (7.0 * 86_400.0), "week"),
        s => (s / (30.0 * 86_400.0), "month"),
    };
    let count = count.floor() as u64;
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

/// `GET /api/me/characters/{id}/outfit`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Imported {
    pub payload: Payload,
    /// What the catalog cannot show, one readable line each.
    pub skipped: Vec<String>,
}

/// What the import last did. Only the browser sets anything but `Quiet`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub enum Notice {
    Quiet,
    Busy,
    Imported(Vec<String>),
    /// Something the visitor asked for is done: the message says what.
    Done(String),
    Failed(String),
}

/// Who is signed in; `None` until the browser has asked. Provided by `App`.
#[derive(Debug, Clone, Copy)]
pub struct Session(pub RwSignal<Option<Me>>);

/// Whether the page was asked for with a session cookie (see
/// [`crate::core::api::SessionHint`]), the same on the server and once hydrated:
/// the signed-in layout can show before `/api/me` answers.
#[derive(Debug, Clone, Copy)]
pub struct LikelySignedIn(pub bool);

/// What the last import did, for the toast. Provided by `App`.
#[derive(Debug, Clone, Copy)]
pub struct ImportNotice(pub RwSignal<Notice>);

/// Provides [`Session`] and [`ImportNotice`], and asks who is signed in once
/// the page is hydrated.
pub fn provide() {
    let me = RwSignal::new(None::<Me>);
    provide_context(Session(me));
    let hint = SharedValue::new(|| {
        use_context::<crate::core::api::SessionHint>().is_some_and(|hint| hint.0)
    });
    provide_context(LikelySignedIn(hint.into_inner()));
    provide_context(ImportNotice(RwSignal::new(Notice::Quiet)));
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(found) = crate::core::api::client::me().await {
                me.set(Some(found));
            }
        });
    });
}

/// Reads the outfit of a character, or its loadout number `loadout`, and
/// loads it into `editor`; `notice` says how it went.
pub fn import(editor: Editor, id: String, loadout: Option<usize>, notice: RwSignal<Notice>) {
    #[cfg(feature = "hydrate")]
    {
        notice.set(Notice::Busy);
        leptos::task::spawn_local(async move {
            let found = match loadout {
                None => crate::core::api::client::character_outfit(&id).await,
                Some(index) => crate::core::api::client::read_loadout(&id, index).await,
            };
            match found {
                Ok(imported) => {
                    editor.load(&imported.payload);
                    notice.set(Notice::Imported(imported.skipped));
                }
                Err(message) => notice.set(Notice::Failed(message)),
            }
        });
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (editor, id, loadout, notice);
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
    fn says_how_long_ago() {
        assert_eq!(ago(10.0), "just now");
        assert_eq!(ago(60.0), "1 minute ago");
        assert_eq!(ago(2.0 * 3_600.0 + 5.0), "2 hours ago");
        assert_eq!(ago(3.0 * 86_400.0), "3 days ago");
        assert_eq!(ago(14.0 * 86_400.0), "2 weeks ago");
        assert_eq!(ago(90.0 * 86_400.0), "3 months ago");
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
