use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{AdminAuth, OptionalAuthUser};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::model::{AdminUserSummary, ManualPaymentConfig};
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/analytics", get(analytics))
        .route("/admin/users", get(list_users))
        .route("/admin/users/{id}/tier", patch(update_user_tier))
        .route("/admin/users/{id}/role", patch(update_user_role))
        .route(
            "/admin/users/{id}/subscription",
            patch(update_user_subscription),
        )
        .route("/admin/settings", get(get_settings).put(update_settings))
        .route("/admin/payments", get(list_payments))
        .route("/admin/payments/{id}/approve", post(approve_payment))
        .route("/admin/payments/{id}/reject", post(reject_payment))
}

#[derive(Debug, Deserialize)]
struct UserSearchQuery {
    q: Option<String>,
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateTierBody {
    #[serde(alias = "tier")]
    tier_override: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateRoleBody {
    role: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateSubscriptionBody {
    subscription_status: String,
    #[serde(default)]
    current_period_end: Option<String>,
    #[serde(default)]
    extend_days: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateSettingsBody {
    free_prd_limit: i64,
    #[serde(default)]
    manual_payment: Option<ManualPaymentConfig>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ReviewPaymentBody {
    #[serde(default)]
    admin_note: Option<String>,
}

async fn analytics(
    State(state): State<AppState>,
    _admin: AdminAuth,
) -> AppResult<Json<Value>> {
    let data = db::get_admin_analytics(&state.pool).await?;
    Ok(Json(serde_json::to_value(data)?))
}

async fn list_users(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Query(query): Query<UserSearchQuery>,
) -> AppResult<Json<Value>> {
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let rows = db::list_users_admin(&state.pool, query.q.as_deref(), limit).await?;
    let users: Vec<AdminUserSummary> = rows.into_iter().map(AdminUserSummary::from).collect();
    Ok(Json(json!({ "users": users })))
}

async fn update_user_tier(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Path(user_id): Path<String>,
    Json(body): Json<UpdateTierBody>,
) -> AppResult<Json<Value>> {
    let normalized = match body.tier_override.trim() {
        "none" | "free" => "none",
        "free_premium" => "free_premium",
        _ => {
            return Err(AppError::bad_request(
                "Tahap tidak sah. Gunakan 'free' atau 'free_premium'. / Invalid tier. Use 'free' or 'free_premium'.",
            ));
        }
    };

    let updated = db::update_user_tier_override(&state.pool, &user_id, normalized)
        .await?
        .ok_or_else(|| AppError::not_found("Pengguna tidak ditemui. / User not found."))?;

    Ok(Json(json!({
        "user": AdminUserSummary::from(updated),
    })))
}

async fn update_user_role(
    State(state): State<AppState>,
    _admin: AdminAuth,
    OptionalAuthUser(acting_user): OptionalAuthUser,
    Path(user_id): Path<String>,
    Json(body): Json<UpdateRoleBody>,
) -> AppResult<Json<Value>> {
    let role = match body.role.trim() {
        "admin" => "admin",
        "user" => "user",
        _ => {
            return Err(AppError::bad_request(
                "Peranan tidak sah. Gunakan 'admin' atau 'user'. / Invalid role. Use 'admin' or 'user'.",
            ));
        }
    };

    if role == "user" {
        if let Some(ref actor) = acting_user {
            if actor.id == user_id {
                return Err(AppError::bad_request(
                    "Anda tidak boleh menurunkan peranan akaun anda sendiri. / You cannot demote your own account.",
                ));
            }
        }
        let target = db::find_user_by_id(&state.pool, &user_id)
            .await?
            .ok_or_else(|| AppError::not_found("Pengguna tidak ditemui. / User not found."))?;
        if state.config.is_admin_email(&target.email) {
            return Err(AppError::bad_request(
                "E-mel ini ditetapkan sebagai admin kekal dalam ADMIN_EMAILS. / This email is configured as a permanent admin in ADMIN_EMAILS.",
            ));
        }
    }

    let mut ba_role = even_better_auth::db::Record::new();
    ba_role.insert("role".into(), json!(role));
    state
        .auth
        .context()
        .internal_adapter
        .update_user(&user_id, ba_role)
        .await
        .map_err(crate::auth::better_auth_error)?;
    let updated = db::update_user_role_returning(&state.pool, &user_id, role)
        .await?
        .ok_or_else(|| AppError::not_found("Pengguna tidak ditemui. / User not found."))?;

    Ok(Json(json!({
        "user": AdminUserSummary::from(updated),
    })))
}

fn parse_admin_period_end(raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let dt = date
            .and_hms_opt(23, 59, 59)
            .ok_or_else(|| AppError::bad_request("Tarikh tidak sah. / Invalid date."))?;
        let utc = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc);
        return Ok(Some(utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)));
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Ok(Some(
            dt.with_timezone(&chrono::Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ));
    }
    Err(AppError::bad_request(
        "Format tarikh bil tidak sah. Gunakan YYYY-MM-DD atau ISO-8601. / Invalid billing date format. Use YYYY-MM-DD or ISO-8601.",
    ))
}

async fn update_user_subscription(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Path(user_id): Path<String>,
    Json(body): Json<UpdateSubscriptionBody>,
) -> AppResult<Json<Value>> {
    let status = match body.subscription_status.trim() {
        "active" => "active",
        "trialing" => "trialing",
        "past_due" => "past_due",
        "canceled" => "canceled",
        "inactive" => "inactive",
        _ => {
            return Err(AppError::bad_request(
                "Status langganan tidak sah. Gunakan 'active', 'trialing', 'past_due', 'canceled', atau 'inactive'. / Invalid subscription status.",
            ));
        }
    };

    let existing = db::find_user_by_id(&state.pool, &user_id)
        .await?
        .ok_or_else(|| AppError::not_found("Pengguna tidak ditemui. / User not found."))?;

    let period_end: Option<String> = if let Some(days) = body.extend_days {
        if !(1..=3650).contains(&days) {
            return Err(AppError::bad_request(
                "Tempoh lanjutan mestilah antara 1 hingga 3650 hari. / Extension days must be between 1 and 3650.",
            ));
        }
        let now_utc = chrono::Utc::now();
        let base = existing
            .current_period_end
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .filter(|dt| *dt > now_utc)
            .unwrap_or(now_utc);
        Some(
            (base + chrono::Duration::days(days))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        )
    } else if let Some(ref raw_date) = body.current_period_end {
        parse_admin_period_end(raw_date)?
    } else if matches!(status, "inactive" | "canceled") {
        None
    } else if matches!(status, "active" | "trialing") {
        let now_utc = chrono::Utc::now();
        let existing_valid = existing
            .current_period_end
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .filter(|dt| *dt > now_utc);
        Some(
            existing_valid
                .unwrap_or_else(|| now_utc + chrono::Duration::days(30))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        )
    } else {
        existing.current_period_end.clone()
    };

    let updated = db::update_user_subscription_admin(
        &state.pool,
        &user_id,
        status,
        period_end.as_deref(),
    )
    .await?
    .ok_or_else(|| AppError::not_found("Pengguna tidak ditemui. / User not found."))?;

    Ok(Json(json!({
        "user": AdminUserSummary::from(updated),
    })))
}

async fn get_settings(
    State(state): State<AppState>,
    _admin: AdminAuth,
) -> AppResult<Json<Value>> {
    let free_prd_limit = db::get_free_prd_limit(&state.pool).await?;
    let manual_payment = db::get_manual_payment_config(&state.pool).await?;
    Ok(Json(json!({
        "freePrdLimit": free_prd_limit,
        "manualPayment": manual_payment,
    })))
}

async fn update_settings(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Json(body): Json<UpdateSettingsBody>,
) -> AppResult<Json<Value>> {
    if body.free_prd_limit < 0 || body.free_prd_limit > 10_000 {
        return Err(AppError::bad_request(
            "Had PRD percuma mestilah antara 0 dan 10000. / Free PRD limit must be between 0 and 10000.",
        ));
    }
    db::set_setting(
        &state.pool,
        "free_prd_limit",
        &serde_json::json!(body.free_prd_limit),
    )
    .await?;

    if let Some(ref mp) = body.manual_payment {
        if mp.price_rm.trim().is_empty() {
            return Err(AppError::bad_request(
                "Harga RM tidak boleh kosong. / Price in RM cannot be empty.",
            ));
        }
        let qr = mp.qr_image_url.trim();
        let valid_qr = qr.is_empty()
            || qr.starts_with("https://")
            || qr.starts_with("data:image/png;base64,")
            || qr.starts_with("data:image/jpeg;base64,")
            || qr.starts_with("data:image/jpg;base64,")
            || qr.starts_with("data:image/webp;base64,")
            || qr.starts_with("data:image/gif;base64,");
        if !valid_qr {
            return Err(AppError::bad_request(
                "URL gambar QR mestilah https:// atau data:image/*;base64. / QR image URL must be https:// or a base64 image data URI.",
            ));
        }
        db::set_manual_payment_config(&state.pool, mp).await?;
    }
    let manual_payment = db::get_manual_payment_config(&state.pool).await?;

    Ok(Json(json!({
        "freePrdLimit": body.free_prd_limit,
        "manualPayment": manual_payment,
    })))
}

async fn list_payments(
    State(state): State<AppState>,
    _admin: AdminAuth,
) -> AppResult<Json<Value>> {
    let payments = db::list_admin_manual_payments(&state.pool).await?;
    Ok(Json(json!({ "payments": payments })))
}

async fn approve_payment(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Path(payment_id): Path<String>,
    body: Option<Json<ReviewPaymentBody>>,
) -> AppResult<Json<Value>> {
    let note = body.and_then(|b| b.0.admin_note);
    let updated = db::review_manual_payment(&state.pool, &payment_id, true, note.as_deref())
        .await?
        .ok_or_else(|| AppError::not_found("Rekod bayaran tidak ditemui. / Payment request not found."))?;
    Ok(Json(json!({ "payment": updated })))
}

async fn reject_payment(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Path(payment_id): Path<String>,
    body: Option<Json<ReviewPaymentBody>>,
) -> AppResult<Json<Value>> {
    let note = body.and_then(|b| b.0.admin_note);
    let updated = db::review_manual_payment(&state.pool, &payment_id, false, note.as_deref())
        .await?
        .ok_or_else(|| AppError::not_found("Rekod bayaran tidak ditemui. / Payment request not found."))?;
    Ok(Json(json!({ "payment": updated })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::{auth, billing, support};
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn test_app(state: AppState) -> Router {
        Router::new()
            .nest(
                "/api",
                Router::new()
                    .merge(auth::router())
                    .merge(billing::router())
                    .merge(support::router())
                    .merge(router()),
            )
            .with_state(state)
    }

    async fn test_state(admin_key: &str, admin_emails: Vec<&str>) -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-admin-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let mut cfg = crate::config::Config::from_env();
        cfg.admin_key = admin_key.to_string();
        cfg.admin_emails = admin_emails
            .into_iter()
            .map(crate::auth::normalize_email)
            .collect();
        (AppState::new(pool, cfg).await.unwrap(), dir)
    }

    fn cookie_pair(set_cookie: &str) -> String {
        set_cookie
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    }

    async fn register_and_cookie(app: &Router, email: &str, password: &str) -> (String, String) {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": email, "password": password }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let cookie = cookie_pair(res.headers().get(SET_COOKIE).unwrap().to_str().unwrap());
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let id = body["user"]["id"].as_str().unwrap().to_string();
        (id, cookie)
    }

    #[tokio::test]
    async fn admin_endpoints_enforce_auth_and_allow_admin_role_or_key() {
        let (state, dir) = test_state("secret-admin-key", vec!["boss@example.com"]).await;
        let app = test_app(state);

        // 1. Unauthenticated -> 401
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 2. Invalid X-Admin-Key -> 401
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header("x-admin-key", "wrong-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 3. Regular user -> 403
        let (_user_id, user_cookie) =
            register_and_cookie(&app, "regular@example.com", "password123").await;
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header(COOKIE, &user_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // 4. Valid X-Admin-Key -> 200
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header("x-admin-key", "secret-admin-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 5. User matching ADMIN_EMAILS -> elevated to admin on register & allowed -> 200
        let (_admin_id, admin_cookie) =
            register_and_cookie(&app, "BOSS@Example.com", "password123").await;
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header(COOKIE, &admin_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn admin_analytics_counts_users_tiers_plans_and_prds() {
        let (state, dir) = test_state("", vec!["admin@example.com"]).await;
        let app = test_app(state.clone());

        let (_admin_id, admin_cookie) =
            register_and_cookie(&app, "admin@example.com", "password123").await;
        let (sub_id, _sub_cookie) =
            register_and_cookie(&app, "sub@example.com", "password123").await;
        let (fp_id, _fp_cookie) =
            register_and_cookie(&app, "fp@example.com", "password123").await;

        db::update_user_subscription(&state.pool, &sub_id, Some("cus_1"), "active", None)
            .await
            .unwrap();
        db::update_user_tier_override(&state.pool, &fp_id, "free_premium")
            .await
            .unwrap();

        let plan = db::create_plan(&state.pool, "Idea 1", "en", None, None)
            .await
            .unwrap();
        db::save_document(&state.pool, &plan.id, "# PRD 1")
            .await
            .unwrap();
        db::save_document(&state.pool, &plan.id, "# PRD 2")
            .await
            .unwrap();

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header(COOKIE, &admin_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["totalUsers"], 3);
        assert_eq!(body["activeSubscribers"], 1);
        assert_eq!(body["freePremiumUsers"], 1);
        assert_eq!(body["freeTierUsers"], 1);
        assert_eq!(body["totalPlans"], 1);
        assert_eq!(body["totalPrdsGenerated"], 2);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn admin_can_search_users_toggle_free_premium_and_update_free_prd_limit() {
        let (state, dir) = test_state("", vec!["admin@example.com"]).await;
        let app = test_app(state);

        let (_admin_id, admin_cookie) =
            register_and_cookie(&app, "admin@example.com", "password123").await;
        let (alice_id, alice_cookie) =
            register_and_cookie(&app, "alice@example.com", "password123").await;
        let (_bob_id, _bob_cookie) =
            register_and_cookie(&app, "bob@example.com", "password123").await;

        // Search for alice
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/users?q=alice")
                    .header(COOKIE, &admin_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let search_body: Value = serde_json::from_slice(&bytes).unwrap();
        let users = search_body["users"].as_array().unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0]["email"], "alice@example.com");
        assert_eq!(users[0]["effectiveTier"], "free");

        // Upgrade alice to free_premium
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{alice_id}/tier"))
                    .header(COOKIE, &admin_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "tier": "free_premium" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let patch_body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(patch_body["user"]["tierOverride"], "free_premium");
        assert_eq!(patch_body["user"]["effectiveTier"], "free_premium");

        // Verify alice's dashboard reflects open-source unlimited access
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &alice_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let dash: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(dash["isPremium"], true);
        assert_eq!(dash["effectiveTier"], "open_source");

        // Revert alice to free
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{alice_id}/tier"))
                    .header(COOKIE, &admin_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "tier": "free" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // Update free_prd_limit to 5
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/admin/settings")
                    .header(COOKIE, &admin_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "freePrdLimit": 5 }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let settings: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(settings["freePrdLimit"], 5);

        // Verify alice's dashboard remains open_source with unlimited access
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &alice_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let dash: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(dash["isPremium"], true);
        assert_eq!(dash["effectiveTier"], "open_source");
        assert_eq!(dash["freePrdLimit"], 5);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn manual_qr_payment_settings_request_and_admin_approval() {
        let (state, dir) = test_state("manual_qr", vec!["admin@example.com"]).await;
        let app = test_app(state);

        let (_, admin_cookie) = register_and_cookie(&app, "admin@example.com", "password123").await;
        let (_, user_cookie) = register_and_cookie(&app, "buyer@example.com", "password123").await;

        // Admin configures manual QR payment settings
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/admin/settings")
                    .header(COOKIE, &admin_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "freePrdLimit": 2,
                            "manualPayment": {
                                "priceRm": "15",
                                "qrImageUrl": "data:image/png;base64,TESTQR",
                                "accountName": "KrafPRD Studio",
                                "instructions": "Scan DuitNow QR and submit reference",
                                "whatsapp": "+60123456789"
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // User submits manual payment reference
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/billing/manual-request")
                    .header(COOKIE, &user_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "reference": "DN-998877" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let created: Value = serde_json::from_slice(&bytes).unwrap();
        let payment_id = created["payment"]["id"].as_str().unwrap().to_string();
        assert_eq!(created["payment"]["amountRm"], "15");
        assert_eq!(created["payment"]["status"], "pending");

        // Admin approves payment
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/admin/payments/{payment_id}/approve"))
                    .header(COOKIE, &admin_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // User dashboard stays in open_source mode without paywall gating
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &user_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let dash: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(dash["isPremium"], true);
        assert_eq!(dash["effectiveTier"], "open_source");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn admin_can_promote_and_demote_user_role() {
        let (state, dir) = test_state("secret-admin-key", vec![]).await;
        let app = test_app(state);
        let (user_id, user_cookie) =
            register_and_cookie(&app, "member@example.com", "password123").await;

        // Non-admin cannot change role.
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/role"))
                    .header(COOKIE, &user_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "role": "admin" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::FORBIDDEN);

        // Admin promotes user -> admin.
        let promote = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/role"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "role": "admin" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(promote.status(), StatusCode::OK);
        let p_body: Value =
            serde_json::from_slice(&to_bytes(promote.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(p_body["user"]["role"], "admin");

        // Admin demotes admin -> user.
        let demote = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/role"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "role": "user" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(demote.status(), StatusCode::OK);
        let d_body: Value =
            serde_json::from_slice(&to_bytes(demote.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(d_body["user"]["role"], "user");

        // Invalid role returns 400.
        let bad = app
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/role"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "role": "superadmin" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn admin_can_manage_manual_subscription_status_and_billing_date() {
        let (state, dir) = test_state("secret-admin-key", vec!["admin@example.com"]).await;
        let app = test_app(state);
        let (_, _admin_cookie) =
            register_and_cookie(&app, "admin@example.com", "password123").await;
        let (user_id, user_cookie) =
            register_and_cookie(&app, "manualsub@example.com", "password123").await;

        // 1. Activate manual subscription with +30 days
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "active",
                            "extendDays": 30
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(body["user"]["subscriptionStatus"], "active");
        assert_eq!(body["user"]["effectiveTier"], "subscription");
        let first_end = body["user"]["currentPeriodEnd"].as_str().unwrap().to_string();

        // 2. Extend by another 30 days -> should stack on top of first_end
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "active",
                            "extendDays": 30
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body2: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        let second_end = body2["user"]["currentPeriodEnd"].as_str().unwrap().to_string();
        assert!(second_end > first_end);

        // 3. Set custom YYYY-MM-DD date and verify dashboard reflects it
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "active",
                            "currentPeriodEnd": "2028-06-15"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let dash_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/dashboard")
                    .header(COOKIE, &user_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dash_res.status(), StatusCode::OK);
        let dash: Value =
            serde_json::from_slice(&to_bytes(dash_res.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(dash["isPremium"], true);
        assert_eq!(dash["effectiveTier"], "open_source");
        assert_eq!(dash["user"]["subscriptionStatus"], "active");
        assert_eq!(dash["user"]["currentPeriodEnd"], "2028-06-15T23:59:59Z");

        // 4. Past date reports as "expired" and drops from activeSubscribers
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "active",
                            "currentPeriodEnd": "2020-01-01"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let expired_body: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(expired_body["user"]["subscriptionStatus"], "expired");
        assert_eq!(expired_body["user"]["effectiveTier"], "free");

        let analytics_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/analytics")
                    .header("x-admin-key", "secret-admin-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let analytics: Value = serde_json::from_slice(
            &to_bytes(analytics_res.into_body(), 1024 * 1024).await.unwrap(),
        )
        .unwrap();
        assert_eq!(analytics["activeSubscribers"], 0);

        // 5. Deactivate clears currentPeriodEnd
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "inactive"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let inactive_body: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(inactive_body["user"]["subscriptionStatus"], "inactive");
        assert!(inactive_body["user"]["currentPeriodEnd"].is_null());

        // 6. Invalid date format returns 400
        let bad = app
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/admin/users/{user_id}/subscription"))
                    .header("x-admin-key", "secret-admin-key")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "subscriptionStatus": "active",
                            "currentPeriodEnd": "not-a-date"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_dir_all(dir);
    }
}
