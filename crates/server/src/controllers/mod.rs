pub mod auth;
pub mod catalog;
pub mod cdn;
pub mod docs;
pub mod me;
pub mod outfits;
pub mod public;
pub mod saved;
pub mod social;

use ::cookie::Cookie;
use axum::{
    http::{
        HeaderValue,
        header::{CACHE_CONTROL, SET_COOKIE},
    },
    response::Response,
};

use crate::api_error::ApiError;

/// What the answer says is the visitor's own: no cache, shared or not.
pub(crate) fn private(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

/// Puts `cookies` on `response`.
pub(crate) fn with_cookies(
    mut response: Response,
    cookies: &[Cookie<'_>],
) -> Result<Response, ApiError> {
    for cookie in cookies {
        let value = cookie.to_string().parse().map_err(ApiError::internal)?;
        response.headers_mut().append(SET_COOKIE, value);
    }
    Ok(response)
}
