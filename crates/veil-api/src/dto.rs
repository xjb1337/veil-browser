use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use veil_core::{FingerprintConfig, OsType, VeilError};

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub running_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct GenerateFingerprintBody {
    pub seed: Option<u64>,
    pub os: Option<OsType>,
    pub browser_major: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct GenerateFingerprintResponse {
    pub fingerprint: FingerprintConfig,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportProxyBody {
    pub content: String,
    pub filename: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: String,
}

pub struct ApiError(pub VeilError);

impl From<VeilError> for ApiError {
    fn from(value: VeilError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            VeilError::NotFound(_) => StatusCode::NOT_FOUND,
            VeilError::Validation(_) => StatusCode::BAD_REQUEST,
            VeilError::Proxy(_) => StatusCode::BAD_GATEWAY,
            VeilError::Launcher(_) => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(ErrorBody {
                error: self.0.to_string(),
            }),
        )
            .into_response()
    }
}
