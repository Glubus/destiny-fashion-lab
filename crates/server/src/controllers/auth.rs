//! Sign-in with Bungie.net (OAuth 2.0 authorization code flow, confidential
//! client) and sign-out.

use ::cookie::{Cookie, time::Duration};
use axum::{
    body::Body,
    http::{
        HeaderMap, StatusCode,
        header::{LOCATION, SET_COOKIE},
    },
};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    api_error::ApiError,
    cookies::{SESSION_COOKIE, STATE_COOKIE, build_cookie, cookie_value, expired_cookie},
    services::{self, Caller, session::bungie_client},
};
use accounts::ModelExt as _;
use accounts::sessions::{self, ModelExt as _};

/// Time to approve the application on bungie.net.
const STATE_LIFETIME: Duration = Duration::minutes(10);
/// Entropy of `state`, in bytes.
const STATE_BYTES: usize = 16;

/// Puts `cookies` on `response`.
fn with_cookies(mut response: Response, cookies: &[Cookie<'_>]) -> Result<Response, ApiError> {
    for cookie in cookies {
        let value = cookie.to_string().parse().map_err(ApiError::internal)?;
        response.headers_mut().append(SET_COOKIE, value);
    }
    Ok(response)
}

fn found(location: &str, cookies: &[Cookie<'_>]) -> Result<Response, ApiError> {
    let response = Response::builder()
        .status(StatusCode::FOUND)
        .header(LOCATION, location)
        .body(Body::empty())
        .map_err(ApiError::internal)?;
    with_cookies(response, cookies)
}

/// Sends the browser to bungie.net to approve the application.
#[debug_handler]
async fn login(State(ctx): State<AppContext>) -> Result<Response, ApiError> {
    let (client, secure) = bungie_client(&ctx)?;
    let state = sessions::random_token(STATE_BYTES);
    let url = client.authorize_url(&state)?;
    let cookie = build_cookie(STATE_COOKIE, state, STATE_LIFETIME, secure);
    found(&url, &[cookie])
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    /// Set instead of `code` when the user declines.
    error: Option<String>,
}

/// Where Bungie sends the browser back: checks `state` against the cookie,
/// trades the code for tokens, signs the account in and opens a session.
#[debug_handler]
async fn callback(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, ApiError> {
    let (client, secure) = bungie_client(&ctx)?;
    let expected = cookie_value(&headers, STATE_COOKIE);
    if expected.is_none() || expected != query.state {
        return Err(ApiError::bad_request("sign-in state mismatch"));
    }
    let forget_state = expired_cookie(STATE_COOKIE, secure);
    if let Some(error) = query.error {
        tracing::info!(%error, "Bungie sign-in declined");
        return found("/", &[forget_state]);
    }
    let code = query
        .code
        .ok_or_else(|| ApiError::bad_request("missing code"))?;
    let tokens = client.exchange_code(&code).await?;
    let memberships = client.memberships(&tokens.access_token).await?;
    let account = accounts::Model::sign_in(&ctx.db, &tokens.membership_id, &memberships).await?;
    let (_, token) = sessions::Model::open(&ctx.db, account.id, &tokens).await?;
    let session = build_cookie(
        SESSION_COOKIE,
        token,
        Duration::seconds(tokens.refresh_expires_in),
        secure,
    );
    found("/", &[session, forget_state])
}

#[debug_handler]
async fn logout(State(ctx): State<AppContext>, caller: Caller) -> Result<Response, ApiError> {
    let cookie = services::session::sign_out(&ctx, &caller).await?;
    let response = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Body::empty())
        .map_err(ApiError::internal)?;
    with_cookies(response, &[cookie])
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/auth")
        .add("/bungie", get(login))
        .add("/bungie/callback", get(callback))
        .add("/logout", post(logout))
}
