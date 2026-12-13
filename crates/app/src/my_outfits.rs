//! `/me/outfits`: the outfits the signed-in visitor made, listed or not,
//! each with a button to delete it, and the "Delete" action of an outfit's
//! own page. Read in the browser, with the visitor's cookie.

use glubus_ui::{
    ActionButton, ButtonKind, ConfirmDialog, EmptyState, LinkButton, Loading, Page, Pager,
};
use leptos::{portal::Portal, prelude::*};
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

use crate::{
    account::{ImportNotice, LikelySignedIn, Me, Notice, Session},
    api::GalleryEntry,
    gallery::{Card, Manage},
};

const TITLE: &str = "Your outfits — Destiny Fashion Lab";

/// An outfit of `GET /api/me/outfits`: a gallery entry that says whether the
/// gallery shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyOutfit {
    #[serde(flatten)]
    pub entry: GalleryEntry,
    pub listed: bool,
}

/// One page of `GET /api/me/outfits`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyOutfitsPage {
    pub items: Vec<MyOutfit>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

/// What the confirmation asks.
fn question(name: &str) -> String {
    format!("Delete “{name}”? This removes it for everyone who saved it.")
}

/// Deletes the outfit `code` and says how it went in the toast; `finished`
/// is then called with whether it worked. `busy` is on meanwhile.
fn delete(
    code: String,
    name: String,
    notice: RwSignal<Notice>,
    busy: RwSignal<bool>,
    finished: Callback<bool>,
) {
    #[cfg(feature = "hydrate")]
    {
        busy.set(true);
        leptos::task::spawn_local(async move {
            let result = crate::api::client::delete_outfit(&code).await;
            busy.set(false);
            let ok = result.is_ok();
            match result {
                Ok(()) => notice.set(Notice::Done(format!("Deleted “{name}”."))),
                Err(message) => notice.set(Notice::Failed(message)),
            }
            finished.run(ok);
        });
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (code, name, notice, busy, finished);
}

fn sign_in_prompt() -> AnyView {
    view! {
        <EmptyState title="Sign in to see your outfits">
            <LinkButton href="/auth/bungie" kind=ButtonKind::Pill external=true>
                "Sign in with Bungie"
            </LinkButton>
        </EmptyState>
    }
    .into_any()
}

#[component]
pub fn MyOutfitsPage() -> impl IntoView {
    let Session(me) = expect_context();
    let LikelySignedIn(likely) = expect_context();
    let ImportNotice(notice) = expect_context();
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
    let found = RwSignal::new(None::<Result<MyOutfitsPage, String>>);
    // Bumped after a deletion, to read the page again: the pager and the
    // count change with it.
    let refresh = RwSignal::new(0_u32);
    // The outfit the confirmation is about: its code and its name.
    let pending = RwSignal::new(None::<(String, String)>);
    let busy = RwSignal::new(false);
    #[cfg(feature = "hydrate")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            let page = page.get();
            refresh.track();
            if matches!(
                me.get(),
                Some(Me {
                    signed_in: true,
                    ..
                })
            ) {
                let navigate = navigate.clone();
                leptos::task::spawn_local(async move {
                    let result = crate::api::client::my_outfits_page(page).await;
                    // The last outfit of a page went: the one before it.
                    if page > 1 && matches!(&result, Ok(read) if read.items.is_empty()) {
                        navigate(&href(page - 1), Default::default());
                        return;
                    }
                    found.set(Some(result));
                });
            }
        });
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (page, refresh);

    let deleted = Callback::new(move |ok: bool| {
        let code = pending.get_untracked().map(|(code, _)| code);
        pending.set(None);
        if let (true, Some(code)) = (ok, code) {
            found.update(|found| {
                if let Some(Ok(read)) = found {
                    read.items.retain(|outfit| outfit.entry.code != code);
                }
            });
            refresh.update(|count| *count += 1);
        }
    });
    let confirm = Callback::new(move |()| {
        if let Some((code, name)) = pending.get_untracked() {
            delete(code, name, notice, busy, deleted);
        }
    });
    view! {
        <Title text=TITLE/>
        <Meta property="og:title" content=TITLE/>
        <Page class="gallery">
            <div class="gallery-head">
                <h1>"Your outfits"</h1>
                <LinkButton href="/editor" kind=ButtonKind::Pill>
                    "New outfit"
                </LinkButton>
            </div>
            {move || match me.get() {
                None if !likely => sign_in_prompt(),
                None => view! { <Loading/> }.into_any(),
                Some(Me { available: false, .. }) => {
                    view! { <EmptyState title="Sign-in with Bungie is not set up on this site"/> }
                        .into_any()
                }
                Some(Me { signed_in: false, .. }) => sign_in_prompt(),
                Some(_) => {
                    match found.get() {
                        None => view! { <Loading/> }.into_any(),
                        Some(Err(message)) => view! { <EmptyState title=message/> }.into_any(),
                        Some(Ok(listing)) => view! { <Outfits listing pending/> }.into_any(),
                    }
                }
            }}
            {move || {
                pending
                    .get()
                    .map(|(_, name)| {
                        view! {
                            <ConfirmDialog
                                message=question(&name)
                                confirm="Delete"
                                busy
                                on_confirm=confirm
                                on_cancel=Callback::new(move |()| {
                                    if !busy.get_untracked() {
                                        pending.set(None);
                                    }
                                })
                            />
                        }
                    })
            }}
        </Page>
    }
}

/// The address of a page of `/me/outfits`.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn href(page: u64) -> String {
    if page > 1 {
        format!("/me/outfits?page={page}")
    } else {
        "/me/outfits".to_owned()
    }
}

/// The cards of a page, and its pager. The trash button of a card opens
/// the confirmation about it (`pending`).
#[component]
fn Outfits(listing: MyOutfitsPage, pending: RwSignal<Option<(String, String)>>) -> impl IntoView {
    if listing.items.is_empty() {
        return view! {
            <EmptyState title="You have not saved an outfit while signed in yet">
                <LinkButton href="/editor" kind=ButtonKind::Secondary>
                    "Open the editor"
                </LinkButton>
            </EmptyState>
        }
        .into_any();
    }
    let MyOutfitsPage {
        items,
        page,
        total_pages,
        ..
    } = listing;
    view! {
        <div class="outfit-grid">
            {items
                .into_iter()
                .map(|MyOutfit { entry, listed }| {
                    let target = (entry.code.clone(), entry.name.clone());
                    let manage = Manage {
                        listed,
                        on_delete: Callback::new(move |()| pending.set(Some(target.clone()))),
                    };
                    view! { <Card entry manage/> }
                })
                .collect_view()}
        </div>
        <Pager
            page=u32::try_from(page).unwrap_or(1)
            pages=u32::try_from(total_pages).unwrap_or(1)
            href=Callback::new(|page: u32| href(u64::from(page)))
        />
    }
    .into_any()
}

/// The "Delete" action of an outfit's own page: there only when the visitor
/// made the outfit, and, once confirmed, it takes them to `/me/outfits`.
#[component]
pub fn DeleteOutfit(code: String, name: String) -> impl IntoView {
    let Session(me) = expect_context();
    let ImportNotice(notice) = expect_context();
    let code = StoredValue::new(code);
    let name = StoredValue::new(name);
    let mine = RwSignal::new(false);
    let open = RwSignal::new(false);
    let busy = RwSignal::new(false);
    // Whose it is is asked once, when the visitor is known to be signed in.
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
                if let Ok(codes) = crate::api::client::my_outfit_codes().await {
                    mine.set(code.with_value(|code| codes.contains(code)));
                }
            });
            return true;
        }
        false
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = me;
    #[cfg(feature = "hydrate")]
    let navigate = leptos_router::hooks::use_navigate();
    let finished = Callback::new(move |ok: bool| {
        open.set(false);
        #[cfg(feature = "hydrate")]
        if ok {
            navigate("/me/outfits", Default::default());
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = ok;
    });
    let confirm = Callback::new(move |()| {
        delete(code.get_value(), name.get_value(), notice, busy, finished);
    });
    view! {
        <Show when=move || mine.get()>
            <ActionButton on_press=Callback::new(move |()| open.set(true))>"Delete"</ActionButton>
        </Show>
        {move || {
            open.get()
                .then(|| {
                    // Out of the stage bar, whose stacking would put it under the page's header.
                    view! {
                        <Portal>
                            <ConfirmDialog
                                message=question(&name.get_value())
                                confirm="Delete"
                                busy
                                on_confirm=confirm
                                on_cancel=Callback::new(move |()| {
                                    if !busy.get_untracked() {
                                        open.set(false);
                                    }
                                })
                            />
                        </Portal>
                    }
                })
        }}
    }
}
