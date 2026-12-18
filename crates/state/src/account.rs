//! Sign-in with Bungie and the import of a character's outfit, or of one of
//! its in-game loadouts (`/loadouts` lists them), from the navigation bar.
//! The session lives in a cookie the browser sends on its own; the app only
//! asks the server who is signed in, after hydration (server rendering is
//! the same for everyone).

use crate::outfit::Editor;
use dfl_types::account::{Character, Me};
use leptos::prelude::*;

/// "2 hours ago": when `character` last played, empty when unknown (and on
/// the server, which has no clock worth showing).
#[must_use]
pub fn played(character: &Character) -> String {
    character
        .last_played
        .as_deref()
        .and_then(seconds_since)
        .map(ago)
        .unwrap_or_default()
}

/// An RFC 3339 time in words: "2 hours ago". The date it names where the
/// browser's clock cannot read it, and on the server, which has no clock
/// worth showing.
#[must_use]
pub fn when(iso: &str) -> String {
    seconds_since(iso)
        .map(ago)
        .unwrap_or_else(|| iso.get(..10).unwrap_or(iso).to_owned())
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
#[must_use]
pub fn ago(seconds: f64) -> String {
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

impl Session {
    /// Whether the visitor is known to be signed in.
    #[must_use]
    pub fn signed_in(self) -> bool {
        self.0
            .with(|me| matches!(me, Some(Me { signed_in: true, .. })))
    }
}

/// Whether the page was asked for with a session cookie (see
/// [`crate::api::SessionHint`]), the same on the server and once hydrated:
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
    let hint =
        SharedValue::new(|| use_context::<crate::api::SessionHint>().is_some_and(|hint| hint.0));
    provide_context(LikelySignedIn(hint.into_inner()));
    provide_context(ImportNotice(RwSignal::new(Notice::Quiet)));
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(found) = server_fns::me().await {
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
                None => server_fns::character_outfit(id)
                    .await
                    .map_err(|error| crate::text::explain(&error, crate::text::Action::ReadBungie)),
                Some(index) => crate::api::read_loadout(&id, index).await,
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
    fn says_how_long_ago() {
        assert_eq!(ago(10.0), "just now");
        assert_eq!(ago(60.0), "1 minute ago");
        assert_eq!(ago(2.0 * 3_600.0 + 5.0), "2 hours ago");
        assert_eq!(ago(3.0 * 86_400.0), "3 days ago");
        assert_eq!(ago(14.0 * 86_400.0), "2 weeks ago");
        assert_eq!(ago(90.0 * 86_400.0), "3 months ago");
    }
}
