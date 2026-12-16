//! 统一错误：REST 响应体固定为 `{"error": code, "message": ...}`。

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug, Clone, PartialEq)]
pub enum HubError {
    Unauthorized(String),
    NotFound(String),
    AlreadyRunning(String),
    NotRunning(String),
    /// 资源仍被占用或引用，当前操作无法执行。
    Conflict(String),
    InvalidParams(String),
    SpawnFailed(String),
    Internal(String),
}

impl HubError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized(_) => "unauthorized",
            Self::NotFound(_) => "not_found",
            Self::AlreadyRunning(_) => "already_running",
            Self::NotRunning(_) => "not_running",
            Self::Conflict(_) => "conflict",
            Self::InvalidParams(_) => "invalid_params",
            Self::SpawnFailed(_) => "spawn_failed",
            Self::Internal(_) => "internal",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Unauthorized(message)
            | Self::NotFound(message)
            | Self::AlreadyRunning(message)
            | Self::NotRunning(message)
            | Self::Conflict(message)
            | Self::InvalidParams(message)
            | Self::SpawnFailed(message)
            | Self::Internal(message) => message,
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::AlreadyRunning(_) => StatusCode::CONFLICT,
            Self::NotRunning(_) => StatusCode::CONFLICT,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::InvalidParams(_) => StatusCode::BAD_REQUEST,
            Self::SpawnFailed(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl std::fmt::Display for HubError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for HubError {}

impl From<std::io::Error> for HubError {
    fn from(error: std::io::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl IntoResponse for HubError {
    fn into_response(self) -> Response {
        let status = self.status();
        let body = crate::model::ErrorBody {
            error: self.code().to_string(),
            message: self.message().to_string(),
        };
        (status, Json(body)).into_response()
    }
}
