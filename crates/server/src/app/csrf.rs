//! Defense in depth against cross-site request forgery: a request that is
//! not a read must come from the site itself. The session cookie is already
//! `SameSite=Lax`; this refuses what a browser still lets through (a
//! sibling subdomain is same-site, not same-origin).
//!
//! Browsers send `Origin` on every request that is not a plain `GET` and
//! `Sec-Fetch-Site` on all of them. A request with neither (curl, a server,
//! the tests) is not a browser forging anything, and passes.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{HeaderName, Method, StatusCode, header::ORIGIN},
    middleware::Next,
    response::{IntoResponse, Response},
};
use loco_rs::{Error, controller::ErrorDetail};

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// `scheme://host[:port]` of `url`, lowercase, without the port the scheme
/// implies and without any path: the form `Origin` has.
#[must_use]
pub fn origin_of(url: &str) -> String {
    let url = url.trim().to_ascii_lowercase();
    let Some((scheme, rest)) = url.split_once("://") else {
        return url;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let default_port = match scheme {
        "https" => ":443",
        "http" => ":80",
        _ => "",
    };
    let authority = authority.strip_suffix(default_port).unwrap_or(authority);
    format!("{scheme}://{authority}")
}

fn is_read(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn refused() -> Response {
    Error::CustomError(
        StatusCode::FORBIDDEN,
        ErrorDetail::new(
            "cross_origin_request",
            "Requests that change data must come from this site",
        ),
    )
    .into_response()
}

/// Lets a request through unless it changes something and a browser says
/// it comes from another origin than `site` (`origin_of(PUBLIC_URL)`).
pub async fn same_origin_only(
    State(site): State<Arc<str>>,
    request: Request,
    next: Next,
) -> Response {
    if !is_read(request.method()) {
        let headers = request.headers();
        let same = if let Some(origin) = headers.get(ORIGIN) {
            origin
                .to_str()
                .is_ok_and(|origin| origin_of(origin) == *site)
        } else if let Some(fetch_site) = headers.get(SEC_FETCH_SITE) {
            matches!(fetch_site.as_bytes(), b"same-origin" | b"none")
        } else {
            true
        };
        if !same {
            tracing::warn!(method = %request.method(), path = request.uri().path(), "cross-origin request refused");
            return refused();
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_compare_by_scheme_host_and_port() {
        assert_eq!(
            origin_of("https://FASHION.example/"),
            "https://fashion.example"
        );
        assert_eq!(
            origin_of("https://fashion.example:443"),
            "https://fashion.example"
        );
        assert_eq!(
            origin_of("http://localhost:5150/x?y"),
            "http://localhost:5150"
        );
        assert_ne!(
            origin_of("https://fashion.example"),
            origin_of("http://fashion.example")
        );
        assert_ne!(
            origin_of("https://evil.fashion.example"),
            origin_of("https://fashion.example")
        );
        assert_ne!(origin_of("null"), origin_of("https://fashion.example"));
    }
}
