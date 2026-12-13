//! The outfits the signed-in visitor saved: which codes they are (to fill the
//! bookmark of a card), the toggle on a card, and `/saved`, the list.
//!
//! The set of codes is asked once, in the browser, when the session is known:
//! the pages (gallery, creator) are the same for everyone when the server
//! renders them, so the toggle appears after hydration and only for a
//! signed-in visitor. One request for all codes replaces a `saved` flag on
//! every card, which would make each gallery page depend on who reads it.

use std::collections::HashSet;

use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading, Page, SaveToggle};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use crate::{
    account::{ImportNotice, Me, Notice, Session},
    api::GalleryPage,
    gallery::Listing,
};

/// The codes the visitor saved; `None` until the browser has read them
/// (signed out, or not yet). Provided by `App` after the session.
#[derive(Debug, Clone, Copy)]
pub struct Saved {
    codes: RwSignal<Option<HashSet<String>>>,
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    notice: RwSignal<Notice>,
}

impl Saved {
    /// Whether the codes are known, so a toggle can be drawn.
    #[must_use]
    pub fn ready(self) -> bool {
        self.codes.with(Option::is_some)
    }

    #[must_use]
    pub fn contains(self, code: &str) -> bool {
        self.codes
            .with(|codes| codes.as_ref().is_some_and(|codes| codes.contains(code)))
    }

    fn set(self, code: &str, saved: bool) {
        self.codes.update(|codes| {
            if let Some(codes) = codes {
                if saved {
                    codes.insert(code.to_owned());
                } else {
                    codes.remove(code);
                }
            }
        });
    }

    /// Flips `code` now and tells the server; if it refuses, flips it back
    /// and says why.
    pub fn toggle(self, code: &str) {
        let saved = !self.contains(code);
        self.set(code, saved);
        #[cfg(feature = "hydrate")]
        {
            let code = code.to_owned();
            leptos::task::spawn_local(async move {
                if let Err(message) = crate::api::client::set_saved(&code, saved).await {
                    self.set(&code, !saved);
                    self.notice.set(Notice::Failed(message));
                }
            });
        }
    }
}

/// Provides [`Saved`], and reads the codes once the visitor is known to be
/// signed in. Needs the session and the notice of `account::provide`.
pub fn provide() {
    let Session(me) = expect_context();
    let ImportNotice(notice) = expect_context();
    let codes = RwSignal::new(None::<HashSet<String>>);
    provide_context(Saved { codes, notice });
    #[cfg(feature = "hydrate")]
    Effect::new(move |asked: Option<bool>| {
        if asked == Some(true) {
            return true;
        }
        if matches!(
            me.get(),
            Some(Me {
                signed_in: true,
                ..
            })
        ) {
            leptos::task::spawn_local(async move {
                if let Ok(found) = crate::api::client::saved_codes().await {
                    codes.set(Some(found.into_iter().collect()));
                }
            });
            return true;
        }
        false
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = me;
}

/// The bookmark of an outfit card: filled while the outfit is saved, and
/// nothing for a visitor who is not signed in.
#[component]
pub fn SaveOutfit(code: String) -> impl IntoView {
    let saved: Saved = expect_context();
    move || {
        let code = code.clone();
        saved.ready().then(|| {
            let toggled = code.clone();
            view! {
                <SaveToggle
                    saved=Signal::derive(move || saved.contains(&code))
                    on_toggle=Callback::new(move |()| saved.toggle(&toggled))
                    what="outfit"
                />
            }
        })
    }
}

/// `/saved`: the outfits the visitor saved, the last saved first. Read in
/// the browser, with the visitor's cookie.
#[component]
pub fn SavedPage() -> impl IntoView {
    let Session(me) = expect_context();
    let params = use_query_map();
    let page = Memo::new(move |_| {
        params.with(|params| {
            params
                .get("page")
                .and_then(|page| page.parse::<u64>().ok())
                .filter(|&page| page >= 1)
                .unwrap_or(1)
        })
    });
    let found = RwSignal::new(None::<Result<GalleryPage, String>>);
    // The page is read again when the page number changes, and once the
    // session is known: the list needs the browser's cookie.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let page = page.get();
        if matches!(
            me.get(),
            Some(Me {
                signed_in: true,
                ..
            })
        ) {
            leptos::task::spawn_local(async move {
                found.set(Some(crate::api::client::saved_page(page).await));
            });
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = page;
    view! {
        <Title text="Saved outfits — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Saved outfits — Destiny Fashion Lab"/>
        <Page class="gallery">
            <div class="gallery-head">
                <h1>"Saved outfits"</h1>
                <LinkButton href="/gallery" kind=ButtonKind::Pill>
                    "Browse the gallery"
                </LinkButton>
            </div>
            {move || match me.get() {
                None => view! { <Loading/> }.into_any(),
                Some(Me { available: false, .. }) => {
                    view! { <EmptyState title="Sign-in with Bungie is not set up on this site"/> }
                        .into_any()
                }
                Some(Me { signed_in: false, .. }) => {
                    view! {
                        <EmptyState title="Sign in to see your saved outfits">
                            <LinkButton href="/auth/bungie" kind=ButtonKind::Pill external=true>
                                "Sign in with Bungie"
                            </LinkButton>
                        </EmptyState>
                    }
                        .into_any()
                }
                Some(_) => {
                    match found.get() {
                        None => view! { <Loading/> }.into_any(),
                        Some(Err(message)) => view! { <EmptyState title=message/> }.into_any(),
                        Some(Ok(listing)) => {
                            let href = Callback::new(|page: u32| {
                                if page > 1 { format!("/saved?page={page}") } else { "/saved".to_owned() }
                            });
                            view! {
                                <Listing listing empty="Nothing saved yet" href>
                                    <p>"Use the bookmark on an outfit of the gallery to keep it here."</p>
                                </Listing>
                            }
                                .into_any()
                        }
                    }
                }
            }}
        </Page>
    }
}
