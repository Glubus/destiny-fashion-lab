use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
    Extension,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
};
use cdn::Upstream;
use dfl_types::cdn::CdnPath;
use futures_util::future::try_join_all;
use loco_rs::{controller::ErrorDetail, prelude::*};
use serde::Deserialize;
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};

use crate::{api_error::ApiError, client_ip::ClientIp, settings::Settings};

/// Bungie CDN files, served from the server's copy; they never change.
#[debug_handler]
async fn file(
    State(ctx): State<AppContext>,
    Extension(upstream): Extension<Upstream>,
    Path(path): Path<String>,
) -> Result<Response> {
    let Some(path) = CdnPath::parse(&path) else {
        return not_found();
    };
    let bytes = cdn::serve(&ctx.storage, &upstream, &path)
        .await
        .map_err(ApiError::from)?;
    format::render()
        .header(CONTENT_TYPE, path.content_type())
        .header(CACHE_CONTROL, "public, max-age=31536000, immutable")
        .response()
        .body(axum::body::Body::from(bytes))
        .map_err(Into::into)
}

/// What one bundle may hold.
#[derive(Debug, Clone, Copy)]
struct BundleLimits {
    /// Most files a bundle names; an item has a few dozen.
    max_files: usize,
    /// Most bytes of the response.
    max_bytes: u64,
}

/// Files of a bundle loaded at once.
const BUNDLE_PARALLEL: usize = 4;

#[derive(Debug, Deserialize)]
struct BundleQuery {
    /// Comma-separated paths, relative to the CDN origin.
    files: String,
}

fn bundle_too_large() -> Error {
    Error::CustomError(
        StatusCode::PAYLOAD_TOO_LARGE,
        ErrorDetail::new("bundle_too_large", "The bundle is too large"),
    )
}

/// Several CDN files in one response, each as its length (`u32`,
/// little-endian) then its bytes, in the order asked: the viewer gets an
/// item in one request instead of dozens. A file named twice is loaded
/// once and sent twice; both count against the size cap.
///
/// # Errors
/// 404 for a path outside the CDN folders, 400 for more files than the
/// cap, 413 for a response past the byte cap.
#[debug_handler]
async fn bundle(
    State(ctx): State<AppContext>,
    Extension(upstream): Extension<Upstream>,
    Extension(limits): Extension<BundleLimits>,
    Query(query): Query<BundleQuery>,
) -> Result<Response> {
    if query.files.split(',').count() > limits.max_files {
        return Err(Error::BadRequest(format!(
            "a bundle holds {} files at most",
            limits.max_files
        )));
    }
    let Some(asked) = query
        .files
        .split(',')
        .map(CdnPath::parse)
        .collect::<Option<Vec<_>>>()
    else {
        return not_found();
    };

    // Each distinct path once, and the unique path each asked one is.
    let mut unique: Vec<CdnPath> = Vec::new();
    let mut seen: HashMap<&CdnPath, usize> = HashMap::new();
    let order: Vec<usize> = asked
        .iter()
        .map(|path| {
            *seen.entry(path).or_insert_with(|| {
                unique.push(path.clone());
                unique.len() - 1
            })
        })
        .collect();
    let mut repeats = vec![0_u64; unique.len()];
    for &index in &order {
        repeats[index] += 1;
    }

    // Loaded in order, a few at a time, and abandoned as soon as the
    // response would pass the cap.
    let mut files = Vec::with_capacity(unique.len());
    let mut total = 0_u64;
    for batch in unique.chunks(BUNDLE_PARALLEL) {
        let loaded = try_join_all(
            batch
                .iter()
                .map(|path| cdn::serve(&ctx.storage, &upstream, path)),
        )
        .await
        .map_err(ApiError::from)?;
        for file in loaded {
            let size = 4 + u64::try_from(file.len()).unwrap_or(u64::MAX);
            total = total.saturating_add(size.saturating_mul(repeats[files.len()]));
            if total > limits.max_bytes {
                return Err(bundle_too_large());
            }
            files.push(file);
        }
    }

    let mut body = Vec::with_capacity(usize::try_from(total).map_err(|_| bundle_too_large())?);
    for &index in &order {
        let file = &files[index];
        let length = u32::try_from(file.len()).map_err(|_| bundle_too_large())?;
        body.extend_from_slice(&length.to_le_bytes());
        body.extend_from_slice(file);
    }
    format::render()
        .header(CONTENT_TYPE, "application/octet-stream")
        .header(CACHE_CONTROL, "public, max-age=31536000, immutable")
        .response()
        .body(axum::body::Body::from(body))
        .map_err(Into::into)
}

/// How often the rate limiter forgets clients that regained their burst.
const LIMITER_CLEANUP: Duration = Duration::from_secs(60);

/// # Panics
/// At boot, when the `settings:` block is invalid, `cdn_cache` sets a zero
/// `rate_burst` or `rate_replenish_millis` or a `trusted_proxies` entry is
/// no address or CIDR network; outside a Tokio runtime.
pub fn routes(ctx: &AppContext) -> Routes {
    let settings: Settings = ctx
        .config
        .settings()
        .expect("config needs a valid `settings:` block (see Settings)");
    let cache = &settings.cdn_cache;
    let upstream = Upstream::new(&settings.bungie.base_url, &settings.cdn_cache);
    let limits = BundleLimits {
        max_files: cache.bundle_max_files,
        max_bytes: cache.bundle_max_bytes,
    };

    let rate = GovernorConfigBuilder::default()
        .key_extractor(
            ClientIp::new(&settings.trusted_proxies)
                .unwrap_or_else(|err| panic!("settings.trusted_proxies: {err}")),
        )
        .per_millisecond(cache.rate_replenish_millis)
        .burst_size(cache.rate_burst)
        .finish()
        .expect("settings.cdn_cache: rate_burst and rate_replenish_millis must be > 0");
    let rate = Arc::new(rate);
    // The limiter keeps one entry per client seen: prune the idle ones for
    // as long as the app lives.
    let limiter = Arc::downgrade(rate.limiter());
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(LIMITER_CLEANUP);
        while let Some(limiter) = limiter.upgrade() {
            limiter.retain_recent();
            limiter.shrink_to_fit();
            drop(limiter);
            tick.tick().await;
        }
    });

    Routes::new()
        .prefix("/cdn")
        .add("/bundle", get(bundle))
        .add("/{*path}", get(file))
        .layer(Extension(upstream))
        .layer(Extension(limits))
        .layer(GovernorLayer::new(rate))
}
