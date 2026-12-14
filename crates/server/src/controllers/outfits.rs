use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use axum::{
    Extension,
    body::Body,
    extract::FromRequestParts,
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, RETRY_AFTER},
        request::Parts,
    },
};
use loco_rs::{controller::ErrorDetail, prelude::*};
use serde::Deserialize;

use crate::models::outfits::ModelExt as _;
use crate::{
    controllers::{public, saved},
    dtos::{
        common::{ErrorResponse, Page},
        outfits::{CreatedOutfit, OutfitResponse, OutfitSummary, PreviewWebp},
    },
    models::outfits::{self, NewOutfit},
    settings::{OutfitRate, Settings},
};

/// Largest gallery page a client may ask for.
pub(crate) const MAX_PAGE_SIZE: u64 = 50;

/// Accounts the creation limiter remembers before it forgets the ones that
/// have fully recovered.
const LIMITER_PRUNE_AT: usize = 10_000;

/// What an account may create: how fast, and how many it keeps.
#[derive(Debug)]
pub(crate) struct CreateLimits {
    replenish: Duration,
    burst: u32,
    max_per_account: u64,
    /// By account: when the account's allowance is whole again.
    full_at: Mutex<HashMap<i64, Instant>>,
}

impl CreateLimits {
    fn new(rate: &OutfitRate) -> Self {
        Self {
            replenish: Duration::from_secs(rate.replenish_seconds),
            burst: rate.burst,
            max_per_account: rate.max_per_account,
            full_at: Mutex::default(),
        }
    }

    /// Spends one creation of `account`: a burst of `burst`, then one more
    /// every `replenish`. When there is none left, how long until there is.
    fn take(&self, account: i64) -> std::result::Result<(), Duration> {
        self.take_at(account, Instant::now())
    }

    fn take_at(&self, account: i64, now: Instant) -> std::result::Result<(), Duration> {
        let mut full_at = self.full_at.lock().unwrap_or_else(PoisonError::into_inner);
        let spent_until = full_at
            .get(&account)
            .copied()
            .filter(|at| *at > now)
            .unwrap_or(now)
            + self.replenish;
        let ahead = spent_until.saturating_duration_since(now);
        let allowed = self.replenish * self.burst;
        if ahead > allowed {
            return Err(ahead - allowed);
        }
        if full_at.len() >= LIMITER_PRUNE_AT {
            full_at.retain(|_, at| *at > now);
        }
        full_at.insert(account, spent_until);
        Ok(())
    }
}

/// The signed-in account of the request, or a `401`. Read before the body,
/// so that a visitor without a session costs no parsing.
pub(crate) struct SignedIn(pub(crate) i64);

impl FromRequestParts<AppContext> for SignedIn {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self> {
        saved::account_id(ctx, &parts.headers).await.map(Self)
    }
}

/// Saves an outfit
///
/// Needs a Bungie session cookie: every stored outfit belongs to an
/// account, and a signed-out visitor shares an outfit as a link that holds
/// it (`/look/{link}`) instead of storing it. Answers with the share code;
/// the outfit's page is then `/o/{code}`. Creation is rate limited per
/// account: a burst of saves, then one more every few seconds, with the
/// wait in `Retry-After` once past it (`429`). An account keeps a limited
/// number of outfits (`422`, `outfit_limit`): delete one to save another.
/// Unlike reading, it does not allow other origins (no CORS). The outfit
/// shows its author's Bungie name.
#[utoipa::path(
    post,
    path = "/api/outfits",
    tag = "Outfits",
    operation_id = "createOutfit",
    request_body = NewOutfit,
    responses(
        (status = 201, description = "The outfit was saved.", body = CreatedOutfit),
        (status = 400, description = "The body is not JSON of this shape.", body = ErrorResponse),
        (status = 401, description = "No Bungie session cookie.", body = ErrorResponse),
        (
            status = 422,
            description = "The outfit does not match the catalog, or the image is not acceptable: `errors` says why, by field. Or the account keeps as many outfits as it may (`error` is `outfit_limit`).",
            body = ErrorResponse,
            example = json!({
                "error": "invalid_outfit",
                "description": "The outfit does not match the catalog",
                "errors": { "helmet": "item 1 is not an armor piece", "image": "image is not a WebP" }
            }),
        ),
        (status = 429, description = "Saving too fast: `Retry-After` says for how many seconds.", body = ErrorResponse),
    ),
)]
// Takes the body as raw JSON so that a payload of the wrong shape is a 400,
// and only checks against the catalog are a 422.
#[debug_handler]
pub(crate) async fn create(
    State(ctx): State<AppContext>,
    SignedIn(owner): SignedIn,
    Extension(limits): Extension<Arc<CreateLimits>>,
    Json(body): Json<serde_json::Value>,
) -> Result<Response> {
    if let Err(wait) = limits.take(owner) {
        let mut response = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({
                "error": "rate_limited",
                "description": "Saving too fast: wait a moment and try again",
            })),
        )
            .into_response();
        response
            .headers_mut()
            .insert(RETRY_AFTER, HeaderValue::from(wait.as_secs() + 1));
        return Ok(response);
    }
    // A few concurrent saves may overshoot the cap by the burst, no more.
    if outfits::Model::count_owned(&ctx.db, owner).await? >= limits.max_per_account {
        return Err(Error::CustomError(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorDetail::new(
                "outfit_limit".to_owned(),
                format!(
                    "You keep {} outfits, the most allowed: delete one to save another",
                    limits.max_per_account
                ),
            ),
        ));
    }
    let outfit = match NewOutfit::deserialize(&body) {
        Ok(outfit) => outfit,
        Err(err) => return bad_request(err.to_string()),
    };
    let mut problems = outfit.problems(&ctx.db).await?;
    let image = match outfit.preview() {
        Ok(image) => image,
        Err(problem) => {
            problems.insert("image".to_owned(), problem);
            None
        }
    };
    if !problems.is_empty() {
        let mut detail =
            ErrorDetail::new("invalid_outfit", "The outfit does not match the catalog");
        detail.errors = Some(serde_json::json!(problems));
        return Err(Error::CustomError(StatusCode::UNPROCESSABLE_ENTITY, detail));
    }
    let outfit =
        outfits::Model::create(&ctx.db, &ctx.storage, &outfit, image.as_ref(), owner).await?;
    format::render()
        .status(StatusCode::CREATED)
        .json(CreatedOutfit { code: outfit.code })
}

/// Lists the gallery
///
/// Outfits whose authors listed them, never the others.
#[utoipa::path(
    get,
    path = "/api/outfits",
    tag = "Outfits",
    operation_id = "listOutfits",
    params(
        outfits::Filter,
        ("page" = Option<u64>, Query, description = "Page number, from 1 (default 1).", minimum = 1),
        ("page_size" = Option<u64>, Query, description = "Outfits per page, 1 to 50 (default 25).", minimum = 1, maximum = 50),
    ),
    responses((status = 200, description = "A page of the gallery.", body = Page<OutfitSummary>)),
)]
#[debug_handler]
pub(crate) async fn list(
    State(ctx): State<AppContext>,
    Query(filter): Query<outfits::Filter>,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response> {
    let pagination = super::bounded(pagination, MAX_PAGE_SIZE);
    let page = outfits::Model::list(&ctx.db, &filter, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    format::json(Page::map_query(page, |outfit| {
        OutfitSummary::new(outfit, &mut details)
    }))
}

/// Reads an outfit's preview image
///
/// A 1200×630 WebP, cached for a year: an outfit's image never changes.
#[utoipa::path(
    get,
    path = "/api/outfits/{code}/image",
    tag = "Outfits",
    operation_id = "getOutfitImage",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 200, description = "The preview.", content_type = "image/webp", body = inline(PreviewWebp)),
        (status = 404, description = "Unknown code, or the outfit has no preview.", body = ErrorResponse),
    ),
)]
#[debug_handler]
pub(crate) async fn image(
    State(ctx): State<AppContext>,
    Path(code): Path<String>,
) -> Result<Response> {
    let outfit = outfits::Model::find_by_code(&ctx.db, &code).await?;
    let bytes = outfit.image(&ctx.storage).await?;
    format::render()
        .header(CONTENT_TYPE, "image/webp")
        .header(CACHE_CONTROL, "public, max-age=31536000, immutable")
        .response()
        .body(Body::from(bytes))
        .map_err(Into::into)
}

/// Reads an outfit
///
/// Listed or not: whoever has the code can read it. Outfits saved before
/// sign-in was required stay readable.
#[utoipa::path(
    get,
    path = "/api/outfits/{code}",
    tag = "Outfits",
    operation_id = "getOutfit",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 200, description = "The outfit.", body = OutfitResponse),
        (status = 404, description = "Unknown code.", body = ErrorResponse),
    ),
)]
#[debug_handler]
pub(crate) async fn show(
    State(ctx): State<AppContext>,
    Path(code): Path<String>,
) -> Result<Response> {
    let outfit = outfits::Model::find_by_code(&ctx.db, &code).await?;
    let author = outfit.author(&ctx.db).await?;
    let saves = outfit.save_count(&ctx.db).await?;
    format::json(OutfitResponse::new(outfit, author, saves))
}

/// Deletes an outfit
///
/// Only the account that saved it can, with its session cookie. The
/// outfit goes for everyone: it leaves the gallery, the favorites of those
/// who saved it, and its preview image is deleted. Outfits saved before
/// sign-in was required have no owner and cannot be deleted. Does not allow
/// other origins (no CORS).
#[utoipa::path(
    delete,
    path = "/api/outfits/{code}",
    tag = "Outfits",
    operation_id = "deleteOutfit",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 204, description = "The outfit is deleted."),
        (status = 401, description = "No Bungie session cookie.", body = ErrorResponse),
        (status = 403, description = "The outfit belongs to someone else, or to nobody.", body = ErrorResponse),
        (status = 404, description = "Unknown code.", body = ErrorResponse),
    ),
)]
#[debug_handler]
pub(crate) async fn remove(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Response> {
    let account = saved::account_id(&ctx, &headers).await?;
    let outfit = outfits::Model::find_by_code(&ctx.db, &code).await?;
    if outfit.owner_id != Some(account) {
        return Err(Error::CustomError(
            StatusCode::FORBIDDEN,
            ErrorDetail::new("forbidden", "Only the author can delete an outfit"),
        ));
    }
    outfit.remove(&ctx.db, &ctx.storage).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// # Panics
/// At boot, when `settings.outfit_rate` is missing or has a zero limit.
pub fn routes(ctx: &AppContext) -> Routes {
    let settings: Settings = ctx
        .config
        .settings()
        .expect("config needs a valid `settings:` block (see Settings)");
    let rate = settings.outfit_rate;
    assert!(
        rate.replenish_seconds > 0 && rate.burst > 0 && rate.max_per_account > 0,
        "settings.outfit_rate: replenish_seconds, burst and max_per_account must be > 0"
    );
    let creating = post(create).layer(Extension(Arc::new(CreateLimits::new(&rate))));
    Routes::new()
        .prefix("/api/outfits")
        .add("/", get(list).layer(public::cors()).merge(creating))
        .add(
            "/{code}",
            get(show).layer(public::cors()).merge(delete(remove)),
        )
        .add("/{code}/image", get(image).layer(public::cors()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(burst: u32) -> CreateLimits {
        CreateLimits::new(&OutfitRate {
            replenish_seconds: 10,
            burst,
            max_per_account: 5,
        })
    }

    #[test]
    fn an_account_gets_a_burst_then_one_creation_per_interval() {
        let limits = limits(3);
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(limits.take_at(1, start), Ok(()));
        }
        assert_eq!(limits.take_at(1, start), Err(Duration::from_secs(10)));
        // Others are not held up by it.
        assert_eq!(limits.take_at(2, start), Ok(()));
        // One interval gives one more, and no more.
        let later = start + Duration::from_secs(10);
        assert_eq!(limits.take_at(1, later), Ok(()));
        assert_eq!(limits.take_at(1, later), Err(Duration::from_secs(10)));
        // A long rest gives back the burst, not more.
        let rested = start + Duration::from_secs(10_000);
        for _ in 0..3 {
            assert_eq!(limits.take_at(1, rested), Ok(()));
        }
        assert!(limits.take_at(1, rested).is_err());
    }
}
