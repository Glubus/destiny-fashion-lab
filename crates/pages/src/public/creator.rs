//! `/creator/:id`: one creator's listed outfits, as the gallery shows them.
//! The creator's name comes with their outfits, so an account with none
//! listed has no name here: this page never tells who an account is.

use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading, Page, PageHead};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_params_map, use_query_map};

use dfl_types::query::gallery::GalleryQuery;

use crate::{
    SITE_NAME,
    public::gallery::{Filters, Listing},
};

#[component]
pub fn Creator() -> impl IntoView {
    let params = use_params_map();
    let author = Memo::new(move |_| {
        params
            .read()
            .get("id")
            .and_then(|id| id.parse::<i64>().ok())
    });
    move || match author.get() {
        Some(author) => view! { <CreatorOutfits author/> }.into_any(),
        None => view! {
            <Page class="gallery">
                <EmptyState title="No such creator">
                    <LinkButton href="/gallery" kind=ButtonKind::Secondary>
                        "Open the gallery"
                    </LinkButton>
                </EmptyState>
            </Page>
        }
        .into_any(),
    }
}

#[component]
fn CreatorOutfits(author: i64) -> impl IntoView {
    let params = use_query_map();
    let query = Memo::new(move |_| {
        params.with(|params| GalleryQuery {
            author: Some(author),
            ..GalleryQuery::from_params(|key| params.get(key))
        })
    });
    let page = Resource::new(
        move || query.get(),
        |query| async move { server_fns::gallery(query).await.ok() },
    );
    view! {
        <Page class="gallery">
            <Suspense fallback=|| view! { <Loading/> }>
                {move || {
                    let query = query.get();
                    Suspend::new(async move {
                        let Some(listing) = page.await else {
                            return view! { <EmptyState title="The gallery is unavailable"/> }
                                .into_any();
                        };
                        let name = listing
                            .items
                            .iter()
                            .find_map(|entry| entry.author.clone())
                            .unwrap_or_else(|| "Creator".to_owned());
                        let title = format!("{name} — {SITE_NAME}");
                        let paged = query.clone();
                        let href = Callback::new(move |page: u32| {
                            paged.clone().with_page(u64::from(page)).href()
                        });
                        let filters = query.clone();
                        view! {
                            <Title text=title.clone()/>
                            <Meta property="og:title" content=title/>
                            <Meta
                                property="og:description"
                                content=format!("Destiny 2 outfits by {name}, in 3D.")
                            />
                            <PageHead title=name>
                                <LinkButton href="/gallery" kind=ButtonKind::Pill>
                                    "Open the gallery"
                                </LinkButton>
                            </PageHead>
                            <Filters query=filters classes=false/>
                            <Listing listing empty="No outfits listed by this creator yet" href/>
                        }
                            .into_any()
                    })
                }}
            </Suspense>
        </Page>
    }
}
