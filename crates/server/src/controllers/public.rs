//! The public API: any website may read it from the browser.

use axum::http::Method;
use tower_http::cors::{Any, CorsLayer};

/// `Access-Control-Allow-Origin: *` for `GET` routes. Left off the routes
/// that write, so other sites cannot post from a visitor's browser.
pub fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET])
}
