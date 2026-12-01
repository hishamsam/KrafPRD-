//! Support and recovery endpoints.
//!
//! - `/claim/{secret}` is public: it is the buyer's own opaque link.
//! - `/admin/*` is guarded by `X-Admin-Key` and is 404 when `ADMIN_KEY` is unset.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::routes::AppState;
use std::collections::HashMap;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/claim/{secret}", get(claim))
        .route("/admin/purchases", get(purchases))
        .route("/admin/purchases/{stripe_id}/rotate", post(rotate))
}

/// Buyer recovery: their purchase list plus the handoff token for each plan.
async fn claim(
    State(state): State<AppState>,
    Path(secret): Path<String>,
) -> AppResult<Json<Value>> {
    if !secret.starts_with("cl_") {
        return Err(AppError::not_found("Claim link not found / Pautan tidak ditemui"));
    }
    let rows = db::entitlements_by_claim(&state.pool, &secret).await?;
    let plan_id = rows
        .iter()
        .find(|(_, feature, _)| feature == "handoff")
        .map(|(plan_id, _, _)| plan_id.clone())
        .ok_or_else(|| AppError::not_found("Claim link not found / Pautan tidak ditemui"))?;
    let plan = db::get_plan(&state.pool, &plan_id).await?;
    let token = db::ensure_access_token(&state.pool, &plan_id, "handoff").await?;

    Ok(Json(json!({
        "planId": plan_id,
        "title": plan.as_ref().and_then(|p| p.title.clone()),
        "handoffToken": token,
        "features": rows.iter().map(|(_, f, _)| f.clone()).collect::<Vec<_>>(),
        "handoffUrl": format!("/api/plan/{plan_id}/agent-handoff?context7=1&token={token}"),
    })))
}

fn require_admin(state: &AppState, headers: &HeaderMap) -> AppResult<()> {
    // Unset key means the whole surface does not exist.
    if state.config.admin_key.is_empty() {
        return Err(AppError::not_found("Not found"));
    }
    let provided = headers
        .get("x-admin-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if constant_time_eq(provided.as_bytes(), state.config.admin_key.as_bytes()) {
        Ok(())
    } else {
        Err(AppError::unauthorized("Invalid admin key"))
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn purchases(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    let email = query.get("email").map(String::as_str).filter(|e| !e.is_empty());
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(1, 200);
    let rows = db::recent_purchases(&state.pool, email, limit).await?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "planId": r.plan_id,
                "feature": r.feature,
                "stripeId": r.stripe_id,
                "email": r.email,
                "claimSecret": r.claim_secret,
                "createdAt": r.created_at,
            })
        })
        .collect();
    Ok(Json(json!({ "purchases": items })))
}

async fn rotate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(stripe_id): Path<String>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    let secret = db::rotate_claim_secret(&state.pool, &stripe_id)
        .await?
        .ok_or_else(|| AppError::not_found("Purchase not found / Pembelian tidak ditemui"))?;
    Ok(Json(json!({
        "claimSecret": secret,
        "claimUrl": format!("/api/claim/{secret}"),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_behaves_like_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"", b"a"));
    }
}