//! `/saved`, the list of what the visitor saved, and the bookmark on a card.

use crate::gallery::Listing;
use dfl_types::{account::Me, gallery::GalleryPage};
use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading, Page, PageHead, SaveToggle};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;
use state::account::Session;
use state::saved::Saved;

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
                found.set(Some(server_fns::saved_page(page).await.map_err(|error| {
                    state::text::explain(&error, state::text::Action::ReadSaved)
                })));
            });
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = page;
    view! {
        <Title text="Saved outfits — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Saved outfits — Destiny Fashion Lab"/>
        <Page class="gallery">
            <PageHead title="Saved outfits">
                <LinkButton href="/gallery" kind=ButtonKind::Pill>
                    "Browse the gallery"
                </LinkButton>
            </PageHead>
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
