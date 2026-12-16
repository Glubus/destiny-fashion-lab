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
//! (neither type is theirs), so the conversions are below. Each one is
//! written with the constructors: [`ApiError::custom`], [`not_found`],
//! [`bad_request`], [`internal`], [`invalid_outfit`].
//!
//! [`not_found`]: ApiError::not_found
//! [`bad_request`]: ApiError::bad_request
//! [`internal`]: ApiError::internal
//! [`invalid_outfit`]: ApiError::invalid_outfit

use std::{collections::BTreeMap, error::Error as StdError, sync::Arc};

use axum::{
    Json,
    extract::{FromRequest, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use dfl_types::error::{ErrorBody, ErrorCode};
use loco_rs::model::ModelError;
use server_fns::FnError;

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

    pub fn bad_request(description: impl Into<String>) -> Self {
        Self::coded(ErrorCode::BadRequest, description)
    }

    /// A failure the visitor is told nothing about; `source` goes to the log.
    pub fn internal(source: impl StdError + Send + Sync + 'static) -> Self {
        Self {
            cause: Some(Box::new(source)),
            ..Self::coded(ErrorCode::InternalServerError, "Internal Server Error")
        }
    }

    /// `dim.gg` did not answer as expected; `source` goes to the log.
    pub fn dim_unavailable(source: impl StdError + Send + Sync + 'static) -> Self {
        Self {
            cause: Some(Box::new(source)),
            ..Self::coded(
                ErrorCode::DimUnavailable,
                "dim.gg did not answer as expected",
            )
        }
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

/// What a server function answers with: the same status, body and wait.
impl From<ApiError> for FnError {
    fn from(err: ApiError) -> Self {
        err.log();
        Self::Api {
            status: err.status.as_u16(),
            body: err.body,
            retry_after: err.retry_after,
        }
    }
}

/// For the handlers loco calls (`Routes`) that still answer with its error.
impl From<ApiError> for loco_rs::Error {
    fn from(err: ApiError) -> Self {
        let code = serde_json::to_value(err.body.error)
            .ok()
            .and_then(|code| code.as_str().map(str::to_owned));
        let mut detail = loco_rs::controller::ErrorDetail {
            error: code,
            description: err.body.description,
            errors: None,
        };
        detail.errors = err
            .body
            .errors
            .and_then(|errors| serde_json::to_value(errors).ok());
        Self::CustomError(err.status, detail)
    }
}

/// What loco's own errors and the framework's `ErrorDetail` say, read back
/// into a code: the edges of the app still produce them.
impl From<loco_rs::Error> for ApiError {
    fn from(err: loco_rs::Error) -> Self {
        use loco_rs::Error;
        match err {
            Error::NotFound | Error::Model(ModelError::EntityNotFound) => Self::not_found(),
            Error::Unauthorized(_) => Self::unauthorized(),
            Error::BadRequest(message) => Self::bad_request(message),
            Error::JsonRejection(rejection) => {
                Self::custom(rejection.status(), ErrorCode::BadRequest, "")
            }
            Error::Model(ModelError::EntityAlreadyExists) => {
                Self::coded(ErrorCode::Conflict, "Resource already exists")
            }
            Error::CustomError(status, detail) => {
                let code = detail
                    .error
                    .and_then(|code| serde_json::from_value(serde_json::Value::String(code)).ok())
                    .unwrap_or(ErrorCode::Unknown);
                let mut api = Self::custom(status, code, detail.description.unwrap_or_default());
                api.body.errors = detail
                    .errors
                    .and_then(|errors| serde_json::from_value(errors).ok());
                api
            }
            err => Self::internal(err),
        }
    }
}

impl From<ModelError> for ApiError {
    fn from(err: ModelError) -> Self {
        loco_rs::Error::from(err).into()
    }
}

impl From<sea_orm::DbErr> for ApiError {
    fn from(err: sea_orm::DbErr) -> Self {
        Self::internal(err)
    }
}

/// A Bungie failure is a bad gateway for our clients; the details stay in
/// the logs.
impl From<bungie::Error> for ApiError {
    fn from(err: bungie::Error) -> Self {
        Self {
            cause: Some(Box::new(err)),
            ..Self::custom(
                StatusCode::BAD_GATEWAY,
                ErrorCode::BungieUnavailable,
                "Bungie.net did not answer as expected",
            )
        }
    }
}

/// A missing outfit is a 404, a share code that cannot be drawn a conflict;
/// the rest is ours.
impl From<wardrobe::Error> for ApiError {
    fn from(err: wardrobe::Error) -> Self {
        match err {
            wardrobe::Error::NotFound => Self::not_found(),
            wardrobe::Error::AlreadyExists => {
                Self::coded(ErrorCode::Conflict, "Resource already exists")
            }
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
            cdn::Error::Unavailable(_) | cdn::Error::TooLarge | cdn::Error::Closed => Self {
                cause: Some(Box::new(err)),
                ..Self::custom(
                    StatusCode::BAD_GATEWAY,
                    ErrorCode::CdnUnavailable,
                    "Bungie's CDN did not answer",
                )
            },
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

#[cfg(test)]
mod tests {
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

    #[test]
    fn a_server_function_gets_the_same_fields() {
        let err = ApiError::custom(StatusCode::CONFLICT, ErrorCode::ApplyInProgress, "busy")
            .retry_after(3);
        assert_eq!(
            FnError::from(err),
            FnError::Api {
                status: 409,
                body: ErrorBody::new(ErrorCode::ApplyInProgress, "busy"),
                retry_after: Some(3),
            }
        );
    }
}
