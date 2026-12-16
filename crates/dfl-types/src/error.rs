//! The error body every route of the server answers with, and its codes.
//!
//! The wire shape is the one loco's `ErrorDetail` writes, so the app and the
//! REST clients read the same bytes: `error`, then `description`, then
//! `errors`, the last two left out when empty.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What went wrong, as the `error` field of an error body spells it.
///
/// The twelve project codes keep their spelling; the five generic ones are
/// those loco sends for its own errors. UI text is not here: it is the app's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BungieUnavailable,
    /// DIM's share links did not answer.
    DimUnavailable,
    SignInUnavailable,
    OwnedUnavailable,
    RateLimited,
    ApplyInProgress,
    OutfitLimit,
    InvalidOutfit,
    Forbidden,
    CrossOriginRequest,
    BundleTooLarge,
    CdnUnavailable,
    CdnCacheFull,
    NotFound,
    Unauthorized,
    Conflict,
    InternalServerError,
    /// loco words it with a space.
    #[serde(rename = "Bad Request")]
    BadRequest,
    /// A code this build does not know: a newer server. The server never
    /// sends it.
    #[serde(other)]
    Unknown,
}

impl ErrorCode {
    /// The HTTP status the code is sent with. A JSON rejection may carry
    /// another 4xx with `BadRequest`; that status travels beside the code.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden | Self::CrossOriginRequest => 403,
            Self::NotFound => 404,
            Self::Conflict | Self::OwnedUnavailable | Self::ApplyInProgress => 409,
            Self::BundleTooLarge => 413,
            Self::InvalidOutfit | Self::OutfitLimit => 422,
            Self::RateLimited => 429,
            Self::BungieUnavailable | Self::DimUnavailable | Self::CdnUnavailable => 502,
            Self::SignInUnavailable | Self::CdnCacheFull => 503,
            Self::InternalServerError | Self::Unknown => 500,
        }
    }
}

/// The JSON body of every error answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ErrorBody {
    pub error: ErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(example = "Resource was not found"))]
    pub description: Option<String>,
    /// What is wrong with each field of a refused input, by field: `name`, a
    /// slot (`helmet`, `arms`, …), `weapon`, `pose`, `animation` or `image`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "openapi",
        schema(example = json!({ "helmet": "item 1 is not an armor piece" }))
    )]
    pub errors: Option<BTreeMap<String, String>>,
}

impl ErrorBody {
    /// A body with a description; an empty one is left out.
    #[must_use]
    pub fn new(error: ErrorCode, description: impl Into<String>) -> Self {
        let description = description.into();
        Self {
            error,
            description: (!description.is_empty()).then_some(description),
            errors: None,
        }
    }

    /// The same body with the refusals by field.
    #[must_use]
    pub fn with_errors(self, errors: BTreeMap<String, String>) -> Self {
        Self {
            errors: Some(errors),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODES: [(ErrorCode, &str, u16); 18] = [
        (ErrorCode::BungieUnavailable, "bungie_unavailable", 502),
        (ErrorCode::DimUnavailable, "dim_unavailable", 502),
        (ErrorCode::SignInUnavailable, "sign_in_unavailable", 503),
        (ErrorCode::OwnedUnavailable, "owned_unavailable", 409),
        (ErrorCode::RateLimited, "rate_limited", 429),
        (ErrorCode::ApplyInProgress, "apply_in_progress", 409),
        (ErrorCode::OutfitLimit, "outfit_limit", 422),
        (ErrorCode::InvalidOutfit, "invalid_outfit", 422),
        (ErrorCode::Forbidden, "forbidden", 403),
        (ErrorCode::CrossOriginRequest, "cross_origin_request", 403),
        (ErrorCode::BundleTooLarge, "bundle_too_large", 413),
        (ErrorCode::CdnUnavailable, "cdn_unavailable", 502),
        (ErrorCode::CdnCacheFull, "cdn_cache_full", 503),
        (ErrorCode::NotFound, "not_found", 404),
        (ErrorCode::Unauthorized, "unauthorized", 401),
        (ErrorCode::Conflict, "conflict", 409),
        (ErrorCode::InternalServerError, "internal_server_error", 500),
        (ErrorCode::BadRequest, "Bad Request", 400),
    ];

    /// The bytes loco's `ErrorDetail::new(code, "d")` writes, for each code.
    #[test]
    fn writes_the_bytes_loco_writes() {
        for (code, text, _) in CODES {
            let body = ErrorBody::new(code, "d");
            assert_eq!(
                serde_json::to_string(&body).expect("serialises"),
                format!(r#"{{"error":"{text}","description":"d"}}"#),
                "{code:?}"
            );
        }
    }

    #[test]
    fn reads_back_what_it_writes_and_knows_the_status() {
        for (code, text, status) in CODES {
            let read: ErrorCode =
                serde_json::from_str(&format!("\"{text}\"")).expect("a known code");
            assert_eq!(read, code);
            assert_eq!(code.status(), status, "{code:?}");
        }
    }

    #[test]
    fn a_code_from_a_newer_server_is_unknown() {
        let body: ErrorBody =
            serde_json::from_str(r#"{"error":"teapot","description":"short and stout"}"#)
                .expect("still parses");
        assert_eq!(body.error, ErrorCode::Unknown);
        assert_eq!(body.description.as_deref(), Some("short and stout"));
    }

    #[test]
    fn leaves_out_what_is_empty() {
        let bare = ErrorBody::new(ErrorCode::BadRequest, "");
        assert_eq!(
            serde_json::to_string(&bare).expect("serialises"),
            r#"{"error":"Bad Request"}"#
        );
        let fields = ErrorBody::new(ErrorCode::InvalidOutfit, "The outfit is invalid")
            .with_errors(BTreeMap::from([("name".to_owned(), "too long".to_owned())]));
        assert_eq!(
            serde_json::to_string(&fields).expect("serialises"),
            r#"{"error":"invalid_outfit","description":"The outfit is invalid","errors":{"name":"too long"}}"#
        );
    }
}
