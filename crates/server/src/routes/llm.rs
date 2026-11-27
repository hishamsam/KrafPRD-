use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value as JsonValue};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::providers::providers;
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/llm/providers", get(list_providers))
        .route("/llm/active", post(set_active))
        .route("/llm/test", post(test_connection))
}

async fn list_providers(State(state): State<AppState>) -> AppResult<Json<JsonValue>> {
    let active = db::get_setting(&state.pool, "active_llm").await?;
    Ok(Json(json!({
        "providers": providers(),
        "serverDefault": {
            "configured": state.config.llm.configured,
            "provider": state.config.llm.provider,
            "baseUrl": state.config.llm.base_url,
            "model": state.config.llm.model,
            "prdModel": state.config.llm.prd_model,
        },
        "activeModel": active,
    })))
}

async fn set_active(
    State(state): State<AppState>,
    Json(body): Json<JsonValue>,
) -> AppResult<Json<JsonValue>> {
    let byom = ByomConfig {
        use_server_default: false,
        provider: body
            .get("provider")
            .and_then(JsonValue::as_str)
            .map(str::to_string),
        protocol: body
            .get("protocol")
            .and_then(JsonValue::as_str)
            .map(str::to_string),
        base_url: body
            .get("baseUrl")
            .and_then(JsonValue::as_str)
            .map(str::to_string),
        api_key: None,
        model: body.get("model").and_then(JsonValue::as_str).map(str::to_string),
        prd_model: body
            .get("prdModel")
            .and_then(JsonValue::as_str)
            .map(str::to_string),
        requires_key: None,
    };

    let Some(meta) = llm::sanitize_active_model(&Some(byom)) else {
        return Err(AppError::bad_request("Model and baseUrl are required"));
    };

    db::set_setting(&state.pool, "active_llm", &meta).await?;
    tracing::info!(
        provider = meta.get("provider").and_then(JsonValue::as_str).unwrap_or("?"),
        model = meta.get("model").and_then(JsonValue::as_str).unwrap_or("?"),
        "active BYOM model updated"
    );

    Ok(Json(json!({ "ok": true, "activeModel": meta })))
}

async fn test_connection(
    State(state): State<AppState>,
    Json(body): Json<JsonValue>,
) -> AppResult<Json<JsonValue>> {
    let byom: Option<ByomConfig> = body
        .get("byom")
        .filter(|v| !v.is_null())
        .cloned()
        .map(serde_json::from_value)
        .transpose()?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let result = llm::test_connection(&cfg).await?;

    let prd_cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    if prd_cfg.model != cfg.model {
        llm::test_connection(&prd_cfg).await.map_err(|mut err| {
            err.message = format!("Model PRD ({}) gagal: {}", prd_cfg.model, err.message);
            err
        })?;
    }
    Ok(Json(result))
}
