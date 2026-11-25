//! Development-only pass-through for BYOM upstreams that cannot send CORS
//! headers (for example a local mock model server running in a browser E2E).
//!
//! Enable with `SPECKRAF_MOCK_UPSTREAM=http://127.0.0.1:8899` and point the
//! BYOM base URL at `<server>/mock/v1`. Requests are forwarded verbatim and the
//! upstream response is streamed back, so SSE works unchanged.
//!
//! Disabled entirely (route still mounted, but returns 404) when unset.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;

use crate::routes::AppState;

use std::sync::OnceLock;

fn proxy_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .tcp_nodelay(true)
            .build()
            .expect("failed to build proxy HTTP client")
    })
}

pub fn router() -> Router<AppState> {
    Router::new().route("/mock/{*rest}", any(forward))
}

async fn forward(State(state): State<AppState>, request: Request) -> Response {
    let Ok(upstream) = std::env::var("SPECKRAF_MOCK_UPSTREAM") else {
        return (StatusCode::NOT_FOUND, "mock upstream disabled").into_response();
    };
    let upstream = upstream.trim_end_matches('/').to_string();
    let raw_path = request.uri().path();
    let path = raw_path
        .strip_prefix("/api/mock")
        .or_else(|| raw_path.strip_prefix("/mock"))
        .unwrap_or(raw_path);
    let query = request
        .uri()
        .query()
        .map(|value| format!("?{value}"))
        .unwrap_or_default();
    let url = format!("{upstream}{path}{query}");
    let _ = &state;

    let method = request.method().clone();
    let mut headers = reqwest::header::HeaderMap::new();
    for (name, value) in request.headers() {
        if matches!(
            name.as_str(),
            "host" | "content-length" | "accept-encoding" | "connection"
        ) {
            continue;
        }
        if let Ok(parsed) = reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()) {
            headers.insert(parsed, value.clone());
        }
    }

    let body = axum::body::to_bytes(request.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap_or_default();

    let upstream_response = match proxy_client()
        .request(method, &url)
        .headers(headers)
        .body(body)
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("mock upstream error: {error}"),
            )
                .into_response()
        }
    };

    let status = upstream_response.status();
    let content_type = upstream_response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("application/json")
        .to_string();

    let stream = upstream_response.bytes_stream();
    let body = Body::from_stream(stream);

    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
