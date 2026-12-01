//! Paid artefact endpoints. The free BYOK flow never calls these.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::billing::{self, FEATURES};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::routes::AppState;

/// Binary split of the `both` bundle.
fn features_for(feature: &str) -> Vec<&'static str> {
    match feature {
        "both" => vec!["handoff", "prd_bundle"],
        "handoff" => vec!["handoff"],
        _ => vec!["prd_bundle"],
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/billing/status", get(status))
        .route("/plan/{id}/purchase-link", post(create_session))
        // Raw bytes: the signature covers the exact body Stripe sent.
        .route("/billing/webhook", post(webhook))
        .route("/plan/{id}/entitlements", get(entitlements))
}

async fn status(State(state): State<AppState>) -> Json<Value> {
    let origin = state
        .config
        .billing
        .origin
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    Json(json!({
        "enabled": state.config.billing.enabled(),
        "testMode": state.config.billing.secret_key.starts_with("sk_test_"),
        // Used to render the buyer's own preview (text-only, no data leak).
        "merchantDisplayName": origin,
    }))
}

async fn create_session(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let feature = body
        .get("feature")
        .and_then(Value::as_str)
        .unwrap_or("handoff");
    if !FEATURES.contains(&feature) {
        return Err(AppError::bad_request("Unknown feature"));
    }
    if db::get_plan(&state.pool, &plan_id).await?.is_none() {
        return Err(AppError::not_found("Plan not found / Pelan tidak ditemui"));
    }

    let url = billing::create_checkout_session(&state.http, &state.config, &plan_id, feature).await?;
    Ok(Json(json!({ "url": url })))
}

/// Which paid artefacts this plan owns — the UI polls this after checkout.
async fn entitlements(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let mut flags = serde_json::Map::new();
    for feature in FEATURES {
        flags.insert(
            feature.to_string(),
            json!(db::has_entitlement(&state.pool, &plan_id, feature).await?),
        );
    }
    let token = if flags.get("handoff").and_then(Value::as_bool).unwrap_or(false)
        || flags.get("both").and_then(Value::as_bool).unwrap_or(false)
    {
        json!(db::ensure_access_token(&state.pool, &plan_id, "handoff").await?)
    } else {
        Value::Null
    };
    let claim_secret = db::claim_secret_for_plan(&state.pool, &plan_id).await?;
    Ok(Json(json!({
        "features": flags,
        "handoffToken": token,
        "paymentsEnabled": state.config.billing.enabled(),
        "claimSecret": claim_secret,
        "claimUrl": claim_secret.map(|s| format!("/api/claim/{s}")),
    })))
}

async fn webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !billing::verify_signature(&state.config.billing.webhook_secret, signature, &body) {
        tracing::warn!("rejected stripe webhook with bad signature");
        return Err(AppError::unauthorized("Invalid Stripe signature").with_code("BAD_SIGNATURE"));
    }

    let event: Value = serde_json::from_slice(&body)?;
    let event_type = event.get("type").and_then(Value::as_str).unwrap_or("");
    if event_type != "checkout.session.completed" {
        return Ok(Json(json!({ "received": true, "ignored": true })));
    }

    let session = event
        .get("data")
        .and_then(|d| d.get("object"))
        .cloned()
        .unwrap_or(Value::Null);
    let plan_id = session
        .get("client_reference_id")
        .and_then(Value::as_str)
        .or_else(|| {
            session
                .get("metadata")
                .and_then(|m| m.get("plan_id"))
                .and_then(Value::as_str)
        })
        .unwrap_or("");
    let feature = session
        .get("metadata")
        .and_then(|m| m.get("feature"))
        .and_then(Value::as_str)
        .unwrap_or("handoff");
    let stripe_id = session
        .get("id")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .unwrap_or("");
    let email = session
        .get("customer_details")
        .and_then(|d| d.get("email"))
        .and_then(Value::as_str);

    if plan_id.is_empty() || stripe_id.is_empty() {
        tracing::warn!(%event_type, "stripe webhook missing plan/stripe id");
        return Ok(Json(json!({ "received": true, "ignored": true })));
    }

    // Only claim the Stripe id once; retries must not re-grant.
    let claimed = db::insert_entitlement(&state.pool, plan_id, feature, stripe_id, email).await?;
    if claimed {
        // `both` also unlocks its parts, but the parts share the purchase's
        // claim secret so one link recovers everything.
        for part in features_for(feature) {
            if part == feature {
                continue;
            }
            let _ = db::insert_entitlement(&state.pool, plan_id, part, &format!("{stripe_id}:{part}"), email)
                .await;
        }
    }
    Ok(Json(json!({ "received": true, "granted": claimed })))
}
