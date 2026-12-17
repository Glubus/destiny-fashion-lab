pub mod auth;
pub mod catalog;
pub mod cdn;
pub mod docs;
pub mod me;
pub mod outfits;
pub mod public;
pub mod saved;
pub mod social;

use axum::{
    http::{HeaderValue, header::CACHE_CONTROL},
    response::Response,
};

/// What the answer says is the visitor's own: no cache, shared or not.
pub(crate) fn private(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}
