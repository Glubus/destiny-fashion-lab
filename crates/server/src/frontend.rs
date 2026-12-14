//! Serves the Leptos editor: server rendering of the app's routes and the
//! wasm bundle built by `cargo leptos build` under `/pkg`.

use std::{path::Path, sync::Arc};

use axum::{
    Router,
    http::{header, request::Parts},
};
use leptos::prelude::{LeptosOptions, provide_context, use_context};
use leptos_axum::{LeptosRoutes, generate_route_list};
use loco_rs::prelude::*;
use state::api::{GalleryQuery, GallerySource, LookSource, OutfitSource, PublicUrl, SessionHint};
use tower_http::{services::ServeDir, set_header::SetResponseHeader};

use crate::{
    client_ip::ClientIp,
    dtos::outfits::{gallery_filter, gallery_page},
    services::{self, Caller},
    settings::Settings,
};
use wardrobe::outfits;

/// Name of the wasm, js and css files (set in `.cargo/config.toml`).
const OUTPUT_NAME: &str = env!("LEPTOS_OUTPUT_NAME");
const PKG_DIR: &str = "pkg";

/// Adds the editor's pages and its bundle to `router`.
///
/// # Errors
/// When the `settings:` block is invalid.
pub fn mount(router: Router, ctx: &AppContext) -> Result<Router> {
    let settings: Settings = ctx.config.settings()?;
    let options = LeptosOptions::builder()
        .output_name(OUTPUT_NAME)
        .site_root(settings.site.root.as_str())
        .site_pkg_dir(PKG_DIR)
        .build();
    let site_ctx = ctx.clone();
    let ledger = Arc::new(outfits::ViewLedger::default());
    let client_ip = ClientIp::new(&settings.trusted_proxies)
        .map_err(|err| Error::string(&format!("settings.trusted_proxies: {err}")))?;
    let look = look_source(ctx.clone());
    let gallery = gallery_source(ctx.clone());
    let public_url = PublicUrl(settings.site.public_url.trim_end_matches('/').to_owned());
    let pages = Router::new()
        .leptos_routes_with_context(
            &options,
            generate_route_list(app::App),
            move || {
                provide_context(gallery.clone());
                provide_context(look.clone());
                provide_context(public_url.clone());
                // The request is in context before this runs.
                let caller = use_context::<Parts>()
                    .map(|parts| Caller::of(&parts, &client_ip))
                    .unwrap_or_default();
                provide_context(SessionHint(caller.session().is_some()));
                // Per request: a render counts a view for whoever asked.
                provide_context(outfit_source(site_ctx.clone(), ledger.clone(), caller));
            },
            {
                let options = options.clone();
                move || app::shell(options.clone(), &app::style::BUNDLE.href)
            },
        )
        .with_state(options);
    // `.br` / `.gz` siblings written by `--precompress`, when present. The
    // names never change between builds: browsers revalidate (a 304 when
    // unchanged) instead of running a stale wasm against new pages.
    let bundle = SetResponseHeader::overriding(
        ServeDir::new(Path::new(&settings.site.root).join(PKG_DIR))
            .precompressed_br()
            .precompressed_gzip(),
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-cache"),
    );
    Ok(router
        .merge(pages)
        .route(&app::style::BUNDLE.href, get(stylesheet))
        .nest_service("/pkg", bundle))
}

/// The site's stylesheet: its name changes with its content, so browsers
/// keep it for good.
async fn stylesheet() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        app::style::BUNDLE.css.as_str(),
    )
}

/// The gallery for server rendering of `/gallery`.
fn gallery_source(ctx: AppContext) -> GallerySource {
    GallerySource(Arc::new(move |query| {
        let ctx = ctx.clone();
        Box::pin(async move {
            let pagination = query::PaginationQuery {
                page: query.page,
                page_size: GalleryQuery::PAGE_SIZE,
            };
            match services::outfits::gallery(&ctx, &gallery_filter(&query), pagination).await {
                Ok(page) => Some(gallery_page(page)),
                Err(error) => {
                    tracing::error!(%error, "loading the gallery");
                    None
                }
            }
        })
    }))
}

/// The outfit a share link holds, for server rendering of `/look/{link}`;
/// a link that does not pass is no page.
fn look_source(ctx: AppContext) -> LookSource {
    LookSource(Arc::new(move |link| {
        let ctx = ctx.clone();
        Box::pin(async move {
            match services::outfits::look(&ctx, &link).await {
                Ok(payload) => Some(payload),
                Err(error) if error.status().is_server_error() => {
                    tracing::error!(%error, "checking a share link");
                    None
                }
                Err(_) => None,
            }
        })
    }))
}

/// Saved outfits for server rendering of `/o/{code}`. A render counts as a
/// view, once per hour for the same visitor: see [`services::outfits::page`].
fn outfit_source(
    ctx: AppContext,
    ledger: Arc<outfits::ViewLedger>,
    caller: Caller,
) -> OutfitSource {
    OutfitSource(Arc::new(move |code| {
        let ctx = ctx.clone();
        let ledger = ledger.clone();
        let caller = caller.clone();
        Box::pin(async move {
            match services::outfits::page(&ctx, &ledger, &caller, &code).await {
                Ok(outfit) => Some(outfit),
                Err(error) if error.status().is_server_error() => {
                    tracing::error!(%code, %error, "loading a shared outfit");
                    None
                }
                Err(_) => None,
            }
        })
    }))
}
