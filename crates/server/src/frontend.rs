//! Serves the Leptos editor: server rendering of the app's routes and the
//! wasm bundle built by `cargo leptos build` under `/pkg`.

use std::{
    net::{IpAddr, SocketAddr},
    path::Path,
    sync::Arc,
};

use axum::{
    Router,
    extract::ConnectInfo,
    http::{header, request::Parts},
};
use leptos::prelude::{LeptosOptions, provide_context, use_context};
use leptos_axum::{LeptosRoutes, generate_route_list};
use loco_rs::prelude::*;
use state::api::{
    GalleryEntry, GalleryPage, GalleryQuery, GallerySource, LookSource, OutfitSource, PublicUrl,
    SessionHint,
};
use tower_http::{services::ServeDir, set_header::SetResponseHeader};

use crate::models::outfits::ModelExt as _;
use crate::models::sessions::ModelExt as _;
use crate::{
    client_ip::ClientIp,
    controllers::auth::{SESSION_COOKIE, cookie_value},
    dtos::outfits::{OutfitSummary, shared_outfit},
    models::{outfits, sessions},
    settings::Settings,
};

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
    let db = ctx.db.clone();
    let ledger = Arc::new(outfits::ViewLedger::default());
    let client_ip = ClientIp::new(&settings.trusted_proxies)
        .map_err(|err| Error::string(&format!("settings.trusted_proxies: {err}")))?;
    let look = look_source(ctx.db.clone());
    let gallery = gallery_source(ctx.db.clone());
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
                let parts = use_context::<Parts>();
                let cookie = parts
                    .as_ref()
                    .and_then(|parts| cookie_value(&parts.headers, SESSION_COOKIE));
                let ip = parts.as_ref().map(|parts| {
                    let peer = parts
                        .extensions
                        .get::<ConnectInfo<SocketAddr>>()
                        .map(|ConnectInfo(peer)| peer.ip());
                    client_ip.of(peer, &parts.headers)
                });
                provide_context(SessionHint(cookie.is_some()));
                // Per request: a render counts a view for whoever asked.
                provide_context(outfit_source(db.clone(), ledger.clone(), cookie, ip));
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
fn gallery_source(db: DatabaseConnection) -> GallerySource {
    GallerySource(Arc::new(move |query| {
        let db = db.clone();
        Box::pin(async move {
            let pagination = query::PaginationQuery {
                page: query.page,
                page_size: GalleryQuery::PAGE_SIZE,
            };
            let filter = outfits::Filter::from(query);
            let listed = match outfits::Model::list(&db, &filter, &pagination).await {
                Ok(page) => outfits::Model::details(&db, &page.page)
                    .await
                    .map(|details| (page, details))
                    .map_err(Into::into),
                Err(error) => Err(error),
            };
            match listed {
                Ok((page, mut details)) => Some(GalleryPage {
                    items: page
                        .page
                        .into_iter()
                        .map(|outfit| GalleryEntry::from(OutfitSummary::new(outfit, &mut details)))
                        .collect(),
                    page: page.meta.page,
                    total_pages: page.meta.total_pages,
                    total_items: page.meta.total_items,
                }),
                Err(error) => {
                    tracing::error!(%error, "loading the gallery");
                    None
                }
            }
        })
    }))
}

/// Who is asking, for counting a view once per hour: the account of a valid
/// session (a cookie anyone can make up proves nothing), else the network:
/// an IPv6 address stands for its /64, which one subscriber holds whole.
async fn visitor(db: &DatabaseConnection, session: Option<&str>, ip: Option<IpAddr>) -> String {
    if let Some(token) = session
        && let Ok(Some(account)) = sessions::Model::account_id(db, token).await
    {
        return format!("account:{account}");
    }
    ip.map_or_else(
        || "unknown".to_owned(),
        |ip| format!("ip:{}", ClientIp::bucket(ip)),
    )
}

/// The outfit a share link holds, for server rendering of `/look/{link}`:
/// decoded and checked like an outfit to save. Nothing is stored and no view
/// is counted; a link that does not pass is no page.
fn look_source(db: DatabaseConnection) -> LookSource {
    LookSource(Arc::new(move |link| {
        let db = db.clone();
        Box::pin(async move {
            let payload = state::link::decode(&link)?;
            // The server's own reading of the same JSON (the format is shared).
            let stored: outfits::Payload =
                serde_json::from_value(serde_json::to_value(&payload).ok()?).ok()?;
            match stored.problems(&db).await {
                Ok(problems) if problems.is_empty() => Some(payload),
                Ok(_) => None,
                Err(error) => {
                    tracing::error!(%error, "checking a share link");
                    None
                }
            }
        })
    }))
}

/// Saved outfits for server rendering of `/o/{code}`. A render counts as a
/// view, once per hour for the same visitor: `session` and `ip` are the
/// request's, see [`visitor`].
fn outfit_source(
    db: DatabaseConnection,
    ledger: Arc<outfits::ViewLedger>,
    session: Option<String>,
    ip: Option<IpAddr>,
) -> OutfitSource {
    OutfitSource(Arc::new(move |code| {
        let db = db.clone();
        let ledger = ledger.clone();
        let session = session.clone();
        Box::pin(async move {
            let visitor = visitor(&db, session.as_deref(), ip).await;
            match outfits::Model::find_and_count_view(&db, &code, &ledger, &visitor).await {
                Ok(outfit) => shared_outfit(outfit),
                Err(ModelError::EntityNotFound) => None,
                Err(error) => {
                    tracing::error!(%code, %error, "loading a shared outfit");
                    None
                }
            }
        })
    }))
}
