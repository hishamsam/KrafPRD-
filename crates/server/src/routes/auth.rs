use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Duration;
use serde::Deserialize;
use serde_json::json;

use crate::auth::{
    clear_session_cookie, extract_session_cookie, generate_session_token, hash_password,
    hash_session_token, normalize_email, set_session_cookie, validate_email, verify_password,
    OptionalAuthUser, SESSION_COOKIE_NAME, SESSION_TTL_DAYS,
};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::model::PublicUser;
use crate::routes::AppState;

const MIN_PASSWORD_LEN: usize = 8;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
}

#[derive(Debug, Deserialize)]
struct AuthCredentials {
    email: String,
    password: String,
}

async fn issue_session(
    state: &AppState,
    user_id: &str,
    headers: &mut HeaderMap,
) -> AppResult<()> {
    let token = generate_session_token();
    let token_hash = hash_session_token(&token);
    let expires_at = (chrono::Utc::now() + Duration::days(SESSION_TTL_DAYS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    db::create_session(&state.pool, &token_hash, user_id, &expires_at).await?;
    set_session_cookie(headers, &token, &state.config.billing.origin);
    Ok(())
}

async fn register(
    State(state): State<AppState>,
    Json(body): Json<AuthCredentials>,
) -> AppResult<impl IntoResponse> {
    let email = normalize_email(&body.email);
    if !validate_email(&email) {
        return Err(AppError::bad_request(
            "Alamat e-mel tidak sah. / Invalid email address.",
        ));
    }
    if body.password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::bad_request(
            "Kata laluan mestilah sekurang-kurangnya 8 aksara. / Password must be at least 8 characters.",
        ));
    }

    if db::find_user_by_email(&state.pool, &email).await?.is_some() {
        return Err(AppError::new(
            StatusCode::CONFLICT,
            "E-mel ini telah didaftarkan. / This email is already registered.",
        )
        .with_code("EMAIL_EXISTS"));
    }

    let password_hash = hash_password(&body.password)?;
    let role = if state.config.is_admin_email(&email) {
        "admin"
    } else {
        "user"
    };
    let user = db::create_user(&state.pool, &email, &password_hash, role).await?;

    let mut headers = HeaderMap::new();
    issue_session(&state, &user.id, &mut headers).await?;

    Ok((
        StatusCode::CREATED,
        headers,
        Json(json!({ "user": PublicUser::from(user) })),
    ))
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<AuthCredentials>,
) -> AppResult<impl IntoResponse> {
    let email = normalize_email(&body.email);
    let mut user = match db::find_user_by_email(&state.pool, &email).await? {
        Some(u) => u,
        None => {
            return Err(AppError::unauthorized(
                "E-mel atau kata laluan tidak sah. / Invalid email or password.",
            ));
        }
    };

    if !verify_password(&body.password, &user.password_hash) {
        return Err(AppError::unauthorized(
            "E-mel atau kata laluan tidak sah. / Invalid email or password.",
        ));
    }

    if state.config.is_admin_email(&user.email) && user.role != "admin" {
        db::update_user_role(&state.pool, &user.id, "admin").await?;
        user.role = "admin".to_string();
    }

    let mut headers = HeaderMap::new();
    issue_session(&state, &user.id, &mut headers).await?;

    Ok((
        StatusCode::OK,
        headers,
        Json(json!({ "user": PublicUser::from(user) })),
    ))
}

async fn logout(
    State(state): State<AppState>,
    req_headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    if let Some(token) = extract_session_cookie(&req_headers) {
        let token_hash = hash_session_token(&token);
        db::delete_session(&state.pool, &token_hash).await?;
    }
    let mut headers = HeaderMap::new();
    clear_session_cookie(&mut headers, &state.config.billing.origin);
    Ok((StatusCode::OK, headers, Json(json!({ "ok": true }))))
}

async fn me(OptionalAuthUser(user): OptionalAuthUser) -> Json<serde_json::Value> {
    match user {
        Some(u) => Json(json!({
            "authenticated": true,
            "user": PublicUser::from(u),
        })),
        None => Json(json!({
            "authenticated": false,
            "user": serde_json::Value::Null,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::Request;
    use serde_json::Value;
    use tower::ServiceExt;

    async fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-auth-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool, crate::config::Config::from_env());
        (state, dir)
    }

    fn cookie_pair(set_cookie: &str) -> String {
        set_cookie
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    }

    #[tokio::test]
    async fn register_creates_user_sets_httponly_cookie_and_me_persists() {
        let (state, dir) = test_state().await;
        let app = router().with_state(state.clone());

        // Weak password is rejected.
        let bad_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "ali@example.com", "password": "short" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

        // Valid registration succeeds and sets HttpOnly SameSite=Lax cookie.
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "Ali@Example.com", "password": "password123" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let set_cookie = resp
            .headers()
            .get(SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .expect("Set-Cookie header")
            .to_string();
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        assert!(set_cookie.contains(&format!("{}=", SESSION_COOKIE_NAME)));

        let body: Value =
            serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body["user"]["email"], "ali@example.com");

        // Duplicate registration returns 409 Conflict.
        let dup_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "ali@example.com", "password": "password123" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dup_resp.status(), StatusCode::CONFLICT);

        // /auth/me with cookie returns authenticated user.
        let cookie = cookie_pair(&set_cookie);
        let me_resp = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/auth/me")
                    .header(COOKIE, cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(me_resp.status(), StatusCode::OK);
        let me_body: Value =
            serde_json::from_slice(&to_bytes(me_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(me_body["authenticated"], true);
        assert_eq!(me_body["user"]["email"], "ali@example.com");

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn login_verifies_password_and_logout_invalidates_session() {
        let (state, dir) = test_state().await;
        let app = router().with_state(state.clone());

        // Register first.
        let _ = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "siti@example.com", "password": "secret-pass-99" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        // Wrong password returns 401.
        let wrong = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "siti@example.com", "password": "wrong-password" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

        // Correct password logs in and returns a session cookie.
        let ok_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "siti@example.com", "password": "secret-pass-99" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_resp.status(), StatusCode::OK);
        let cookie = cookie_pair(
            ok_resp
                .headers()
                .get(SET_COOKIE)
                .unwrap()
                .to_str()
                .unwrap(),
        );

        // Logout invalidates the session in SQLite.
        let logout_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/logout")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logout_resp.status(), StatusCode::OK);
        let clear_header = logout_resp
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(clear_header.contains("Max-Age=0"));

        // Reusing the old cookie now reports unauthenticated.
        let me_after = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/auth/me")
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let me_body: Value =
            serde_json::from_slice(&to_bytes(me_after.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(me_body["authenticated"], false);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
