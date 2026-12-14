//! Leptos editor of Destiny Fashion Lab: rendered by the server
//! (`ssr` feature), hydrated in the browser (`hydrate` feature, which also
//! brings the 3D viewer).

pub mod account;
pub mod api;
mod creator;
mod editor;
mod editor_page;
mod gallery;
mod glyphs;
mod landing;
pub mod link;
mod loadouts;
mod look;
pub mod motion;
mod my_outfits;
mod navbar;
pub mod outfit;
mod owned;
pub mod pose;
mod pose_panel;
mod saved;
mod share;
mod stage;
#[cfg(feature = "ssr")]
pub mod style;
mod thumbnails;
pub mod touch;
mod wear;

use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading, Page, SiteFooter};
use leptos::prelude::*;
use leptos_meta::{Link, Meta, MetaTags, Title, provide_meta_context};
use leptos_router::{
    SsrMode,
    components::{Route, Router, Routes},
    hooks::use_params_map,
    path,
};

use crate::{
    account::ImportToast, creator::Creator, editor::EditorView, editor_page::EditorPage,
    gallery::Gallery, landing::Landing, loadouts::LoadoutsPage, my_outfits::MyOutfitsPage,
    navbar::NavBar, outfit::Editor, saved::SavedPage,
};

const SITE_NAME: &str = "Destiny Fashion Lab";
/// Where the source code is published.
const SOURCE_URL: &str = "https://github.com/Glubus/destiny-fashion-lab";

/// The HTML document around the app; `stylesheet` is where the site's one
/// sheet is served (`style::BUNDLE`).
pub fn shell(options: LeptosOptions, stylesheet: &'static str) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <link rel="stylesheet" href=stylesheet/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    provide_context(outfit::ActiveEditor(RwSignal::new(None)));
    account::provide();
    saved::provide();
    owned::provide();
    view! {
        <Title text=SITE_NAME/>
        <Router>
            <NavBar/>
            <main id="content" class="route">
                <Routes fallback=|| view! { <NotFound/> }>
                    <Route path=path!("") view=Landing/>
                    <Route path=path!("/editor") view=EditorPage/>
                    <Route path=path!("/o/:code") view=Shared ssr=SsrMode::Async/>
                    <Route path=path!("/look/:link") view=Look ssr=SsrMode::Async/>
                    <Route path=path!("/gallery") view=Gallery ssr=SsrMode::Async/>
                    <Route path=path!("/loadouts") view=LoadoutsPage/>
                    <Route path=path!("/saved") view=SavedPage/>
                    <Route path=path!("/me/outfits") view=MyOutfitsPage/>
                    <Route path=path!("/creator/:id") view=Creator ssr=SsrMode::Async/>
                </Routes>
            </main>
            <SiteFooter>
                <p><a href=SOURCE_URL rel="noopener" target="_blank">"Source code on GitHub"</a>" · GPL-3.0"</p>
                <p>"Not affiliated with Bungie. Destiny 2 and its content are trademarks and copyrights of Bungie, Inc."</p>
            </SiteFooter>
            <ImportToast/>
        </Router>
    }
}

/// A saved outfit, from its share link. Rendered once loaded so that its
/// `og:` tags are in the first HTML.
#[component]
fn Shared() -> impl IntoView {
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
fn Look() -> impl IntoView {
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
fn NotFound() -> impl IntoView {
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
