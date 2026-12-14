//! The error of a request: what the controllers turn domain failures into.
//!
//! The domain crates cannot implement `From<their error> for loco_rs::Error`
//! (neither type is theirs), so the conversions are here. For now an
//! `ApiError` holds the loco error that answers the request; every
//! conversion gives the status and body the failure had before.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use loco_rs::{controller::ErrorDetail, model::ModelError};

use accounts::sessions;

use crate::models::apply_outfit::PlanError;

/// A failed request, answered as loco answers its own errors.
#[derive(Debug)]
pub struct ApiError(loco_rs::Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

/// For handlers that still return loco's error.
impl From<ApiError> for loco_rs::Error {
    fn from(err: ApiError) -> Self {
        err.0
    }
}

impl From<loco_rs::Error> for ApiError {
    fn from(err: loco_rs::Error) -> Self {
        Self(err)
    }
}

impl From<ModelError> for ApiError {
    fn from(err: ModelError) -> Self {
        Self(err.into())
    }
}

impl From<sea_orm::DbErr> for ApiError {
    fn from(err: sea_orm::DbErr) -> Self {
        Self(err.into())
    }
}

/// A Bungie failure is a bad gateway for our clients; the details stay in
/// the logs.
impl From<bungie::Error> for ApiError {
    fn from(err: bungie::Error) -> Self {
        tracing::warn!(%err, "Bungie call failed");
        Self(loco_rs::Error::CustomError(
            StatusCode::BAD_GATEWAY,
            ErrorDetail::new(
                "bungie_unavailable",
                "Bungie.net did not answer as expected",
            ),
        ))
    }
}

impl From<sessions::Error> for ApiError {
    fn from(err: sessions::Error) -> Self {
        match err {
            sessions::Error::Bungie(err) => err.into(),
            sessions::Error::Model(err) => err.into(),
            sessions::Error::Db(err) => err.into(),
        }
    }
}

impl From<PlanError> for ApiError {
    fn from(err: PlanError) -> Self {
        match err {
            PlanError::NoCharacter => Self(loco_rs::Error::NotFound),
            err @ PlanError::WrongClass(_) => Self(loco_rs::Error::BadRequest(err.to_string())),
            PlanError::Bungie(err) => err.into(),
            PlanError::Model(err) => err.into(),
        }
    }
}
