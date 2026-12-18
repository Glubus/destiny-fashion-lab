//! The error of a request: what the services fail with and what the two
//! doors (REST routes and server functions) turn it into.
//!
//! An `ApiError` holds what is sent (status, [`ErrorBody`], `Retry-After`)
//! and, apart, the cause that is only logged. It answers a request itself
//! (`IntoResponse`), so loco's own error response, which logs every status
//! at `error`, is not involved; a server function gets the same fields
//! through `From<ApiError> for FnError`.
//!
//! The domain crates cannot implement `From<their error> for ApiError`
//! (neither type is theirs), so the conversions are in [`domain`], those of
//! the framework's errors in [`framework`], and those out of an `ApiError`
//! in [`outgoing`]. Each one is written with the constructors: [`ApiError::custom`], [`not_found`],
//! [`bad_request`], [`internal`], [`invalid_outfit`].
//!
//! [`not_found`]: ApiError::not_found
//! [`bad_request`]: ApiError::bad_request
//! [`internal`]: ApiError::internal
//! [`invalid_outfit`]: ApiError::invalid_outfit

mod domain;
mod framework;
mod outgoing;

use std::{collections::BTreeMap, error::Error as StdError};

use axum::{
    Json,
    extract::{FromRequest, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use dfl_types::error::{ErrorBody, ErrorCode};

/// `axum::Json` for a request body, with a malformed one refused as an
/// `ApiError` (a refusal, not logged as a fault).
#[derive(FromRequest)]
#[from_request(via(Json), rejection(ApiError))]
pub struct ApiJson<T>(pub T);

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self::custom(rejection.status(), ErrorCode::BadRequest, "")
    }
}

/// A failed request.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
    retry_after: Option<u64>,
    /// What went wrong underneath, for the log only.
    cause: Option<Box<dyn StdError + Send + Sync>>,
}

impl ApiError {
    /// An error with `code` answered with `status` (a code has its own
    /// status, see [`ErrorCode::status`]; another one is for a rejection that
    /// carries its own). An empty `description` is left out of the body.
    pub fn custom(status: StatusCode, code: ErrorCode, description: impl Into<String>) -> Self {
        Self {
            status,
            body: ErrorBody::new(code, description),
            retry_after: None,
            cause: None,
        }
    }

    /// An error with `code`, answered with the status of the code.
    fn coded(code: ErrorCode, description: impl Into<String>) -> Self {
        let status =
            StatusCode::from_u16(code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        Self::custom(status, code, description)
    }

    #[must_use]
    pub fn not_found() -> Self {
        Self::coded(ErrorCode::NotFound, "Resource was not found")
    }

    /// The resource to create is there already.
    fn already_exists() -> Self {
        Self::coded(ErrorCode::Conflict, "Resource already exists")
    }

    pub fn bad_request(description: impl Into<String>) -> Self {
        Self::coded(ErrorCode::BadRequest, description)
    }

    /// A failure the visitor is told nothing about; `source` goes to the log.
    pub fn internal(source: impl StdError + Send + Sync + 'static) -> Self {
        Self::coded(ErrorCode::InternalServerError, "Internal Server Error").caused_by(source)
    }

    /// `dim.gg` did not answer as expected; `source` goes to the log.
    pub fn dim_unavailable(source: impl StdError + Send + Sync + 'static) -> Self {
        Self::coded(
            ErrorCode::DimUnavailable,
            "dim.gg did not answer as expected",
        )
        .caused_by(source)
    }

    /// The outfit does not pass the checks: `errors` says why, by field.
    #[must_use]
    pub fn invalid_outfit(errors: BTreeMap<String, String>) -> Self {
        Self {
            body: ErrorBody::new(
                ErrorCode::InvalidOutfit,
                "The outfit does not match the catalog",
            )
            .with_errors(errors),
            ..Self::coded(ErrorCode::InvalidOutfit, "")
        }
    }

    /// No session.
    #[must_use]
    pub fn unauthorized() -> Self {
        Self::coded(
            ErrorCode::Unauthorized,
            "You do not have permission to access this resource",
        )
    }

    /// The same error with `source` for the log.
    fn caused_by(mut self, source: impl StdError + Send + Sync + 'static) -> Self {
        self.cause = Some(Box::new(source));
        self
    }

    /// The same error telling the client how long to wait.
    #[must_use]
    pub const fn retry_after(mut self, seconds: u64) -> Self {
        self.retry_after = Some(seconds);
        self
    }

    #[must_use]
    pub const fn status(&self) -> StatusCode {
        self.status
    }

    #[must_use]
    pub const fn body(&self) -> &ErrorBody {
        &self.body
    }

    /// Writes the one log line the failure gets: an error for a fault of
    /// ours with its cause chain, a debug line for a refusal.
    fn log(&self) {
        if self.status.is_server_error() {
            let mut chain = String::new();
            let mut source = self.cause.as_deref().map(|cause| cause as &dyn StdError);
            while let Some(err) = source {
                if !chain.is_empty() {
                    chain.push_str(": ");
                }
                chain.push_str(&err.to_string());
                source = err.source();
            }
            tracing::error!(status = self.status.as_u16(), code = ?self.body.error, cause = chain, "request failed");
        } else {
            tracing::debug!(status = self.status.as_u16(), code = ?self.body.error, "request refused");
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {:?}", self.status.as_u16(), self.body.error)?;
        match &self.body.description {
            Some(description) => write!(f, ": {description}"),
            None => Ok(()),
        }
    }
}

impl StdError for ApiError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.cause.as_deref().map(|cause| cause as _)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        self.log();
        let mut response = (self.status, Json(&self.body)).into_response();
        if let Some(seconds) = self.retry_after {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use loco_rs::model::ModelError;

    use super::*;

    fn body_of(err: ApiError) -> (u16, String, Option<String>) {
        let retry = err.retry_after.map(|seconds| seconds.to_string());
        (
            err.status.as_u16(),
            serde_json::to_string(&err.body).expect("serialises"),
            retry,
        )
    }

    /// The bodies loco's own `IntoResponse` wrote for these errors.
    #[test]
    fn answers_what_loco_answered() {
        for (err, status, body) in [
            (
                ApiError::not_found(),
                404,
                r#"{"error":"not_found","description":"Resource was not found"}"#,
            ),
            (
                ApiError::from(loco_rs::Error::Unauthorized("not signed in".to_owned())),
                401,
                r#"{"error":"unauthorized","description":"You do not have permission to access this resource"}"#,
            ),
            (
                ApiError::bad_request("bad"),
                400,
                r#"{"error":"Bad Request","description":"bad"}"#,
            ),
            (
                ApiError::from(ModelError::EntityNotFound),
                404,
                r#"{"error":"not_found","description":"Resource was not found"}"#,
            ),
            (
                ApiError::from(ModelError::EntityAlreadyExists),
                409,
                r#"{"error":"conflict","description":"Resource already exists"}"#,
            ),
            (
                ApiError::from(sea_orm::DbErr::Custom("boom".to_owned())),
                500,
                r#"{"error":"internal_server_error","description":"Internal Server Error"}"#,
            ),
            (
                ApiError::from(loco_rs::Error::CustomError(
                    StatusCode::BAD_GATEWAY,
                    loco_rs::controller::ErrorDetail::new("bungie_unavailable", "down"),
                )),
                502,
                r#"{"error":"bungie_unavailable","description":"down"}"#,
            ),
        ] {
            assert_eq!(body_of(err), (status, body.to_owned(), None));
        }
    }

    #[test]
    fn an_invalid_outfit_names_its_fields_and_a_wait_is_told() {
        let err = ApiError::invalid_outfit(BTreeMap::from([(
            "helmet".to_owned(),
            "item 1 is not an armor piece".to_owned(),
        )]));
        assert_eq!(
            body_of(err),
            (
                422,
                r#"{"error":"invalid_outfit","description":"The outfit does not match the catalog","errors":{"helmet":"item 1 is not an armor piece"}}"#
                    .to_owned(),
                None
            )
        );
        let wait = ApiError::custom(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::RateLimited,
            "slow down",
        )
        .retry_after(7);
        let response = wait.into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()[RETRY_AFTER], "7");
    }
}
