//! The cookies of sign-in: their names on the wire, how they are read from a
//! request and how they are written.

use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, Ordering},
};

use ::cookie::{Cookie, SameSite, time::Duration};
use axum::http::{HeaderMap, header::COOKIE};

/// Cookie holding the session token. This is the base name: see
/// [`cookie_name`] for the one on the wire.
pub const SESSION_COOKIE: &str = "dfl_session";
/// Cookie holding the `state` of the sign-in in progress (base name).
pub const STATE_COOKIE: &str = "dfl_oauth_state";
/// Cookie holding where the sign-in in progress goes back to (base name).
pub const NEXT_COOKIE: &str = "dfl_oauth_next";
/// Where the cookies are sent. `/` is what the `__Host-` prefix demands.
const COOKIE_PATH: &str = "/";
/// Marks a cookie only the host itself can set: no `Domain`, `Path=/`,
/// `Secure`. A sibling subdomain cannot shadow it.
const HOST_PREFIX: &str = "__Host-";

/// Whether cookies are `Secure` (and `__Host-` prefixed): the
/// `secure_cookies` setting, installed at startup by [`set_secure_cookies`].
static SECURE_COOKIES: AtomicBool = AtomicBool::new(false);

/// Fixes the cookie mode readers of the request's cookies use.
pub fn set_secure_cookies(secure: bool) {
    SECURE_COOKIES.store(secure, Ordering::Relaxed);
}

/// The name of cookie `base` on the wire: `__Host-` prefixed where cookies
/// are `Secure`, so that only this host can set it.
#[must_use]
pub fn cookie_name(base: &'static str, secure: bool) -> Cow<'static, str> {
    if secure {
        Cow::Owned(format!("{HOST_PREFIX}{base}"))
    } else {
        Cow::Borrowed(base)
    }
}

/// The value of cookie `base` in the request, under the name of the current
/// cookie mode: with `secure_cookies` on, a plain `dfl_session` (which a
/// sibling subdomain could have planted) is ignored.
#[must_use]
pub fn cookie_value(headers: &HeaderMap, base: &'static str) -> Option<String> {
    let name = cookie_name(base, SECURE_COOKIES.load(Ordering::Relaxed));
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(Cookie::split_parse)
        .flatten()
        .find(|cookie| cookie.name() == name)
        .map(|cookie| cookie.value().to_owned())
}

/// A cookie the page's scripts cannot read, not sent along cross-site
/// requests (except top-level navigations). With `secure`, named
/// `__Host-<base>` and so bound to this host alone.
#[must_use]
pub fn build_cookie(
    base: &'static str,
    value: String,
    max_age: Duration,
    secure: bool,
) -> Cookie<'static> {
    Cookie::build((cookie_name(base, secure), value))
        .path(COOKIE_PATH)
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure)
        .max_age(max_age)
        .build()
}

/// A cookie that makes the browser drop `base`.
#[must_use]
pub fn expired_cookie(base: &'static str, secure: bool) -> Cookie<'static> {
    build_cookie(base, String::new(), Duration::ZERO, secure)
}

/// The session cookie, cleared.
#[must_use]
pub fn expired_session_cookie(secure: bool) -> Cookie<'static> {
    expired_cookie(SESSION_COOKIE, secure)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, cookie.parse().expect("header"));
        headers
    }

    #[test]
    fn secure_cookies_are_host_bound() {
        assert_eq!(cookie_name(SESSION_COOKIE, true), "__Host-dfl_session");
        assert_eq!(cookie_name(STATE_COOKIE, true), "__Host-dfl_oauth_state");
        assert_eq!(cookie_name(SESSION_COOKIE, false), "dfl_session");
        assert_eq!(cookie_name(STATE_COOKIE, false), "dfl_oauth_state");

        for base in [SESSION_COOKIE, STATE_COOKIE] {
            // What `__Host-` requires: Secure, Path=/, no Domain.
            let cookie = build_cookie(base, "v".to_owned(), Duration::minutes(1), true);
            assert!(cookie.name().starts_with("__Host-"));
            assert_eq!(cookie.secure(), Some(true));
            assert_eq!(cookie.path(), Some("/"));
            assert_eq!(cookie.domain(), None);
            assert_eq!(cookie.http_only(), Some(true));
            assert_eq!(cookie.same_site(), Some(SameSite::Lax));

            let cookie = build_cookie(base, "v".to_owned(), Duration::minutes(1), false);
            assert_eq!(cookie.name(), base);
            assert_ne!(cookie.secure(), Some(true));
            assert_eq!(cookie.path(), Some("/"));
        }
        let gone = expired_session_cookie(true);
        assert_eq!(gone.name(), "__Host-dfl_session");
        assert_eq!(gone.max_age(), Some(Duration::ZERO));
    }

    #[test]
    fn only_the_cookie_of_the_mode_is_read() {
        let both = headers("dfl_session=planted; __Host-dfl_session=real");
        // Cookie mode is process-wide state: this is the only test that
        // moves it, and it puts it back.
        set_secure_cookies(true);
        assert_eq!(cookie_value(&both, SESSION_COOKIE).as_deref(), Some("real"));
        assert_eq!(
            cookie_value(&headers("dfl_session=planted"), SESSION_COOKIE),
            None
        );
        set_secure_cookies(false);
        assert_eq!(
            cookie_value(&both, SESSION_COOKIE).as_deref(),
            Some("planted")
        );
        assert_eq!(
            cookie_value(&headers("__Host-dfl_session=real"), SESSION_COOKIE),
            None
        );
    }
}
