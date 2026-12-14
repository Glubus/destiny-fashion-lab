//! The account's end of the navigation bar (sign in, or the menu with the
//! characters to import), the character banners and the toast that says how
//! an import went.

use crate::core::account::{Character, ImportNotice, Me, Notice, Session, import};
use crate::{
    core::api::icon_url,
    core::outfit::ActiveEditor,
    pages::look::{ClassGlyph, hue},
};
use glubus_ui::{
    BannerTarget, ButtonKind, EmblemBanner, EmblemList, LinkButton, NoteKind, PageNote, Toast,
    ToastKind, UserMenu,
};
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate};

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
            <LinkButton href="/auth/bungie" kind=ButtonKind::PillCompact external=true>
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
            if crate::core::api::client::sign_out().await.is_ok() {
                open.set(false);
                me.set(Some(Me::signed_out()));
                notice.set(Notice::Quiet);
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = me;
    });

    let list = match characters {
        None => view! { <PageNote kind=NoteKind::Hint>"Bungie did not answer."</PageNote> }.into_any(),
        Some(list) if list.is_empty() => view! { <PageNote kind=NoteKind::Hint>"No character on this account."</PageNote> }.into_any(),
        Some(list) => view! {
            <EmblemList>
                {list.into_iter().map(|character| view! { <li><CharacterBanner character pick/></li> }).collect_view()}
            </EmblemList>
        }
        .into_any(),
    };
    let links = vec![
        ("Your loadouts".to_owned(), "/loadouts".to_owned()),
        ("Your outfits".to_owned(), "/me/outfits".to_owned()),
    ];
    view! {
        <UserMenu
            name
            open
            links
            action_label="Sign out"
            on_action=sign_out
            heading="Import a character"
        >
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
pub fn ImportToast() -> impl IntoView {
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
    let dismiss = Callback::new(move |()| notice.set(Notice::Quiet));
    move || match notice.get() {
        Notice::Quiet => ().into_any(),
        Notice::Busy => view! { <Toast>"Reading the outfit…"</Toast> }.into_any(),
        Notice::Done(message) => view! { <Toast on_dismiss=dismiss>{message}</Toast> }.into_any(),
        Notice::Failed(message) => {
            view! { <Toast kind=ToastKind::Alert on_dismiss=dismiss>{message}</Toast> }.into_any()
        }
        Notice::Imported(skipped) => {
            let note = if skipped.is_empty() {
                ""
            } else {
                "Not in the catalog:"
            };
            view! {
                <Toast on_dismiss=dismiss note items=skipped>
                    <p>"Outfit imported."</p>
                </Toast>
            }
            .into_any()
        }
    }
}
