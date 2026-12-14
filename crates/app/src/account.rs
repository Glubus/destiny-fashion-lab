//! Sign-in with Bungie and the import of a character's outfit, or of one of
//! its in-game loadouts (`/loadouts` lists them), from the navigation bar.
//! The session lives in a cookie the browser sends on its own; the app only
//! asks the server who is signed in, after hydration (server rendering is
//! the same for everyone).

use glubus_ui::{BannerTarget, ButtonKind, EmblemBanner, LinkButton, UserMenu};
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate};
use serde::Deserialize;

use crate::{
    api::icon_url,
    look::{ClassGlyph, hue},
    outfit::{ActiveEditor, Body, Class, Editor, Payload},
};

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
            if let Ok(found) = crate::api::client::me().await {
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
                None => crate::api::client::character_outfit(&id).await,
                Some(index) => crate::loadouts::read_loadout(&id, index).await,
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

/// The right end of the navigation bar: "Sign in with Bungie", or the
/// account menu with the characters to import. Nothing when the server has
/// no Bungie credentials.
#[component]
pub fn AccountTools() -> impl IntoView {
    let Session(me) = expect_context();
    move || match me.get() {
        Some(Me {
            available: true,
            signed_in: false,
            ..
        }) => view! {
            <LinkButton href="/auth/bungie" kind=ButtonKind::Pill external=true>
                "Sign in with Bungie"
            </LinkButton>
        }
        .into_any(),
        Some(Me {
            available: true,
            signed_in: true,
            display_name,
            characters,
        }) => view! { <AccountMenu name=display_name.unwrap_or_default() characters/> }.into_any(),
        _ => ().into_any(),
    }
}

#[component]
fn AccountMenu(name: String, characters: Option<Vec<Character>>) -> impl IntoView {
    let Session(me) = expect_context();
    let ImportNotice(notice) = expect_context();
    let ActiveEditor(active) = expect_context();
    let navigate = use_navigate();
    let open = RwSignal::new(false);
    // The menu stays put through a navigation it started: close it.
    let location = use_location();
    Effect::new(move |_| {
        location.pathname.track();
        open.set(false);
    });

    // Into the editor on screen, else to the editor, which imports on load.
    let pick = Callback::new(move |id: String| {
        open.set(false);
        match active.get_untracked() {
            Some(editor) => import(editor, id, None, notice),
            None => navigate(&format!("/editor?import={id}"), Default::default()),
        }
    });
    let sign_out = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        leptos::task::spawn_local(async move {
            if crate::api::client::sign_out().await.is_ok() {
                open.set(false);
                me.set(Some(Me::signed_out()));
                notice.set(Notice::Quiet);
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = me;
    });

    let list = match characters {
        None => view! { <p class="menu-hint">"Bungie did not answer."</p> }.into_any(),
        Some(list) if list.is_empty() => view! { <p class="menu-hint">"No character on this account."</p> }.into_any(),
        Some(list) => view! {
            <ul class="menu-characters">
                {list.into_iter().map(|character| view! { <li><CharacterBanner character pick/></li> }).collect_view()}
            </ul>
        }
        .into_any(),
    };
    let links = vec![
        ("Your loadouts".to_owned(), "/loadouts".to_owned()),
        ("Your outfits".to_owned(), "/me/outfits".to_owned()),
    ];
    view! {
        <UserMenu name open links action_label="Sign out" on_action=sign_out>
            <h2 class="menu-title">"Import a character"</h2>
            {list}
        </UserMenu>
    }
}

/// A character as a banner. `pick` gets its id; the banner is a link to the
/// editor when `pick` is `None`.
#[component]
pub fn CharacterBanner(
    character: Character,
    #[prop(optional)] pick: Option<Callback<String>>,
    #[prop(optional)] tall: bool,
) -> impl IntoView {
    let title = character.title();
    let detail = character.played();
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!("Last played {detail}")
    };
    let image = character.emblem_background_path.as_deref().map(icon_url);
    let class = character.class;
    let id = character.id;
    let glyph = view! { <ClassGlyph class/> };
    match pick {
        Some(pick) => view! {
            <EmblemBanner
                title
                detail
                value=character.light.to_string()
                image
                hue=hue(class)
                tall
                target=BannerTarget::Button {
                    on_click: Callback::new(move |()| pick.run(id.clone())),
                    selected: None,
                    disabled: Signal::stored(false),
                }
            >
                {glyph}
            </EmblemBanner>
        }
        .into_any(),
        None => view! {
            <EmblemBanner
                title
                detail
                value=character.light.to_string()
                image
                hue=hue(class)
                tall
                target=BannerTarget::Link(format!("/editor?import={id}"))
            >
                {glyph}
            </EmblemBanner>
        }
        .into_any(),
    }
}

/// The import's outcome, for a few seconds at the bottom of the page:
/// the items the catalog could not show, or what went wrong.
#[component]
pub fn Toast() -> impl IntoView {
    let ImportNotice(notice) = expect_context();
    #[cfg(feature = "hydrate")]
    Effect::new(move |timer: Option<Option<i32>>| {
        if let Some(Some(handle)) = timer {
            glubus_ui::clear_timer(handle);
        }
        let wait = match notice.get() {
            Notice::Imported(skipped) if skipped.is_empty() => 2_500,
            Notice::Imported(_) => 9_000,
            Notice::Done(_) => 3_500,
            Notice::Failed(_) => 7_000,
            Notice::Quiet | Notice::Busy => return None,
        };
        Some(glubus_ui::after(wait, move || notice.set(Notice::Quiet)))
    });
    move || {
        match notice.get() {
        Notice::Quiet => ().into_any(),
        Notice::Busy => view! { <p class="toast" role="status">"Reading the outfit…"</p> }.into_any(),
        Notice::Done(message) => view! {
            <p class="toast" role="status" on:click=move |_| notice.set(Notice::Quiet)>
                {message}
            </p>
        }
        .into_any(),
        Notice::Failed(message) => view! {
            <p class="toast error" role="alert" on:click=move |_| notice.set(Notice::Quiet)>
                {message}
            </p>
        }
        .into_any(),
        Notice::Imported(skipped) => view! {
            <div class="toast" role="status" on:click=move |_| notice.set(Notice::Quiet)>
                <p>"Outfit imported."</p>
                {(!skipped.is_empty())
                    .then(|| {
                        view! {
                            <p class="toast-note">"Not in the catalog:"</p>
                            <ul>{skipped.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}</ul>
                        }
                    })}
            </div>
        }
        .into_any(),
    }
    }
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
