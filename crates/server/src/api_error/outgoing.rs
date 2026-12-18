use server_fns::FnError;

use super::ApiError;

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

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use dfl_types::error::{ErrorBody, ErrorCode};

    use super::*;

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
