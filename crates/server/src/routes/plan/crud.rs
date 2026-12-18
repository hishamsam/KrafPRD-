use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{
    generate_session_token, hash_session_token, set_guest_cookie, AuthUser, GuestId,
    OptionalAuthUser,
};
use crate::db::{self, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::PlanSummary;
use crate::routes::AppState;

use super::{check_plan_access, full_plan, require_plan, PLAN_NOT_FOUND};

pub(super) async fn create_plan(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<(HeaderMap, Json<Value>)> {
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

    let mut headers = HeaderMap::new();
    let user_id = user.as_ref().map(|u| u.id.as_str());
    let guest_id = if user_id.is_some() {
        None
    } else {
        match guest {
            Some(existing) => Some(existing),
            None => {
                let token = generate_session_token();
                set_guest_cookie(&mut headers, &token, &state.config.billing.origin);
                Some(hash_session_token(&token))
            }
        }
    };

    let plan = db::create_plan_for_owner(
        &state.pool,
        body.get("idea").and_then(Value::as_str).unwrap_or(""),
        body.get("language").and_then(Value::as_str).unwrap_or("ms"),
        Some(&resolved.provider),
        Some(&resolved.model),
        user_id,
        guest_id.as_deref(),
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

    Ok((headers, Json(json!({ "planId": plan.id }))))
}

pub(super) async fn list_plans(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
) -> AppResult<Json<Value>> {
    let plans = db::list_plans_for_user(
        &state.pool,
        user.as_ref().map(|u| u.id.as_str()),
        guest.as_deref(),
    )
    .await?;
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
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let Some(payload) = full_plan(&state, &plan_id).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    check_plan_access(&payload.plan, user.as_ref(), guest.as_deref())?;
    Ok(Json(serde_json::to_value(payload)?))
}

pub(super) async fn patch_plan(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let existing = require_plan(&state, &plan_id).await?;
    check_plan_access(&existing, user.as_ref(), guest.as_deref())?;
    let patch: PlanPatch = serde_json::from_value(body)?;
    let Some(plan) = db::update_plan(&state.pool, &plan_id, patch).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    Ok(Json(serde_json::to_value(plan)?))
}

pub(super) async fn agent_token(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    let token = db::ensure_access_token(&state.pool, &plan.id, "handoff").await?;
    Ok(Json(json!({ "token": token, "workspaceId": plan.id })))
}

pub(super) async fn workspace(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    Ok(Json(json!({ "workspaceId": plan.id, "workspaceName": plan.title })))
}

pub(super) async fn claim_plan(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    if let Some(owner_id) = plan.user_id.as_deref() {
        if owner_id != user.id {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "Pelan ini sudah dimiliki oleh pengguna lain. / This plan is already owned by another user.",
            ));
        }
        return Ok(Json(json!({ "ok": true, "plan": plan })));
    }
    if let Some(owner_guest) = plan.guest_id.as_deref() {
        if guest.as_deref() != Some(owner_guest) {
            return Err(AppError::new(
                StatusCode::FORBIDDEN,
                "Pelan ini sudah dimiliki oleh pengguna lain. / This plan is already owned by another user.",
            ));
        }
    }
    let guest_for_claim = if plan.guest_id.is_some() {
        guest.as_deref()
    } else {
        None
    };
    let claimed = db::claim_plan(&state.pool, &plan_id, &user.id, guest_for_claim)
        .await?
        .ok_or_else(|| AppError::not_found(PLAN_NOT_FOUND))?;
    Ok(Json(json!({ "ok": true, "plan": claimed })))
}

pub(super) async fn delete_plan(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    if let Some(existing) = db::get_plan(&state.pool, &plan_id).await? {
        check_plan_access(&existing, user.as_ref(), guest.as_deref())?;
    }
    db::remove_plan(&state.pool, &plan_id).await?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::Request;
    use axum::Router;
    use tower::ServiceExt;

    async fn test_app() -> (Router, AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-plan-auth-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool, crate::config::Config::from_env()).await.unwrap();
        let app = Router::new()
            .merge(crate::routes::auth::router())
            .merge(super::super::router())
            .with_state(state.clone());
        (app, state, dir)
    }

    async fn register_cookie(app: &Router, email: &str) -> String {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": email, "password": "password123" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        resp.headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .trim()
            .to_string()
    }

    #[tokio::test]
    async fn authenticated_user_owns_created_plan_and_other_users_cannot_access_it() {
        let (app, state, dir) = test_app().await;
        let cookie_a = register_cookie(&app, "owner@example.com").await;
        let cookie_b = register_cookie(&app, "other@example.com").await;

        // Owner creates a plan.
        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/plan/create")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie_a)
                    .body(Body::from(
                        json!({ "idea": "Sistem pengurusan klinik", "language": "ms" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::OK);
        let create_json: Value =
            serde_json::from_slice(&to_bytes(create_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let plan_id = create_json["planId"].as_str().unwrap().to_string();

        // Owner can read the plan and sees userId populated.
        let get_a = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/plan/{plan_id}"))
                    .header(COOKIE, &cookie_a)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_a.status(), StatusCode::OK);
        let plan_a: Value =
            serde_json::from_slice(&to_bytes(get_a.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert!(plan_a["plan"]["userId"].as_str().is_some());

        // Another user gets 403 Forbidden and does not see the plan in /plan/list.
        let get_b = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/plan/{plan_id}"))
                    .header(COOKIE, &cookie_b)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_b.status(), StatusCode::FORBIDDEN);

        let list_b = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/plan/list")
                    .header(COOKIE, &cookie_b)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let list_b_json: Value =
            serde_json::from_slice(&to_bytes(list_b.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(list_b_json["plans"].as_array().unwrap().len(), 0);

        // Unauthenticated request gets 401 Unauthorized.
        let get_anon = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/plan/{plan_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_anon.status(), StatusCode::UNAUTHORIZED);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn legacy_unowned_plan_is_readable_and_claimable() {
        let (app, state, dir) = test_app().await;
        let legacy = db::create_plan(&state.pool, "Legacy idea", "en", None, None)
            .await
            .unwrap();
        assert!(legacy.user_id.is_none());

        // Unauthenticated caller can read legacy unowned plan.
        let anon_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/plan/{}", legacy.id))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(anon_get.status(), StatusCode::OK);

        // Authenticated user can claim the legacy plan, after which anon access is blocked.
        let cookie = register_cookie(&app, "claimer@example.com").await;
        let claim_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/plan/{}/claim", legacy.id))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(claim_resp.status(), StatusCode::OK);
        let claim_json: Value =
            serde_json::from_slice(&to_bytes(claim_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert!(claim_json["plan"]["userId"].as_str().is_some());

        let anon_after = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/plan/{}", legacy.id))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(anon_after.status(), StatusCode::UNAUTHORIZED);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn anonymous_plans_are_scoped_to_the_browser_and_claimed_on_login() {
        let (app, state, dir) = test_app().await;

        // Browser A creates a plan without signing in; the server binds it to a guest cookie.
        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/plan/create")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "idea": "Aplikasi rahsia pengguna A", "language": "ms" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::OK);
        let guest_cookie = create_resp
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|v| {
                v.split(';')
                    .next()
                    .map(str::trim)
                    .filter(|c| c.starts_with("krafprd_guest="))
                    .map(str::to_string)
            })
            .expect("guest cookie must be set on anonymous plan creation");
        let create_json: Value =
            serde_json::from_slice(&to_bytes(create_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let plan_id = create_json["planId"].as_str().unwrap().to_string();

        // Browser B (no cookie) sees no plans and cannot read A's plan by id.
        let list_b = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/plan/list")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let list_b_json: Value =
            serde_json::from_slice(&to_bytes(list_b.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert!(list_b_json["plans"].as_array().unwrap().is_empty());

        let get_b = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/plan/{plan_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_b.status(), StatusCode::UNAUTHORIZED);

        // A signed-in account cannot list or read another browser's anonymous plan.
        let cookie_b = register_cookie(&app, "signed-in@example.com").await;
        let list_signed_in = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/plan/list")
                    .header(COOKIE, &cookie_b)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let list_signed_in_json: Value =
            serde_json::from_slice(&to_bytes(list_signed_in.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert!(list_signed_in_json["plans"].as_array().unwrap().is_empty());

        let get_signed_in = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/plan/{plan_id}"))
                    .header(COOKIE, &cookie_b)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_signed_in.status(), StatusCode::FORBIDDEN);

        // Browser A still sees and reads its own plan with the guest cookie.
        let list_a = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/plan/list")
                    .header(COOKIE, &guest_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let list_a_json: Value =
            serde_json::from_slice(&to_bytes(list_a.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(list_a_json["plans"].as_array().unwrap().len(), 1);

        let get_a = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/plan/{plan_id}"))
                    .header(COOKIE, &guest_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_a.status(), StatusCode::OK);

        // Registering from browser A claims anonymous plans into the new account.
        let register_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .header(COOKIE, &guest_cookie)
                    .body(Body::from(
                        json!({ "email": "browser-a@example.com", "password": "password123" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(register_resp.status(), StatusCode::CREATED);
        let session_cookie = register_resp
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|v| {
                v.split(';')
                    .next()
                    .map(str::trim)
                    .filter(|c| c.starts_with("krafprd_session="))
                    .map(str::to_string)
            })
            .expect("session cookie must be set on register");

        let list_owner = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/plan/list")
                    .header(COOKIE, &session_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let list_owner_json: Value =
            serde_json::from_slice(&to_bytes(list_owner.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(list_owner_json["plans"].as_array().unwrap().len(), 1);
        assert_eq!(list_owner_json["plans"][0]["id"], plan_id);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn owned_plan_subroutes_enforce_access_control() {
        let (app, state, dir) = test_app().await;
        let cookie_a = register_cookie(&app, "subowner@example.com").await;
        let cookie_b = register_cookie(&app, "subother@example.com").await;

        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/plan/create")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie_a)
                    .body(Body::from(
                        json!({ "idea": "Sistem tempahan", "language": "ms" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::OK);
        let create_json: Value =
            serde_json::from_slice(&to_bytes(create_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let plan_id = create_json["planId"].as_str().unwrap().to_string();

        let checks: Vec<(&str, String, Option<Value>)> = vec![
            ("GET", format!("/plan/documents?planId={plan_id}"), None),
            ("GET", format!("/plan/roadmap/status?planId={plan_id}"), None),
            ("GET", format!("/plan/features/list?planId={plan_id}"), None),
            ("GET", format!("/plan/tasks/list?planId={plan_id}"), None),
            ("GET", format!("/plan/generation/status?planId={plan_id}"), None),
            ("GET", format!("/plan/{plan_id}/agent-handoff"), None),
            ("GET", format!("/plan/{plan_id}/rag"), None),
            ("POST", "/plan/save-document".into(), Some(json!({ "planId": plan_id, "content": "# PRD" }))),
            ("PUT", format!("/plan/{plan_id}/roadmap"), Some(json!({ "title": "R", "features": [] }))),
            ("PATCH", "/plan/tasks/bulk-status".into(), Some(json!({ "planId": plan_id, "status": "done" }))),
            ("POST", format!("/plan/{plan_id}/attachments"), Some(json!({ "fileName": "a.txt", "text": "hi" }))),
            ("POST", "/plan/chat".into(), Some(json!({ "planId": plan_id, "messages": [] }))),
            ("POST", "/plan/revise".into(), Some(json!({ "planId": plan_id, "instruction": "x" }))),
            ("POST", "/plan/questions".into(), Some(json!({ "planId": plan_id }))),
            ("POST", "/plan/tech/recommend".into(), Some(json!({ "planId": plan_id }))),
            ("POST", "/plan/roadmap/generate".into(), Some(json!({ "planId": plan_id }))),
            ("POST", format!("/plan/{plan_id}/agent-token"), Some(json!({ "kind": "handoff" }))),
        ];

        for (method, uri, body_opt) in checks {
            let make_req = |cookie: Option<&str>| {
                let mut builder = Request::builder().method(method).uri(&uri);
                if let Some(c) = cookie {
                    builder = builder.header(COOKIE, c);
                }
                if body_opt.is_some() {
                    builder = builder.header("content-type", "application/json");
                }
                let body = match &body_opt {
                    Some(v) => Body::from(v.to_string()),
                    None => Body::empty(),
                };
                builder.body(body).unwrap()
            };

            let unauth = app.clone().oneshot(make_req(None)).await.unwrap();
            assert_eq!(
                unauth.status(),
                StatusCode::UNAUTHORIZED,
                "expected 401 for unauth {method} {uri}"
            );

            let other = app.clone().oneshot(make_req(Some(&cookie_b))).await.unwrap();
            assert_eq!(
                other.status(),
                StatusCode::FORBIDDEN,
                "expected 403 for other user {method} {uri}"
            );
        }

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
