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
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    api_error::ApiError,
    cookies::{
        NEXT_COOKIE, SESSION_COOKIE, STATE_COOKIE, build_cookie, cookie_value, expired_cookie,
    },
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

#[derive(Debug, Deserialize)]
struct LoginQuery {
    /// A page of this site to come back to once signed in.
    next: Option<String>,
}

/// `next` when it is a page of this site (a path, never another site's
/// address), else `/`.
fn local_path(next: Option<&str>) -> &str {
    match next {
        Some(path)
            if path.starts_with('/')
                && !path.starts_with("//")
                && !path.contains(['\\', '\r', '\n']) =>
        {
            path
        }
        _ => "/",
    }
}

/// Sends the browser to bungie.net to approve the application. With `next`,
/// a page of this site, it comes back there instead of the home page.
#[debug_handler]
async fn login(
    State(ctx): State<AppContext>,
    Query(query): Query<LoginQuery>,
) -> Result<Response, ApiError> {
    let (client, secure) = bungie_client(&ctx)?;
    let state = sessions::random_token(STATE_BYTES);
    let url = client.authorize_url(&state)?;
    let mut cookies = vec![build_cookie(STATE_COOKIE, state, STATE_LIFETIME, secure)];
    let next = local_path(query.next.as_deref());
    if next != "/" {
        // Base 64 keeps what a cookie cannot hold (`;`, spaces) out of it.
        let value = URL_SAFE_NO_PAD.encode(next);
        cookies.push(build_cookie(NEXT_COOKIE, value, STATE_LIFETIME, secure));
    }
    found(&url, &cookies)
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
    let forget_next = expired_cookie(NEXT_COOKIE, secure);
    let back = cookie_value(&headers, NEXT_COOKIE)
        .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    let back = local_path(Some(&back));
    if let Some(error) = query.error {
        tracing::info!(%error, "Bungie sign-in declined");
        return found(back, &[forget_state, forget_next]);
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
    found(back, &[session, forget_state, forget_next])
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

#[cfg(test)]
mod tests {
    use super::local_path;

    #[test]
    fn only_a_page_of_this_site_is_a_way_back() {
        assert_eq!(local_path(Some("/o/abc?loadout=0")), "/o/abc?loadout=0");
        for elsewhere in [
            None,
            Some(""),
            Some("o/abc"),
            Some("//evil.example"),
            Some("/\\evil.example"),
            Some("https://evil.example"),
            Some("/ok\r\nSet-Cookie: x=y"),
        ] {
            assert_eq!(local_path(elsewhere), "/", "{elsewhere:?}");
        }
    }
}
