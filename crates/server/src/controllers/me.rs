//! The signed-in user: who they are, and the outfits and in-game loadouts
//! of their characters.

use axum::{
    body::{Body, Bytes},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
};
use bungie::limiter::Refusal;
use futures_util::future::try_join;
use loco_rs::{controller::ErrorDetail, prelude::*};

use super::auth::{SESSION_COOKIE, bungie_client, cookie_value, expired_session_cookie};
use crate::models::accounts::ModelExt as _;
use crate::models::outfit_wear_counts::ModelExt as _;
use crate::models::sessions::ModelExt as _;
use crate::{
    api_error::ApiError,
    dtos::me::{
        CharacterSummary, ImportedOutfit, LoadoutsOverview, MeResponse, OwnedResponse, WearEvent,
        WearRequest,
    },
    limiter,
    models::{
        apply_outfit::{Outcome, Wear},
        character_outfit::CharacterOutfit,
        loadouts_overview::Overview,
        outfit_wear_counts,
        owned::Owned,
        sessions::{self, SignedIn},
    },
    settings::Settings,
};

/// The answer is about one visitor's session: no cache keeps it.
fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

/// The error of a request the limits of an account refuse: a 429 when it
/// asks too often, a 409 while an outfit run of the account goes on.
pub(crate) fn refused(refusal: Refusal) -> Error {
    let (status, error, description) = match refusal {
        Refusal::RateLimited { retry_after } => (
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            format!(
                "Too many requests: try again in {} seconds",
                retry_after.as_secs() + 1
            ),
        ),
        Refusal::Applying => (
            StatusCode::CONFLICT,
            "apply_in_progress",
            "An outfit is already being applied for this account: wait for it to finish".to_owned(),
        ),
    };
    Error::CustomError(status, ErrorDetail::new(error, &description))
}

/// Always answers 200: signed out and not configured are states, not
/// errors. A stale session cookie is cleared on the way.
#[debug_handler]
async fn show(State(ctx): State<AppContext>, headers: HeaderMap) -> Result<Response> {
    show_state(&ctx, &headers).await.map(no_store)
}

async fn show_state(ctx: &AppContext, headers: &HeaderMap) -> Result<Response> {
    let settings: Settings = ctx.config.settings()?;
    let Some(client) = bungie::Client::new(&settings.bungie) else {
        return format::json(MeResponse::unavailable());
    };
    let Some(token) = cookie_value(headers, SESSION_COOKIE) else {
        return format::json(MeResponse::signed_out());
    };
    let Some(signed) = sessions::Model::authenticate(&ctx.db, &client, &token)
        .await
        .map_err(ApiError::from)?
    else {
        return format::render()
            .cookies(&[expired_session_cookie(settings.secure_cookies)])?
            .json(MeResponse::signed_out());
    };
    limiter::of(ctx).hit(signed.account.id).map_err(refused)?;
    let characters = match signed.account.destiny_membership() {
        None => Some(Vec::new()),
        Some(membership) => match client
            .profile(&signed.access_token, membership, "200")
            .await
        {
            Ok(profile) => Some(
                profile
                    .characters()
                    .into_iter()
                    .filter_map(CharacterSummary::new)
                    .collect(),
            ),
            Err(err) => {
                tracing::warn!(%err, "reading the characters of a signed-in account");
                None
            }
        },
    };
    format::json(MeResponse {
        available: true,
        signed_in: true,
        display_name: Some(signed.account.display_name),
        characters,
    })
}

/// The Bungie client and the signed-in user of the request, or a 503 while
/// sign-in is off and a 401 for a visitor.
pub(crate) async fn signed_in(
    ctx: &AppContext,
    headers: &HeaderMap,
) -> Result<(bungie::Client, SignedIn)> {
    let (client, _) = bungie_client(ctx)?;
    let not_signed_in = || Error::Unauthorized("not signed in".to_owned());
    let token = cookie_value(headers, SESSION_COOKIE).ok_or_else(not_signed_in)?;
    let signed = sessions::Model::authenticate(&ctx.db, &client, &token)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(not_signed_in)?;
    Ok((client, signed))
}

/// [`signed_in`], for a route that calls Bungie with the site's API key:
/// the call counts against the account's allowance, and a 429 says when it
/// is spent.
async fn limited(ctx: &AppContext, headers: &HeaderMap) -> Result<(bungie::Client, SignedIn)> {
    let (client, signed) = signed_in(ctx, headers).await?;
    limiter::of(ctx).hit(signed.account.id).map_err(refused)?;
    Ok((client, signed))
}

/// The gear a character wears now, as an outfit of this site.
#[debug_handler]
async fn outfit(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(character_id): Path<String>,
) -> Result<Response> {
    let (client, signed) = limited(&ctx, &headers).await?;
    let membership = signed.account.destiny_membership().ok_or(Error::NotFound)?;
    let profile = client
        .profile(&signed.access_token, membership, "200,205,305")
        .await
        .map_err(ApiError::from)?;
    let character = profile.character(&character_id).ok_or(Error::NotFound)?;
    let class = character.class().ok_or(Error::NotFound)?;
    let outfit = CharacterOutfit::build(&ctx.db, &profile, character, class).await?;
    format::json(ImportedOutfit::from(outfit)).map(no_store)
}

/// Every character with what it wears now and its in-game loadouts, each
/// as an outfit of this site. Always 200: when Bungie withholds what the
/// loadouts are made of, `status` says so (see `LoadoutsStatus`) and the
/// characters still come with what they wear.
#[debug_handler]
async fn loadouts(State(ctx): State<AppContext>, headers: HeaderMap) -> Result<Response> {
    let (client, signed) = limited(&ctx, &headers).await?;
    let Some(membership) = signed.account.destiny_membership() else {
        return format::json(LoadoutsOverview::from(Overview {
            withheld: None,
            characters: Vec::new(),
        }))
        .map(no_store);
    };
    // Apart: the sockets (305) next to the vault and the inventories make
    // a huge answer.
    let token = &signed.access_token;
    let (worn, stored) = try_join(
        client.profile(token, membership, "200,205,305"),
        client.profile(token, membership, "102,200,201,205,206"),
    )
    .await
    .map_err(ApiError::from)?;
    let overview = Overview::build(&ctx.db, &worn, &stored).await?;
    format::json(LoadoutsOverview::from(overview)).map(no_store)
}

#[derive(Debug, Default, serde::Deserialize)]
struct OwnedQuery {
    /// `1` or `true` skips the five-minute cache.
    refresh: Option<String>,
}

/// The catalog items the account can use, widened to every item with the
/// same look. Always 200 once signed in: `status` says when Bungie
/// withholds the inventories or does not answer.
#[debug_handler]
async fn owned(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(query): Query<OwnedQuery>,
) -> Result<Response> {
    let (client, signed) = limited(&ctx, &headers).await?;
    let refresh = matches!(query.refresh.as_deref(), Some("1" | "true"));
    let owned = Owned::of_account(
        &ctx,
        &client,
        &signed.access_token,
        signed.account.id,
        signed.account.destiny_membership(),
        refresh,
    )
    .await?;
    format::json(OwnedResponse::from(owned.as_ref())).map(no_store)
}

/// Puts the ornaments and shaders of an outfit on the gear a character
/// wears now. Always 200 once Bungie could be read, with the run told as
/// it goes, one `WearEvent` per line: the plan (what goes in each slot,
/// what is already settled and why), each change as Bungie answers it,
/// and the end, whose `status` says when Bungie refused wholesale.
#[debug_handler]
async fn wear(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(character_id): Path<String>,
    Json(request): Json<WearRequest>,
) -> Result<Response> {
    let settings: Settings = ctx.config.settings()?;
    let (client, signed) = limited(&ctx, &headers).await?;
    let account_id = signed.account.id;
    let (membership_type, membership_id) =
        signed.account.destiny_membership().ok_or(Error::NotFound)?;
    let membership_id = membership_id.to_owned();
    // One run per account: held until the spawned run ends, whatever the
    // visitor does meanwhile.
    let run = limiter::of(&ctx).begin_apply(account_id).map_err(refused)?;
    let wear = Wear::plan(
        &ctx.db,
        &client,
        &signed.access_token,
        (membership_type, &membership_id),
        &character_id,
        &request.payload,
    )
    .await
    .map_err(ApiError::from)?;
    let (events, received) = tokio::sync::mpsc::unbounded_channel();
    let _ = events.send(WearEvent::Plan {
        slots: wear.preview().into_iter().map(Into::into).collect(),
    });
    // The changes go on if the visitor leaves: they are the visitor's.
    let access_token = signed.access_token;
    let db = ctx.db.clone();
    tokio::spawn(async move {
        let mut applied = false;
        let status = wear
            .carry_out(
                &client,
                &access_token,
                (membership_type, &membership_id),
                &character_id,
                settings.wear_pacing,
                |target, part, outcome| {
                    applied |= outcome == Outcome::Applied;
                    let _ = events.send(WearEvent::part(target, part, outcome));
                },
            )
            .await;
        // A wear of the shared outfit, once per account, and only when the
        // run changed something.
        if applied
            && let Some(code) = &request.code
            && let Err(error) = outfit_wear_counts::Model::record(&db, account_id, code).await
        {
            tracing::warn!(%error, code, "counting a wear");
        }
        // Free the account before the visitor can read the end.
        drop(run);
        let _ = events.send(WearEvent::End {
            status: status.into(),
        });
    });
    let lines = futures_util::stream::unfold(received, |mut received| async move {
        let event = received.recv().await?;
        let mut line = serde_json::to_vec(&event).ok()?;
        line.push(b'\n');
        Some((
            Ok::<_, std::convert::Infallible>(Bytes::from(line)),
            received,
        ))
    });
    let mut response = Response::new(Body::from_stream(lines));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-ndjson"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/me")
        .add("/", get(show))
        .add("/loadouts", get(loadouts))
        .add("/owned", get(owned))
        .add("/characters/{character_id}/outfit", get(outfit))
        .add("/characters/{character_id}/apply", post(wear))
}
