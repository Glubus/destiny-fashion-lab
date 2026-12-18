use dfl_types::error::ErrorCode;
use loco_rs::model::ModelError;

use super::ApiError;

/// What loco's own errors and the framework's `ErrorDetail` say, read back
/// into a code: the edges of the app still produce them.
impl From<loco_rs::Error> for ApiError {
    fn from(err: loco_rs::Error) -> Self {
        use loco_rs::Error;
        match err {
            Error::NotFound | Error::Model(ModelError::EntityNotFound) => Self::not_found(),
            Error::Unauthorized(_) => Self::unauthorized(),
            Error::BadRequest(message) => Self::bad_request(message),
            Error::JsonRejection(rejection) => rejection.into(),
            Error::Model(ModelError::EntityAlreadyExists) => Self::already_exists(),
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
