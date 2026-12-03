use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// Uniform API error. Mirrors the legacy Express error contract: `{ "error": "..." }`.
#[derive(Debug)]
pub struct AppError {
    pub status: StatusCode,
    pub message: String,
    pub code: Option<&'static str>,
}

impl AppError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code: None,
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, message)
    }

    pub fn upstream(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_GATEWAY, message)
    }

    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.message });
        if let Some(code) = self.code {
            body["code"] = json!(code);
        }
        (self.status, Json(body)).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!(error = %err, "database error");
        Self::internal("Database error")
    }
}

/// Connection failures are user-configuration problems, not model failures.
/// Replacing the raw `reqwest` text with an actionable message keeps the
/// details (the sanitized host that failed) while telling the user what to check.
fn connection_error_message(url: Option<&str>) -> String {
    match url {
        Some(url) => format!(
            "Tidak dapat menyambung ke pelayan model di {url}. Semak Base URL API dalam tetapan BYOM dan pastikan pelayan itu berjalan. / Could not connect to the model server at {url}. Check the API Base URL in BYOM settings and make sure the server is running."
        ),
        None => concat!(
            "Tidak dapat menyambung ke pelayan model. Semak Base URL API dalam tetapan BYOM. / ",
            "Could not connect to the model server. Check the API Base URL in BYOM settings."
        )
        .to_string(),
    }
}

impl From<reqwest::Error> for AppError {
    fn from(err: reqwest::Error) -> Self {
        if err.is_connect() || err.is_timeout() {
            let endpoint = err.url().map(|u| {
                let host = u.host_str().unwrap_or("");
                match u.port() {
                    Some(p) => format!("{}://{host}:{p}", u.scheme()),
                    None => format!("{}://{host}", u.scheme()),
                }
            });
            return Self::upstream(connection_error_message(endpoint.as_deref()))
                .with_code("LLM_UNREACHABLE");
        }
        tracing::error!(error = %err, "upstream reqwest error");
        Self::upstream("Upstream request failed")
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::bad_request(format!("Invalid JSON payload: {err}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_error_message_is_actionable() {
        let message = connection_error_message(Some("http://localhost:8000/v1/chat/completions"));
        assert!(message.contains("http://localhost:8000/v1/chat/completions"));
        assert!(message.contains("Base URL"));
        assert!(message.contains("BYOM"));
        assert!(message.contains("Could not connect"));
    }

    #[tokio::test]
    async fn unreachable_model_maps_to_friendly_error() {
        let error = reqwest::Client::new()
            .post("http://127.0.0.1:1/v1/chat/completions")
            .send()
            .await
            .expect_err("nothing should be listening on port 1");

        assert!(error.is_connect(), "unexpected error kind: {error:?}");
        let app_error: AppError = error.into();
        assert_eq!(app_error.code, Some("LLM_UNREACHABLE"));
        assert_eq!(app_error.status, StatusCode::BAD_GATEWAY);
        assert!(app_error.message.contains("127.0.0.1:1"));
        assert!(!app_error.message.contains("Upstream request failed"));
    }
}
