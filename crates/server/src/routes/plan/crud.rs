use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};

use crate::db::{self, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::PlanSummary;
use crate::routes::AppState;

use super::{full_plan, require_plan, PLAN_NOT_FOUND};

pub(super) async fn create_plan(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let byom: Option<ByomConfig> = body
        .get("byom")
        .filter(|v| !v.is_null())
        .cloned()
        .map(serde_json::from_value)
        .transpose()?;

    let resolved = llm::resolve_llm_config(&byom, &state.config.llm, false);
    if let Some(meta) = llm::sanitize_active_model(&byom) {
        db::set_setting(&state.pool, "active_llm", &meta).await?;
    }

    let plan = db::create_plan(
        &state.pool,
        body.get("idea").and_then(Value::as_str).unwrap_or(""),
        body.get("language").and_then(Value::as_str).unwrap_or("ms"),
        Some(&resolved.provider),
        Some(&resolved.model),
    )
    .await?;

    if body.get("templateSlug").and_then(Value::as_str).is_some() {
        db::update_plan(
            &state.pool,
            &plan.id,
            PlanPatch {
                status: Some("draft".into()),
                ..Default::default()
            },
        )
        .await?;
    }

    Ok(Json(json!({ "planId": plan.id })))
}

pub(super) async fn list_plans(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let plans = db::list_plans(&state.pool).await?;
    let summaries: Vec<PlanSummary> = plans
        .into_iter()
        .map(|p| PlanSummary {
            title: p.title.clone().unwrap_or_else(|| {
                p.idea.chars().take(72).collect()
            }),
            idea: p.idea.chars().take(140).collect(),
            id: p.id,
            status: p.status,
            step: p.step,
            language: p.language,
            model_provider: p.model_provider,
            model_name: p.model_name,
            created_at: p.created_at,
            updated_at: p.updated_at,
        })
        .collect();
    Ok(Json(json!({ "plans": summaries })))
}

pub(super) async fn get_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let Some(payload) = full_plan(&state, &plan_id).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    Ok(Json(serde_json::to_value(payload)?))
}

pub(super) async fn patch_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let patch: PlanPatch = serde_json::from_value(body)?;
    let Some(plan) = db::update_plan(&state.pool, &plan_id, patch).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    Ok(Json(serde_json::to_value(plan)?))
}

pub(super) async fn agent_token(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    let paid = db::has_entitlement(&state.pool, &plan.id, "handoff").await?
        || db::has_entitlement(&state.pool, &plan.id, "both").await?;
    if !paid {
        return Err(AppError::new(
            axum::http::StatusCode::PAYMENT_REQUIRED,
            "Handoff belum dibeli / Handoff not purchased",
        )
        .with_code("PAYMENT_REQUIRED"));
    }
    let token = db::ensure_access_token(&state.pool, &plan.id, "handoff").await?;
    Ok(Json(json!({ "token": token, "workspaceId": plan.id })))
}

pub(super) async fn workspace(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    Ok(Json(json!({ "workspaceId": plan.id, "workspaceName": plan.title })))
}

pub(super) async fn delete_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    db::remove_plan(&state.pool, &plan_id).await?;
    Ok(Json(json!({ "ok": true })))
}
