//! Who is signed in, and the limits that go with a session.

use axum::http::StatusCode;
use bungie::limiter::Refusal;
use dfl_types::error::ErrorCode;
use loco_rs::app::AppContext;

use super::Caller;
use crate::{api_error::ApiError, cookies, limiter, settings::Settings};
use accounts::sessions::{self, ModelExt as _, SignedIn};

/// The error of a request the limits of an account refuse: a 429 when it
/// asks too often, a 409 while an outfit run of the account goes on.
pub(crate) fn refused(refusal: Refusal) -> ApiError {
    match refusal {
        Refusal::RateLimited { retry_after } => {
            let seconds = retry_after.as_secs() + 1;
            ApiError::custom(
                StatusCode::TOO_MANY_REQUESTS,
                ErrorCode::RateLimited,
                format!("Too many requests: try again in {seconds} seconds"),
            )
            .retry_after(seconds)
        }
        Refusal::Applying => ApiError::custom(
            StatusCode::CONFLICT,
            ErrorCode::ApplyInProgress,
            "An outfit is already being applied for this account: wait for it to finish",
        ),
    }
}

/// The Bungie client and cookie policy, or a 503 while sign-in is not
/// configured.
pub fn bungie_client(ctx: &AppContext) -> Result<(bungie::Client, bool), ApiError> {
    let settings: Settings = ctx.config.settings()?;
    let client = bungie::Client::new(&settings.bungie).ok_or_else(|| {
        ApiError::custom(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::SignInUnavailable,
            "Sign-in with Bungie is not configured on this server",
        )
    })?;
    Ok((client, settings.secure_cookies))
}

/// The account of the request, or a 401. Needs no call to Bungie.
pub async fn account_id(ctx: &AppContext, caller: &Caller) -> Result<i64, ApiError> {
    let account = match caller.session() {
        Some(token) => sessions::Model::account_id(&ctx.db, token).await?,
        None => None,
    };
    account.ok_or_else(ApiError::unauthorized)
}

/// The Bungie client and the signed-in user of the request, or a 503 while
/// sign-in is off and a 401 for a visitor.
pub async fn signed_in(
    ctx: &AppContext,
    caller: &Caller,
) -> Result<(bungie::Client, SignedIn), ApiError> {
    let (client, _) = bungie_client(ctx)?;
    let token = caller.session().ok_or_else(ApiError::unauthorized)?;
    let signed = sessions::Model::authenticate(&ctx.db, &client, token)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    Ok((client, signed))
}

/// [`signed_in`], for a route that calls Bungie with the site's API key:
/// the call counts against the account's allowance, and a 429 says when it
/// is spent.
pub async fn limited(
    ctx: &AppContext,
    caller: &Caller,
) -> Result<(bungie::Client, SignedIn), ApiError> {
    let (client, signed) = signed_in(ctx, caller).await?;
    limiter::of(ctx).hit(signed.account.id).map_err(refused)?;
    Ok((client, signed))
}

/// Ends the session of the request, if it has one. The cookie that makes
/// the browser forget it is the answer.
pub async fn sign_out(
    ctx: &AppContext,
    caller: &Caller,
) -> Result<::cookie::Cookie<'static>, ApiError> {
    let (_, secure) = bungie_client(ctx)?;
    if let Some(token) = caller.session() {
        sessions::Model::close(&ctx.db, token).await?;
    }
    Ok(cookies::expired_session_cookie(secure))
}
