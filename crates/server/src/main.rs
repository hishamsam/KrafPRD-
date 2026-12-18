mod auth;
mod billing;
mod config;
mod db;
mod error;
mod llm;
mod model;
mod prompts;
mod providers;
mod rag;
mod routes;
mod spa;
mod util;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, MethodRouter};
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::routes::AppState;
use crate::spa::SpaIndex;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "krafprd_server=info,tower_http=warn".into()),
        )
        .init();

    let config = Config::from_env();
    let pool = db::init_pool(&config.data_dir).await?;
    if let Err(err) = rag::ensure_global_corpus(&pool).await {
        tracing::warn!(error = %err, "failed to pre-seed global RAG playbooks");
    }
    let state = AppState::new(pool, config.clone()).await?;

    let api = Router::new()
        .route("/health", get(health))
        .merge(routes::auth::router())
        .merge(routes::admin::router())
        .merge(routes::llm::router())
        .merge(routes::billing::router())
        .merge(routes::support::router())
        .merge(routes::plan::router())
        // Local development helper: proxy BYOM calls to a model server that does
        // not send CORS headers (e.g. a local mock). Disabled unless enabled via env.
        .merge(routes::mock_proxy::router());

    // Index responses go through `SpaIndex` so the optional Umami tracker can
    // be injected from runtime env (same image, no rebuild). Directory indexes
    // are disabled so `/` and `/index.html` both flow through the handler.
    let spa: MethodRouter<AppState> = get({
        let spa = SpaIndex::new(config.static_dir.join("index.html"), config.umami.clone());
        move || {
            let spa = spa.clone();
            async move { spa.serve().await }
        }
    });
    let static_files = ServeDir::new(&config.static_dir)
        .append_index_html_on_directories(false)
        .fallback(spa.clone().with_state(state.clone()));

    // The SPA is served same-origin, so only the configured origin (plus
    // localhost dev) may call the API cross-origin.
    let allowed_origin = config
        .billing
        .origin
        .parse::<axum::http::HeaderValue>()
        .ok();
    let cors = match allowed_origin {
        Some(origin) => CorsLayer::new()
            .allow_origin(origin)
            .allow_methods(tower_http::cors::Any)
            .allow_headers(tower_http::cors::Any),
        None => CorsLayer::new(),
    };

    let app = Router::new()
        .nest("/api", api)
        .route("/index.html", spa)
        .fallback_service(static_files)
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(cors)
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            axum::http::HeaderValue::from_static("nosniff"),
        ))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            axum::http::header::X_FRAME_OPTIONS,
            axum::http::HeaderValue::from_static("DENY"),
        ))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            axum::http::header::REFERRER_POLICY,
            axum::http::HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await?;
    tracing::info!("KrafPRD server listening on http://localhost:{}", config.port);

    if config.llm.configured {
        tracing::info!(
            provider = %config.llm.provider,
            base_url = %config.llm.base_url,
            model = %config.llm.model,
            "fallback LLM configured"
        );
    } else {
        tracing::info!("BYOM mode active — configure your AI provider & model in the UI");
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "brand": "KrafPRD" }))
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
