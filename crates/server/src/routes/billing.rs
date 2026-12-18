//! Subscription billing, Stripe Customer Portal, webhook lifecycle, and User Dashboard.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::auth::{AuthUser, GuestId, OptionalAuthUser};
use crate::billing::{self, FEATURES};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::model::PublicUser;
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
        .route("/billing/subscribe", post(subscribe))
        .route("/billing/portal", post(portal))
        .route("/billing/manual-request", post(manual_request))
        .route("/plan/{id}/purchase-link", post(create_session))
        // Raw bytes: the signature covers the exact body Stripe sent.
        .route("/billing/webhook", post(webhook))
        .route("/plan/{id}/entitlements", get(entitlements))
        .route("/dashboard", get(dashboard))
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
        "subscriptionEnabled": state.config.billing.subscription_enabled(),
        "selfHosted": state.config.is_self_hosted(),
        "priceMonthly": "RM 12/month",
        "testMode": state.config.billing.secret_key.starts_with("sk_test_"),
        // Used to render the buyer's own preview (text-only, no data leak).
        "merchantDisplayName": origin,
    }))
}

async fn subscribe(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<Value>> {
    let url = billing::create_subscription_checkout_session(&state.http, &state.config, &user).await?;
    Ok(Json(json!({ "url": url })))
}

async fn portal(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<Value>> {
    let customer_id = user
        .stripe_customer_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::bad_request(
                "Tiada rekod pelanggan Stripe ditemui untuk akaun ini. / No Stripe customer record found for this account.",
            )
        })?;
    let url = billing::create_portal_session(&state.http, &state.config, customer_id).await?;
    Ok(Json(json!({ "url": url })))
}

async fn manual_request(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let reference = body
        .get("reference")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if reference.len() < 3 {
        return Err(AppError::bad_request(
            "Sila masukkan nombor rujukan transaksi yang sah (minimum 3 aksara). / Please enter a valid transaction reference (at least 3 characters).",
        ));
    }
    let cfg = db::get_manual_payment_config(&state.pool).await?;
    let req = db::create_manual_payment(&state.pool, &user.id, &cfg.price_rm, reference).await?;
    Ok(Json(json!({ "payment": req })))
}

async fn dashboard(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
) -> AppResult<Json<Value>> {
    let free_prd_limit = db::get_free_prd_limit(&state.pool).await?;
    let plans = db::list_workspace_plan_summaries(
        &state.pool,
        user.as_ref().map(|u| u.id.as_str()),
        guest.as_deref(),
    )
    .await?;

    let total_plans = plans.len() as i64;
    let prd_ready_plans = plans.iter().filter(|p| p.document_count > 0).count() as i64;
    let total_prds: i64 = plans.iter().map(|p| p.document_count).sum();
    let total_features: i64 = plans.iter().map(|p| p.feature_count).sum();
    let total_tasks: i64 = plans.iter().map(|p| p.task_count).sum();
    let done_tasks: i64 = plans.iter().map(|p| p.done_task_count).sum();

    Ok(Json(json!({
        "user": user.as_ref().map(|u| PublicUser::from(u.clone())),
        "effectiveTier": "open_source",
        "license": "MIT",
        "isPremium": true,
        "freePrdLimit": free_prd_limit,
        "prdGenerationsUsed": user.as_ref().map_or(total_prds, |u| u.prd_generations_used),
        "remainingFreePrds": serde_json::Value::Null,
        "paymentsEnabled": false,
        "selfHosted": true,
        "hasStripeCustomer": false,
        "manualPaymentConfig": serde_json::Value::Null,
        "paymentRequests": [],
        "stats": {
            "totalPlans": total_plans,
            "prdReadyPlans": prd_ready_plans,
            "totalPrds": total_prds,
            "totalFeatures": total_features,
            "totalTasks": total_tasks,
            "doneTasks": done_tasks,
        },
        "plans": plans,
    })))
}

async fn create_session(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    crate::routes::plan::require_plan_access(
        &state,
        &plan_id,
        user.as_ref(),
        guest.as_deref(),
    )
    .await?;
    // Prefer recurring RM 12/month subscription when configured and user is signed in.
    if let Some(u) = &user {
        if state.config.billing.subscription_enabled() {
            let url = billing::create_subscription_checkout_session(&state.http, &state.config, u)
                .await?;
            return Ok(Json(json!({ "url": url })));
        }
    }

    let feature = body
        .get("feature")
        .and_then(Value::as_str)
        .unwrap_or("handoff");
    if !FEATURES.contains(&feature) {
        return Err(AppError::bad_request("Unknown feature"));
    }

    let url = billing::create_checkout_session(&state.http, &state.config, &plan_id, feature).await?;
    Ok(Json(json!({ "url": url })))
}

/// Which capabilities this plan owns — open-source mode unlocks every feature.
async fn entitlements(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    crate::routes::plan::require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref())
        .await?;
    let mut flags = serde_json::Map::new();
    for feature in FEATURES {
        flags.insert(feature.to_string(), json!(true));
    }
    let token = json!(db::ensure_access_token(&state.pool, &plan_id, "handoff").await?);
    let claim_secret = db::claim_secret_for_plan(&state.pool, &plan_id).await?;
    Ok(Json(json!({
        "features": flags,
        "handoffToken": token,
        "paymentsEnabled": false,
        "selfHosted": true,
        "claimSecret": claim_secret,
        "claimUrl": claim_secret.map(|s| format!("/api/claim/{s}")),
    })))
}

fn unix_to_iso(ts: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

async fn resolve_webhook_user_id(
    pool: &sqlx::SqlitePool,
    obj: &Value,
) -> AppResult<Option<String>> {
    if let Some(uid) = obj
        .get("client_reference_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if db::find_user_by_id(pool, uid).await?.is_some() {
            return Ok(Some(uid.to_string()));
        }
    }
    if let Some(uid) = obj
        .get("metadata")
        .and_then(|m| m.get("user_id"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if db::find_user_by_id(pool, uid).await?.is_some() {
            return Ok(Some(uid.to_string()));
        }
    }
    if let Some(cid) = obj
        .get("customer")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if let Some(user) = db::find_user_by_stripe_customer(pool, cid).await? {
            return Ok(Some(user.id));
        }
    }
    Ok(None)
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

    let now_unix = chrono::Utc::now().timestamp();
    if !billing::verify_signature_with_tolerance(
        &state.config.billing.webhook_secret,
        signature,
        &body,
        now_unix,
        300,
    ) {
        tracing::warn!("rejected stripe webhook with bad or expired signature");
        return Err(AppError::unauthorized("Invalid Stripe signature").with_code("BAD_SIGNATURE"));
    }

    let event: Value = serde_json::from_slice(&body)?;
    if let Some(event_id) = event.get("id").and_then(Value::as_str) {
        if !db::record_stripe_event_if_new(&state.pool, event_id).await? {
            return Ok(Json(json!({ "received": true, "duplicate": true })));
        }
    }
    let event_type = event.get("type").and_then(Value::as_str).unwrap_or("");
    let obj = event
        .get("data")
        .and_then(|d| d.get("object"))
        .cloned()
        .unwrap_or(Value::Null);

    match event_type {
        "checkout.session.completed" => {
            let customer_id = obj
                .get("customer")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let period_end = obj
                .get("current_period_end")
                .and_then(Value::as_i64)
                .and_then(unix_to_iso);

            if let Some(user_id) = resolve_webhook_user_id(&state.pool, &obj).await? {
                db::update_user_subscription(
                    &state.pool,
                    &user_id,
                    customer_id,
                    "active",
                    period_end.as_deref(),
                )
                .await?;
                return Ok(Json(json!({ "received": true, "userId": user_id, "status": "active" })));
            }

            // Legacy one-time per-plan fallback.
            let plan_id = obj
                .get("client_reference_id")
                .and_then(Value::as_str)
                .or_else(|| {
                    obj.get("metadata")
                        .and_then(|m| m.get("plan_id"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("");
            let feature = obj
                .get("metadata")
                .and_then(|m| m.get("feature"))
                .and_then(Value::as_str)
                .unwrap_or("handoff");
            let stripe_id = obj
                .get("id")
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .unwrap_or("");
            let email = obj
                .get("customer_details")
                .and_then(|d| d.get("email"))
                .and_then(Value::as_str);

            if plan_id.is_empty() || stripe_id.is_empty() {
                tracing::warn!(%event_type, "stripe webhook missing user/plan/stripe id");
                return Ok(Json(json!({ "received": true, "ignored": true })));
            }

            let claimed = db::insert_entitlement(&state.pool, plan_id, feature, stripe_id, email).await?;
            if claimed {
                for part in features_for(feature) {
                    if part == feature {
                        continue;
                    }
                    let _ = db::insert_entitlement(
                        &state.pool,
                        plan_id,
                        part,
                        &format!("{stripe_id}:{part}"),
                        email,
                    )
                    .await;
                }
            }
            Ok(Json(json!({ "received": true, "granted": claimed })))
        }
        "customer.subscription.updated" => {
            let Some(user_id) = resolve_webhook_user_id(&state.pool, &obj).await? else {
                tracing::warn!(%event_type, "stripe subscription update could not match user");
                return Ok(Json(json!({ "received": true, "ignored": true })));
            };
            let customer_id = obj
                .get("customer")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let status = obj
                .get("status")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("active");
            let period_end = obj
                .get("current_period_end")
                .and_then(Value::as_i64)
                .and_then(unix_to_iso);
            db::update_user_subscription(
                &state.pool,
                &user_id,
                customer_id,
                status,
                period_end.as_deref(),
            )
            .await?;
            Ok(Json(json!({ "received": true, "userId": user_id, "status": status })))
        }
        "customer.subscription.deleted" => {
            let Some(user_id) = resolve_webhook_user_id(&state.pool, &obj).await? else {
                tracing::warn!(%event_type, "stripe subscription delete could not match user");
                return Ok(Json(json!({ "received": true, "ignored": true })));
            };
            let customer_id = obj
                .get("customer")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let period_end = obj
                .get("current_period_end")
                .and_then(Value::as_i64)
                .and_then(unix_to_iso);
            db::update_user_subscription(
                &state.pool,
                &user_id,
                customer_id,
                "canceled",
                period_end.as_deref(),
            )
            .await?;
            Ok(Json(json!({ "received": true, "userId": user_id, "status": "canceled" })))
        }
        _ => Ok(Json(json!({ "received": true, "ignored": true }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn sign_stripe(secret: &str, payload: &[u8]) -> String {
        let timestamp = chrono::Utc::now().timestamp().to_string();
        let mut signed = timestamp.as_bytes().to_vec();
        signed.push(b'.');
        signed.extend_from_slice(payload);
        let sig = billing::to_hex(&billing::hmac_sha256(secret.as_bytes(), &signed));
        format!("t={timestamp},v1={sig}")
    }

    async fn setup_test_app(stripe_api_base: String) -> (Router, AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-billing-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let mut config = crate::config::Config::from_env();
        config.billing.secret_key = "sk_test_123".into();
        config.billing.webhook_secret = "whsec_test_123".into();
        config.billing.price_subscription = "price_rm12_monthly".into();
        config.billing.origin = "http://localhost:8787".into();
        config.billing.api_base = stripe_api_base;
        let state = AppState::new(pool, config).await.unwrap();
        let app = Router::new()
            .nest(
                "/api",
                crate::routes::auth::router()
                    .merge(router())
                    .merge(crate::routes::plan::router()),
            )
            .with_state(state.clone());
        (app, state, dir)
    }

    #[tokio::test]
    async fn stripe_subscription_checkout_portal_webhook_lifecycle_and_dashboard() {
        // Mock Stripe API server for checkout & portal sessions.
        let mock_stripe = Router::new()
            .route(
                "/checkout/sessions",
                post(|body: String| async move {
                    assert!(body.contains("mode=subscription"));
                    assert!(body.contains("price_rm12_monthly"));
                    Json(json!({ "id": "cs_test_sub", "url": "https://checkout.stripe.com/test-sub" }))
                }),
            )
            .route(
                "/billing_portal/sessions",
                post(|body: String| async move {
                    assert!(body.contains("customer=cus_test_999"));
                    Json(json!({ "id": "bps_test_1", "url": "https://billing.stripe.com/portal-1" }))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock_stripe).await;
        });

        let (app, state, dir) = setup_test_app(format!("http://{addr}")).await;

        // Open-source unauthenticated dashboard -> 200 OK.
        let unauth_dash = app
            .clone()
            .oneshot(Request::builder().uri("/api/dashboard").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(unauth_dash.status(), StatusCode::OK);
        let unauth_json: Value =
            serde_json::from_slice(&to_bytes(unauth_dash.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(unauth_json["effectiveTier"], "open_source");
        assert_eq!(unauth_json["selfHosted"], true);
        assert!(unauth_json["user"].is_null());

        // Register user.
        let reg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"email":"sub@example.com","password":"password123"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_res.status(), StatusCode::CREATED);
        let cookie = reg_res
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let reg_json: Value =
            serde_json::from_slice(&to_bytes(reg_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        let user_id = reg_json["user"]["id"].as_str().unwrap().to_string();

        // Create a plan owned by this user.
        let plan_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/create")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"idea":"Klinik App","language":"ms"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(plan_res.status(), StatusCode::OK);

        // Dashboard in open-source mode: unlimited access, 1 plan listed.
        let dash1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dash1.status(), StatusCode::OK);
        let dash1_json: Value =
            serde_json::from_slice(&to_bytes(dash1.into_body(), 1024 * 64).await.unwrap()).unwrap();
        assert_eq!(dash1_json["effectiveTier"], "open_source");
        assert_eq!(dash1_json["isPremium"], true);
        assert_eq!(dash1_json["selfHosted"], true);
        assert_eq!(dash1_json["plans"].as_array().unwrap().len(), 1);

        // Create subscription checkout session.
        let sub_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/subscribe")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sub_res.status(), StatusCode::OK);
        let sub_json: Value =
            serde_json::from_slice(&to_bytes(sub_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(sub_json["url"], "https://checkout.stripe.com/test-sub");

        // Bad webhook signature -> 401 BAD_SIGNATURE.
        let bad_wh = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/webhook")
                    .header("stripe-signature", "t=1700000000,v1=deadbeef")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_wh.status(), StatusCode::UNAUTHORIZED);

        // 1) checkout.session.completed -> active + stripe_customer_id stored.
        let completed_payload = serde_json::to_vec(&json!({
            "id": "evt_1",
            "type": "checkout.session.completed",
            "data": {
                "object": {
                    "id": "cs_test_sub",
                    "mode": "subscription",
                    "client_reference_id": user_id,
                    "customer": "cus_test_999"
                }
            }
        }))
        .unwrap();
        let wh1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/webhook")
                    .header(
                        "stripe-signature",
                        sign_stripe("whsec_test_123", &completed_payload),
                    )
                    .body(Body::from(completed_payload))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wh1.status(), StatusCode::OK);

        // 2) customer.subscription.updated -> sets current_period_end.
        let updated_payload = serde_json::to_vec(&json!({
            "id": "evt_2",
            "type": "customer.subscription.updated",
            "data": {
                "object": {
                    "id": "sub_1",
                    "customer": "cus_test_999",
                    "status": "active",
                    "current_period_end": 1800000000
                }
            }
        }))
        .unwrap();
        let wh2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/webhook")
                    .header(
                        "stripe-signature",
                        sign_stripe("whsec_test_123", &updated_payload),
                    )
                    .body(Body::from(updated_payload))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wh2.status(), StatusCode::OK);

        // Dashboard confirms user email & plan count.
        let dash2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let dash2_json: Value =
            serde_json::from_slice(&to_bytes(dash2.into_body(), 1024 * 64).await.unwrap()).unwrap();
        assert_eq!(dash2_json["isPremium"], true);
        assert!(dash2_json["user"]["currentPeriodEnd"].as_str().is_some());

        // Customer Portal session works.
        let portal_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/portal")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(portal_res.status(), StatusCode::OK);
        let portal_json: Value =
            serde_json::from_slice(&to_bytes(portal_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(portal_json["url"], "https://billing.stripe.com/portal-1");

        // 3) customer.subscription.deleted -> canceled.
        let deleted_payload = serde_json::to_vec(&json!({
            "id": "evt_3",
            "type": "customer.subscription.deleted",
            "data": {
                "object": {
                    "id": "sub_1",
                    "customer": "cus_test_999",
                    "status": "canceled",
                    "current_period_end": 1800000000
                }
            }
        }))
        .unwrap();
        let wh3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/webhook")
                    .header(
                        "stripe-signature",
                        sign_stripe("whsec_test_123", &deleted_payload),
                    )
                    .body(Body::from(deleted_payload))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wh3.status(), StatusCode::OK);

        let user_after = db::find_user_by_id(&state.pool, &user_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(user_after.subscription_status, "canceled");
        assert!(!user_after.is_premium());

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
