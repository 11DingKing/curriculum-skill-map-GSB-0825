use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// Errors that can be returned by the repository / API layer.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("version not found: {0}")]
    NotFound(String),

    #[error("version already published: {0}")]
    AlreadyPublished(String),

    #[error("parent version must be published: {0}")]
    ParentNotPublished(String),

    #[error("version with label already exists: {0}")]
    VersionExists(String),

    #[error("graph validation failed: {0}")]
    Validation(String),

    #[error("database error: {0}")]
    Database(String),
}

impl ApiError {
    fn status_code(&self) -> StatusCode {
        match self {
            ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::AlreadyPublished(_) => StatusCode::CONFLICT,
            ApiError::ParentNotPublished(_) => StatusCode::CONFLICT,
            ApiError::VersionExists(_) => StatusCode::CONFLICT,
            ApiError::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = Json(json!({
            "error": self.to_string(),
            "status": status.as_u16(),
        }));
        (status, body).into_response()
    }
}

impl From<curriculum_domain::GraphError> for ApiError {
    fn from(e: curriculum_domain::GraphError) -> Self {
        ApiError::Validation(e.to_string())
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
