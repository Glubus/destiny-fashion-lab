use std::sync::Arc;

use axum::http::StatusCode;
use dfl_types::error::ErrorCode;

use super::ApiError;

/// A Bungie failure is a bad gateway for our clients; the details stay in
/// the logs.
impl From<bungie::Error> for ApiError {
    fn from(err: bungie::Error) -> Self {
        Self::custom(
            StatusCode::BAD_GATEWAY,
            ErrorCode::BungieUnavailable,
            "Bungie.net did not answer as expected",
        )
        .caused_by(err)
    }
}

/// A missing outfit is a 404, a share code that cannot be drawn a conflict;
/// the rest is ours.
impl From<wardrobe::Error> for ApiError {
    fn from(err: wardrobe::Error) -> Self {
        match err {
            wardrobe::Error::NotFound => Self::not_found(),
            wardrobe::Error::AlreadyExists => Self::already_exists(),
            wardrobe::Error::Catalog(err) => err.into(),
            wardrobe::Error::DimLink(err) => Self::bad_request(err.to_string()),
            err @ (wardrobe::Error::Db(_)
            | wardrobe::Error::Image(_)
            | wardrobe::Error::Payload(_)) => Self::internal(err),
        }
    }
}

/// A missing account is a 404 as it was; Bungie failing to renew a token is
/// Bungie's 502; the rest is ours.
impl From<accounts::Error> for ApiError {
    fn from(err: accounts::Error) -> Self {
        match err {
            accounts::Error::NotFound => Self::not_found(),
            accounts::Error::Bungie(err) => err.into(),
            err @ (accounts::Error::NoKey | accounts::Error::Seal(_) | accounts::Error::Db(_)) => {
                Self::internal(err)
            }
        }
    }
}

impl From<wear::Error> for ApiError {
    fn from(err: wear::Error) -> Self {
        match err {
            wear::Error::NoCharacter => Self::not_found(),
            err @ wear::Error::WrongClass { .. } => Self::bad_request(err.to_string()),
            wear::Error::Bungie(err) => err.into(),
            wear::Error::Catalog(err) => err.into(),
        }
    }
}

/// An unknown item is a 404; everything else the catalog fails with is ours.
impl From<catalog::Error> for ApiError {
    fn from(err: catalog::Error) -> Self {
        match err {
            catalog::Error::NotFound { .. } => Self::not_found(),
            err => Self::internal(err),
        }
    }
}

/// What a CDN file request fails with: a missing file is a 404, Bungie
/// failing or sending too much a 502, a full cache a 503, anything else an
/// internal error.
impl From<Arc<cdn::Error>> for ApiError {
    fn from(err: Arc<cdn::Error>) -> Self {
        match &*err {
            cdn::Error::NotFound => Self::not_found(),
            cdn::Error::Unavailable(_) | cdn::Error::TooLarge | cdn::Error::Closed => Self::custom(
                StatusCode::BAD_GATEWAY,
                ErrorCode::CdnUnavailable,
                "Bungie's CDN did not answer",
            )
            .caused_by(err),
            cdn::Error::Full => Self::custom(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorCode::CdnCacheFull,
                "The CDN cache is full",
            ),
            _ => Self::internal(err),
        }
    }
}

impl From<cdn::Error> for ApiError {
    fn from(err: cdn::Error) -> Self {
        Arc::new(err).into()
    }
}
