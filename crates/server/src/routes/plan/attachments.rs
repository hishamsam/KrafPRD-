use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{GuestId, OptionalAuthUser};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::rag::{self, RagStage};
use crate::routes::AppState;

use super::require_plan_access;

pub(super) async fn plan_rag_status(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref()).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Prd,
        None,
    )
    .await?;
    Ok(Json(json!({
        "indexedChunks": pack.total_indexed_chunks,
        "retrievedChunks": pack.total_retrieved(),
        "detectedDomains": pack.detected_domains,
        "webSources": pack.web_sources,
        "unresolvedCount": pack.unresolved_gaps.len(),
        "attachmentCount": attachments.len(),
    })))
}

pub(super) async fn refresh_plan_web_rag(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref()).await?;
    let web_sources = rag::ensure_web_rag_for_idea(&state.pool, &plan, true).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Questions,
        None,
    )
    .await?;
    Ok(Json(json!({
        "indexedChunks": pack.total_indexed_chunks,
        "retrievedChunks": pack.total_retrieved(),
        "detectedDomains": pack.detected_domains,
        "webSources": web_sources,
        "unresolvedCount": pack.unresolved_gaps.len(),
        "attachmentCount": attachments.len(),
    })))
}

pub(super) async fn add_attachment(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref()).await?;
    let Some(file_name) = body
        .get("fileName")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
    else {
        return Err(AppError::bad_request("fileName required"));
    };
    let mime = body
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("text/plain");
    let text = body.get("text").and_then(Value::as_str).unwrap_or("");

    let attachment = db::add_attachment(&state.pool, &plan_id, file_name, mime, text).await?;
    if let Ok(all_att) = db::list_attachments(&state.pool, &plan_id).await {
        let latest = db::latest_document(&state.pool, &plan_id).await.ok().flatten();
        let _ = rag::sync_plan_index(
            &state.pool,
            &plan,
            &all_att,
            latest.as_ref().map(|d| d.content.as_str()),
        )
        .await;
    }
    Ok(Json(json!({ "attachment": attachment })))
}

pub(super) async fn remove_attachment_by_id(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path((plan_id, attachment_id)): Path<(String, String)>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref()).await?;
    db::remove_attachment(&state.pool, &plan_id, &attachment_id).await?;
    if let Ok(all_att) = db::list_attachments(&state.pool, &plan_id).await {
        let latest = db::latest_document(&state.pool, &plan_id).await.ok().flatten();
        let _ = rag::sync_plan_index(
            &state.pool,
            &plan,
            &all_att,
            latest.as_ref().map(|d| d.content.as_str()),
        )
        .await;
    }
    Ok(Json(json!({ "ok": true })))
}
