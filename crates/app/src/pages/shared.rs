//! The pages that show one outfit from the address alone, and the 404: `/o/:code`
//! (a stored outfit) and `/look/:link` (one the link holds), with the tags that
//! make a link preview.

use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading, Page};
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use leptos_router::hooks::use_params_map;

use crate::{
    core::{
        api,
        outfit::{self, Editor},
    },
    pages::{SITE_NAME, editor::EditorView},
};

/// A saved outfit, from its share link. Rendered once loaded so that its
/// `og:` tags are in the first HTML.
#[component]
pub fn Shared() -> impl IntoView {
    let params = use_params_map();
    let code = move || params.read().get("code").unwrap_or_default();
    let loader = api::outfit_loader();
    let outfit = Resource::new(code, loader);
    let origin = Resource::new(|| (), api::origin_loader());
    view! {
        <Suspense fallback=|| view! { <Loading/> }>
            {move || Suspend::new(async move {
                let origin = origin.await;
                match outfit.await {
                    Some(shared) => {
                        let title = format!("{} — {SITE_NAME}", shared.name);
                        let description = describe(&shared.payload);
                        view! {
                            <Title text=title.clone()/>
                            <Meta property="og:title" content=title.clone()/>
                            <Meta property="og:description" content=description/>
                            <PreviewTags
                                path=format!("/o/{}", shared.code)
                                image=shared.image.clone()
                                origin
                            />
                            <ItemPreloads payload=shared.payload.clone()/>
                            <EditorView
                                editor=Editor::new(Some(&shared.payload))
                                saved=Some(shared.code)
                                title=shared.name
                            />
                        }
                            .into_any()
                    }
                    None => view! { <NotFound/> }.into_any(),
                }
            })}
        </Suspense>
    }
}

/// An outfit that is not stored, from the link that holds it. The server
/// decodes it, checks it against the catalog and counts nothing; a link it
/// refuses is a page that does not exist.
#[component]
pub fn Look() -> impl IntoView {
    let params = use_params_map();
    let link = move || params.read().get("link").unwrap_or_default();
    let loader = api::look_loader();
    let payload = Resource::new(link, loader);
    let origin = Resource::new(|| (), api::origin_loader());
    view! {
        <Suspense fallback=|| view! { <Loading/> }>
            {move || Suspend::new(async move {
                let origin = origin.await;
                match payload.await {
                    Some(payload) => {
                        let title = format!(
                            "{} {} outfit — {SITE_NAME}",
                            payload.body.label(),
                            payload.class.label(),
                        );
                        view! {
                            <Title text=title.clone()/>
                            <Meta property="og:title" content=title/>
                            <Meta property="og:description" content=describe(&payload)/>
                            // Any link is a page: search engines have no use for them.
                            <Meta name="robots" content="noindex"/>
                            <PreviewTags path=format!("/look/{}", link()) image=None origin/>
                            <ItemPreloads payload=payload.clone()/>
                            <EditorView editor=Editor::new(Some(&payload)) saved=None/>
                        }
                            .into_any()
                    }
                    None => view! { <NotFound/> }.into_any(),
                }
            })}
        </Suspense>
    }
}

/// "Male Titan · 3 pieces": what an outfit is, in a line.
fn describe(payload: &outfit::Payload) -> String {
    let pieces = payload.slots.len();
    format!(
        "{} {} · {pieces} {}",
        payload.body.label(),
        payload.class.label(),
        if pieces == 1 { "piece" } else { "pieces" },
    )
}

/// Starts the requests for the outfit's items with the page, while its
/// wasm downloads, instead of once it runs.
#[component]
fn ItemPreloads(payload: outfit::Payload) -> impl IntoView {
    payload
        .shown_items()
        .into_iter()
        .map(|hash| {
            view! {
                <Link
                    rel="preload"
                    as_="fetch"
                    crossorigin="anonymous"
                    href=format!("/api/items/{hash}")
                />
            }
        })
        .collect_view()
}

/// The tags link previews are made of: where the page is (`path` on the
/// site), and its image, a path on the site too (a large card with one, a
/// small one without). `origin` makes the URLs absolute, which crawlers
/// need.
#[component]
fn PreviewTags(path: String, image: Option<String>, origin: String) -> impl IntoView {
    let image = image.map(|path| format!("{origin}{path}"));
    let card = if image.is_some() {
        "summary_large_image"
    } else {
        "summary"
    };
    view! {
        <Meta property="og:type" content="website"/>
        <Meta property="og:url" content=format!("{origin}{path}")/>
        <Meta name="twitter:card" content=card/>
        {image
            .map(|image| {
                view! {
                    <Meta property="og:image" content=image/>
                    <Meta property="og:image:width" content="1200"/>
                    <Meta property="og:image:height" content="630"/>
                }
            })}
    }
}

/// Served with a 404 status: an unknown route, outfit code or link.
#[component]
pub fn NotFound() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(http::StatusCode::NOT_FOUND);
    }
    view! {
        <Page>
            <EmptyState title="Nothing here">
                <p>"This page does not exist."</p>
                <LinkButton href="/editor" kind=ButtonKind::Secondary>
                    "Open the editor"
                </LinkButton>
            </EmptyState>
        </Page>
    }
}
