//! The one error of every server function.

use dfl_types::error::{ErrorBody, ErrorCode};
use leptos::server_fn::{
    codec::JsonEncoding,
    error::{FromServerFnError, ServerFnErrorErr},
};
use serde::{Deserialize, Serialize};

/// Why a server function failed.
///
/// `Api` is the only variant the server sends: the status and the body a
/// REST route would answer with. The others are what the caller makes of a
/// call that did not get an answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, thiserror::Error)]
pub enum FnError {
    /// The server refused or failed: its HTTP status and error body.
    #[error("the server answered {status} ({:?})", .body.error)]
    Api {
        status: u16,
        body: ErrorBody,
        /// Seconds to wait, from `Retry-After`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_after: Option<u64>,
    },
    /// The request did not complete.
    #[error("{0}")]
    Network(String),
    /// A body or a stream ended early.
    #[error("the answer was cut short")]
    Cut,
    /// The answer is not what the signature promises.
    #[error("{0}")]
    Decode(String),
}

impl FnError {
    /// An error answer with `code`'s status.
    #[must_use]
    pub fn api(code: ErrorCode, description: impl Into<String>) -> Self {
        Self::from_body(code.status(), ErrorBody::new(code, description))
    }

    /// An error answer with this status and body.
    #[must_use]
    pub const fn from_body(status: u16, body: ErrorBody) -> Self {
        Self::Api {
            status,
            body,
            retry_after: None,
        }
    }

    /// The same error with a `Retry-After`.
    #[must_use]
    pub fn retry_after(self, seconds: u64) -> Self {
        match self {
            Self::Api { status, body, .. } => Self::Api {
                status,
                body,
                retry_after: Some(seconds),
            },
            other => other,
        }
    }

    /// The HTTP status, for an error the server sent.
    #[must_use]
    pub const fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// The error code, for an error the server sent.
    #[must_use]
    pub const fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Api { body, .. } => Some(body.error),
            _ => None,
        }
    }

    /// The server cannot filter a catalog search by what the account owns:
    /// signed out, or Bungie cannot say. The caller falls back to the whole
    /// list.
    #[must_use]
    pub fn refuses_owned_filter(&self) -> bool {
        matches!(
            self.code(),
            Some(ErrorCode::Unauthorized | ErrorCode::OwnedUnavailable)
        )
    }
}

impl FromServerFnError for FnError {
    type Encoder = JsonEncoding;

    fn from_server_fn_error(value: ServerFnErrorErr) -> Self {
        match value {
            ServerFnErrorErr::Request(message) => Self::Network(message),
            // A server reads requests and writes answers: a request that does
            // not decode is the caller's fault, an answer that does not
            // encode is ours. A browser has it the other way round.
            #[cfg(feature = "ssr")]
            ServerFnErrorErr::Deserialization(message) => Self::api(ErrorCode::BadRequest, message),
            #[cfg(feature = "ssr")]
            ServerFnErrorErr::Serialization(_) => Self::api(ErrorCode::InternalServerError, ""),
            ServerFnErrorErr::Response(message) => Self::Decode(message),
            #[cfg(not(feature = "ssr"))]
            ServerFnErrorErr::Deserialization(message)
            | ServerFnErrorErr::Serialization(message) => Self::Decode(message),
            ServerFnErrorErr::Args(message)
            | ServerFnErrorErr::MissingArg(message)
            | ServerFnErrorErr::UnsupportedRequestMethod(message) => {
                Self::api(ErrorCode::BadRequest, message)
            }
            // What went wrong inside is not for the visitor.
            ServerFnErrorErr::ServerError(_)
            | ServerFnErrorErr::Registration(_)
            | ServerFnErrorErr::MiddlewareError(_) => Self::api(ErrorCode::InternalServerError, ""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn json(error: &FnError) -> String {
        String::from_utf8(error.ser().to_vec()).expect("JSON is UTF-8")
    }

    #[test]
    fn writes_the_bytes_the_app_reads_back() {
        let refused = FnError::from_body(
            422,
            ErrorBody::new(ErrorCode::InvalidOutfit, "Invalid outfit").with_errors(BTreeMap::from(
                [("name".to_owned(), "Name your outfit".to_owned())],
            )),
        );
        let cases = [
            (
                FnError::api(ErrorCode::NotFound, "Not found"),
                r#"{"Api":{"status":404,"body":{"error":"not_found","description":"Not found"}}}"#,
            ),
            (
                FnError::api(ErrorCode::RateLimited, "Slow down").retry_after(7),
                r#"{"Api":{"status":429,"body":{"error":"rate_limited","description":"Slow down"},"retry_after":7}}"#,
            ),
            (
                refused,
                r#"{"Api":{"status":422,"body":{"error":"invalid_outfit","description":"Invalid outfit","errors":{"name":"Name your outfit"}}}}"#,
            ),
            (
                FnError::Network("offline".to_owned()),
                r#"{"Network":"offline"}"#,
            ),
            (FnError::Cut, r#""Cut""#),
            (FnError::Decode("bad".to_owned()), r#"{"Decode":"bad"}"#),
        ];
        for (error, expected) in cases {
            assert_eq!(json(&error), expected);
            assert_eq!(FnError::de(error.ser()), error);
        }
    }

    #[test]
    fn the_api_body_is_the_rest_body() {
        let body = ErrorBody::new(ErrorCode::OutfitLimit, "Too many outfits");
        let error = FnError::from_body(422, body.clone());
        let written: serde_json::Value = serde_json::from_str(&json(&error)).unwrap();
        assert_eq!(written["Api"]["body"], serde_json::to_value(&body).unwrap());
    }

    #[test]
    fn an_unreadable_body_is_a_decode_error_in_the_browser_and_a_bad_request_on_the_server() {
        let read = FnError::de(b"<html>".as_slice().into());
        if cfg!(feature = "ssr") {
            assert_eq!(read.code(), Some(ErrorCode::BadRequest));
        } else {
            assert!(matches!(read, FnError::Decode(_)));
        }
    }

    #[test]
    fn every_transport_error_has_its_variant() {
        use ServerFnErrorErr as E;
        let text = || "text".to_owned();
        let bad_request = FnError::api(ErrorCode::BadRequest, "text");
        let internal = FnError::api(ErrorCode::InternalServerError, "");
        let cases = [
            (E::Request(text()), FnError::Network(text())),
            (E::Response(text()), FnError::Decode(text())),
            #[cfg(feature = "ssr")]
            (E::Deserialization(text()), bad_request.clone()),
            #[cfg(feature = "ssr")]
            (E::Serialization(text()), internal.clone()),
            #[cfg(not(feature = "ssr"))]
            (E::Deserialization(text()), FnError::Decode(text())),
            #[cfg(not(feature = "ssr"))]
            (E::Serialization(text()), FnError::Decode(text())),
            (E::Args(text()), bad_request.clone()),
            (E::MissingArg(text()), bad_request.clone()),
            (E::UnsupportedRequestMethod(text()), bad_request),
            (E::ServerError(text()), internal.clone()),
            (E::Registration(text()), internal.clone()),
            (E::MiddlewareError(text()), internal),
        ];
        for (from, expected) in cases {
            assert_eq!(FnError::from_server_fn_error(from), expected);
        }
    }

    #[test]
    fn only_the_two_codes_refuse_the_owned_filter() {
        for code in [ErrorCode::Unauthorized, ErrorCode::OwnedUnavailable] {
            assert!(FnError::api(code, "").refuses_owned_filter());
        }
        for other in [
            FnError::api(ErrorCode::BungieUnavailable, ""),
            FnError::Network(String::new()),
            FnError::Cut,
        ] {
            assert!(!other.refuses_owned_filter());
        }
    }
}
