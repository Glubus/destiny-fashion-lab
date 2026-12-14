use std::{
    convert::Infallible,
    net::{IpAddr, SocketAddr},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use loco_rs::app::AppContext;

use crate::{
    client_ip::ClientIp,
    cookies::{SESSION_COOKIE, cookie_value},
};

/// Who is asking: the session cookie of the request, if it has one, and the
/// network address it came from, when that matters.
#[derive(Clone, Debug, Default)]
pub struct Caller {
    session: Option<String>,
    ip: Option<IpAddr>,
}

impl Caller {
    /// The caller of a request, its address read through `client_ip`.
    #[must_use]
    pub fn of(parts: &Parts, client_ip: &ClientIp) -> Self {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(peer)| peer.ip());
        Self {
            session: cookie_value(&parts.headers, SESSION_COOKIE),
            ip: Some(client_ip.of(peer, &parts.headers)),
        }
    }

    /// The caller of a request known by its headers alone: no address.
    #[must_use]
    pub fn from_headers(headers: &HeaderMap) -> Self {
        Self {
            session: cookie_value(headers, SESSION_COOKIE),
            ip: None,
        }
    }

    /// The token of the session cookie.
    #[must_use]
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// The client's address, when the door gave it.
    #[must_use]
    pub const fn ip(&self) -> Option<IpAddr> {
        self.ip
    }
}

/// A REST handler asks for the session only; the address is for the view
/// count of a render.
impl FromRequestParts<AppContext> for Caller {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        _: &AppContext,
    ) -> Result<Self, Self::Rejection> {
        Ok(Self::from_headers(&parts.headers))
    }
}
