use axum::extract::{OriginalUri, Query, Request, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{
    api_error, better_auth_error, clear_guest_cookie, clear_oauth_state_cookie, constant_time_eq,
    extract_guest_id, extract_oauth_state_cookie, generate_session_token, hash_password,
    hash_session_token, normalize_email, set_oauth_state_cookie, validate_email, GuestId,
    OptionalAuthUser,
};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::model::{PublicUser, UserRow};
use crate::routes::AppState;

const MIN_PASSWORD_LEN: usize = 8;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/forgot-password", post(forgot_password))
        .route("/auth/reset-password", post(reset_password))
        .route("/auth/google", get(google_start))
        .route("/auth/google/callback", get(google_callback))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        // Better Auth standard protocol endpoints, e.g. /api/auth/sign-up/email,
        // /api/auth/sign-in/email, /api/auth/get-session, /api/auth/admin/set-role.
        .route("/auth/{*path}", any(better_auth_handler))
}

async fn better_auth_handler(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    req: Request,
) -> Response {
    let (mut parts, body) = req.into_parts();
    parts.uri = uri;
    let req = Request::from_parts(parts, body);
    even_better_auth_axum::handle(state.auth.clone(), req).await
}

#[derive(Debug, Deserialize)]
struct AuthCredentials {
    email: String,
    password: String,
}

fn password_auth_disabled_err() -> AppError {
    AppError::new(
        StatusCode::FORBIDDEN,
        "Log masuk dan pendaftaran hanya melalui Google. / Login and signup are only available via Google.",
    )
    .with_code("PASSWORD_AUTH_DISABLED")
}

async fn call_auth(
    state: &AppState,
    endpoint: &str,
    headers: HeaderMap,
    body: Value,
) -> AppResult<even_better_auth::ApiResponse> {
    state
        .auth
        .api(
            even_better_auth::ApiCall::new(endpoint)
                .headers(headers)
                .body(body),
        )
        .await
        .map_err(api_error)
}

fn copy_set_cookies(resp: &even_better_auth::ApiResponse, headers: &mut HeaderMap) {
    for value in resp.headers.get_all(SET_COOKIE) {
        headers.append(SET_COOKIE, value.clone());
    }
}

fn role_of(value: &Value) -> String {
    let role = value
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    if role.split(',').any(|r| r.trim().eq_ignore_ascii_case("admin")) {
        "admin".into()
    } else {
        "user".into()
    }
}

async fn sync_auth_user(state: &AppState, payload: &Value) -> AppResult<UserRow> {
    let user_val = payload
        .get("user")
        .ok_or_else(|| AppError::internal("Better Auth response missing user"))?;
    let id = user_val
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::internal("Better Auth response missing user id"))?;
    let email = normalize_email(user_val.get("email").and_then(Value::as_str).unwrap_or(""));
    let mut role = role_of(user_val);
    if state.config.is_admin_email(&email) {
        role = "admin".into();
        if user_val.get("role").and_then(Value::as_str) != Some("admin") {
            let mut data = even_better_auth::db::Record::new();
            data.insert("role".into(), json!("admin"));
            state
                .auth
                .context()
                .internal_adapter
                .update_user(id, data)
                .await
                .map_err(better_auth_error)?;
        }
    }
    let user = db::upsert_user_profile(&state.pool, id, &email, &role).await?;
    Ok(user)
}

async fn register(
    State(state): State<AppState>,
    req_headers: HeaderMap,
    Json(body): Json<AuthCredentials>,
) -> AppResult<impl IntoResponse> {
    if !state.config.password_auth_enabled {
        return Err(password_auth_disabled_err());
    }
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

    let name = email.split('@').next().unwrap_or("User").to_string();
    let resp = call_auth(
        &state,
        "signUpEmail",
        req_headers.clone(),
        json!({ "email": email, "password": body.password, "name": name }),
    )
    .await?;
    let user = sync_auth_user(&state, &resp.json()).await?;
    if let Some(guest_id) = extract_guest_id(&req_headers) {
        db::claim_guest_plans(&state.pool, &user.id, &guest_id).await?;
    }

    let mut headers = HeaderMap::new();
    copy_set_cookies(&resp, &mut headers);
    if extract_guest_id(&req_headers).is_some() {
        clear_guest_cookie(&mut headers, &state.config.billing.origin);
    }
    Ok((
        StatusCode::CREATED,
        headers,
        Json(json!({ "user": PublicUser::from(user) })),
    ))
}

async fn login(
    State(state): State<AppState>,
    req_headers: HeaderMap,
    Json(body): Json<AuthCredentials>,
) -> AppResult<impl IntoResponse> {
    if !state.config.password_auth_enabled {
        return Err(password_auth_disabled_err());
    }
    let email = normalize_email(&body.email);
    let resp = call_auth(
        &state,
        "signInEmail",
        req_headers.clone(),
        json!({ "email": email, "password": body.password }),
    )
    .await?;
    let user = sync_auth_user(&state, &resp.json()).await?;
    if let Some(guest_id) = extract_guest_id(&req_headers) {
        db::claim_guest_plans(&state.pool, &user.id, &guest_id).await?;
    }

    let mut headers = HeaderMap::new();
    copy_set_cookies(&resp, &mut headers);
    if extract_guest_id(&req_headers).is_some() {
        clear_guest_cookie(&mut headers, &state.config.billing.origin);
    }
    Ok((
        StatusCode::OK,
        headers,
        Json(json!({ "user": PublicUser::from(user) })),
    ))
}

#[derive(Debug, Deserialize)]
struct ForgotPasswordBody {
    email: String,
}

#[derive(Debug, Deserialize)]
struct ResetPasswordBody {
    token: String,
    new_password: String,
}

async fn forgot_password(
    State(state): State<AppState>,
    Json(body): Json<ForgotPasswordBody>,
) -> AppResult<impl IntoResponse> {
    if !state.config.password_auth_enabled {
        return Err(password_auth_disabled_err());
    }
    let email = normalize_email(&body.email);
    if !validate_email(&email) {
        return Err(AppError::bad_request(
            "Alamat e-mel tidak sah. / Invalid email address.",
        ));
    }
    let mut headers = HeaderMap::new();
    headers.insert("content-type", "application/json".parse().unwrap());
    call_auth(
        &state,
        "requestPasswordReset",
        headers,
        json!({ "email": email, "redirectTo": "/" }),
    )
    .await?;

    Ok((
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": "Jika e-mel berdaftar, pautan tetapan semula kata laluan telah dihantar (semak peti masuk atau log pelayan). / If the email is registered, a password reset link has been sent (check your inbox or server logs)."
        })),
    ))
}

async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<ResetPasswordBody>,
) -> AppResult<impl IntoResponse> {
    if !state.config.password_auth_enabled {
        return Err(password_auth_disabled_err());
    }
    let token = body.token.trim();
    if token.is_empty() {
        return Err(AppError::bad_request(
            "Token tetapan semula diperlukan. / Reset token is required.",
        ));
    }
    if body.new_password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::bad_request(
            "Kata laluan mestilah sekurang-kurangnya 8 aksara. / Password must be at least 8 characters.",
        ));
    }

    let mut headers = HeaderMap::new();
    headers.insert("content-type", "application/json".parse().unwrap());
    let ba_result = call_auth(
        &state,
        "resetPassword",
        headers,
        json!({ "token": token, "newPassword": body.new_password }),
    )
    .await;
    if ba_result.is_ok() {
        return Ok((StatusCode::OK, Json(json!({ "ok": true }))));
    }

    // Legacy compatibility: tokens from the previous password_reset_tokens table.
    let token_hash = hash_session_token(token);
    if let Some(user_id) =
        db::find_valid_password_reset_user(&state.pool, &token_hash, &db::now_iso()).await?
    {
        let new_hash = hash_password(&body.new_password)?;
        if db::consume_password_reset_and_update_password(
            &state.pool,
            &token_hash,
            &user_id,
            &new_hash,
        )
        .await?
        {
            let adapter = &state.auth.context().internal_adapter;
            if adapter
                .find_credential_account(&user_id)
                .await
                .map_err(better_auth_error)?
                .is_some()
            {
                adapter
                    .update_password(&user_id, &new_hash)
                    .await
                    .map_err(better_auth_error)?;
            } else if adapter
                .find_user_by_id(&user_id)
                .await
                .map_err(better_auth_error)?
                .is_some()
            {
                let mut account = even_better_auth::db::Record::new();
                account.insert("userId".into(), json!(user_id));
                account.insert("providerId".into(), json!("credential"));
                account.insert("accountId".into(), json!(user_id));
                account.insert("password".into(), json!(new_hash));
                adapter
                    .create_account(account)
                    .await
                    .map_err(better_auth_error)?;
            }
            adapter
                .delete_user_sessions(&user_id)
                .await
                .map_err(better_auth_error)?;
            return Ok((StatusCode::OK, Json(json!({ "ok": true }))));
        }
    }

    Err(ba_result.err().unwrap_or_else(|| {
        AppError::bad_request(
            "Token tetapan semula tidak sah atau telah tamat tempoh. / Invalid or expired reset token.",
        )
        .with_code("INVALID_RESET_TOKEN")
    }))
}

#[derive(Debug, Deserialize)]
struct GoogleCallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: String,
    email_verified: Option<bool>,
}

fn redirect_auth_error(headers: HeaderMap, code: &str) -> impl IntoResponse {
    (headers, Redirect::temporary(&format!("/?auth_error={code}")))
}

async fn google_start(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    if !state.config.google.enabled() {
        return Ok((
            HeaderMap::new(),
            Redirect::temporary("/?auth_error=google_not_configured"),
        )
            .into_response());
    }

    let oauth_state = generate_session_token();
    let url = reqwest::Url::parse_with_params(
        &state.config.google.auth_url,
        &[
            ("client_id", state.config.google.client_id.as_str()),
            ("redirect_uri", state.config.google.redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("state", oauth_state.as_str()),
            ("access_type", "online"),
            ("prompt", "select_account"),
        ],
    )
    .map_err(|e| AppError::internal(format!("Invalid Google auth URL: {e}")))?;

    let mut headers = HeaderMap::new();
    set_oauth_state_cookie(&mut headers, &oauth_state, &state.config.billing.origin);
    Ok((headers, Redirect::temporary(url.as_str())).into_response())
}

async fn google_callback(
    State(state): State<AppState>,
    req_headers: HeaderMap,
    Query(params): Query<GoogleCallbackQuery>,
) -> AppResult<impl IntoResponse> {
    let mut headers = HeaderMap::new();
    clear_oauth_state_cookie(&mut headers, &state.config.billing.origin);

    if !state.config.google.enabled() {
        return Ok(redirect_auth_error(headers, "google_not_configured").into_response());
    }
    if params.error.is_some() {
        return Ok(redirect_auth_error(headers, "google_denied").into_response());
    }

    let Some(cookie_state) = extract_oauth_state_cookie(&req_headers) else {
        return Ok(redirect_auth_error(headers, "invalid_state").into_response());
    };
    let Some(query_state) = params.state.as_deref() else {
        return Ok(redirect_auth_error(headers, "invalid_state").into_response());
    };
    if !constant_time_eq(cookie_state.as_bytes(), query_state.as_bytes()) {
        return Ok(redirect_auth_error(headers, "invalid_state").into_response());
    }

    let Some(code) = params.code.as_deref().filter(|c| !c.is_empty()) else {
        return Ok(redirect_auth_error(headers, "missing_code").into_response());
    };

    let form_url = reqwest::Url::parse_with_params(
        "https://placeholder.local/",
        &[
            ("code", code),
            ("client_id", state.config.google.client_id.as_str()),
            ("client_secret", state.config.google.client_secret.as_str()),
            ("redirect_uri", state.config.google.redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ],
    )
    .map_err(|e| AppError::internal(format!("Form encode error: {e}")))?;
    let form_body = form_url.query().unwrap_or_default().to_string();

    let token_resp = state
        .http
        .post(&state.config.google.token_url)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(form_body)
        .send()
        .await;

    let token_resp = match token_resp {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!("Google token exchange failed with status {}", r.status());
            return Ok(redirect_auth_error(headers, "token_exchange_failed").into_response());
        }
        Err(e) => {
            tracing::warn!("Google token exchange request error: {e}");
            return Ok(redirect_auth_error(headers, "token_exchange_failed").into_response());
        }
    };

    let Ok(token_data) = token_resp.json::<GoogleTokenResponse>().await else {
        return Ok(redirect_auth_error(headers, "token_exchange_failed").into_response());
    };

    let userinfo_resp = state
        .http
        .get(&state.config.google.userinfo_url)
        .bearer_auth(&token_data.access_token)
        .send()
        .await;

    let userinfo_resp = match userinfo_resp {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!("Google userinfo failed with status {}", r.status());
            return Ok(redirect_auth_error(headers, "userinfo_failed").into_response());
        }
        Err(e) => {
            tracing::warn!("Google userinfo request error: {e}");
            return Ok(redirect_auth_error(headers, "userinfo_failed").into_response());
        }
    };

    let Ok(userinfo) = userinfo_resp.json::<GoogleUserInfo>().await else {
        return Ok(redirect_auth_error(headers, "userinfo_failed").into_response());
    };

    if !userinfo.email_verified.unwrap_or(false) {
        return Ok(redirect_auth_error(headers, "email_not_verified").into_response());
    }

    let email = normalize_email(&userinfo.email);
    if !validate_email(&email) {
        return Ok(redirect_auth_error(headers, "invalid_email").into_response());
    }

    let adapter = &state.auth.context().internal_adapter;
    let mut ba_user = match adapter
        .find_user_by_email(&email)
        .await
        .map_err(better_auth_error)?
    {
        Some(existing) => existing,
        None => {
            let role = if state.config.is_admin_email(&email) {
                "admin"
            } else {
                "user"
            };
            let mut data = even_better_auth::db::Record::new();
            data.insert(
                "name".into(),
                json!(email.split('@').next().unwrap_or("User")),
            );
            data.insert("email".into(), json!(email));
            data.insert("emailVerified".into(), json!(true));
            data.insert("role".into(), json!(role));
            adapter
                .create_user(data, &even_better_auth::UserSource::method("google"))
                .await
                .map_err(better_auth_error)?
        }
    };
    if state.config.is_admin_email(&email)
        && ba_user.extra.get("role").and_then(Value::as_str) != Some("admin")
    {
        let mut data = even_better_auth::db::Record::new();
        data.insert("role".into(), json!("admin"));
        if let Some(updated) = adapter
            .update_user(&ba_user.id, data)
            .await
            .map_err(better_auth_error)?
        {
            ba_user = updated;
        }
    }
    if adapter
        .find_account_by_key("google", &email)
        .await
        .map_err(better_auth_error)?
        .is_none()
    {
        let mut account = even_better_auth::db::Record::new();
        account.insert("userId".into(), json!(ba_user.id));
        account.insert("providerId".into(), json!("google"));
        account.insert("accountId".into(), json!(email));
        let _ = adapter.create_account(account).await;
    }
    let role = if state.config.is_admin_email(&email) {
        "admin"
    } else {
        ba_user
            .extra
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user")
    };
    let role = if role.contains("admin") { "admin" } else { "user" };
    let _app_user = db::upsert_user_profile(&state.pool, &ba_user.id, &email, role).await?;

    if let Some(guest_id) = extract_guest_id(&req_headers) {
        db::claim_guest_plans(&state.pool, &ba_user.id, &guest_id).await?;
        clear_guest_cookie(&mut headers, &state.config.billing.origin);
    }

    let session = adapter
        .create_session(&ba_user.id, false, None)
        .await
        .map_err(better_auth_error)?;
    let auth_ctx = state.auth.context();
    let cookie = &auth_ctx.cookies.session_token;
    let signed = format!(
        "{}.{}",
        session.token,
        even_better_auth::crypto::make_signature(&session.token, &auth_ctx.secret)
    );
    let encoded = even_better_auth::utils::url::encode_uri_component(&signed);
    let serialized =
        even_better_auth::cookies::serialize_cookie(&cookie.name, &encoded, &cookie.attributes);
    if let Ok(value) = serialized.parse() {
        headers.append(SET_COOKIE, value);
    }
    Ok((headers, Redirect::temporary("/dashboard")).into_response())
}

async fn logout(
    State(state): State<AppState>,
    req_headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let resp = call_auth(&state, "signOut", req_headers, json!({})).await?;
    let mut headers = HeaderMap::new();
    copy_set_cookies(&resp, &mut headers);
    Ok((StatusCode::OK, headers, Json(json!({ "ok": true }))))
}

async fn me(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
) -> (HeaderMap, Json<serde_json::Value>) {
    let google_oauth_enabled = state.config.google.enabled();
    let self_hosted = state.config.is_self_hosted();
    let mut headers = HeaderMap::new();
    let body = match user {
        Some(u) => {
            if guest.is_some() {
                clear_guest_cookie(&mut headers, &state.config.billing.origin);
            }
            Json(json!({
                "authenticated": true,
                "google_oauth_enabled": google_oauth_enabled,
                "self_hosted": self_hosted,
                "user": PublicUser::from(u),
            }))
        }
        None => Json(json!({
            "authenticated": false,
            "google_oauth_enabled": google_oauth_enabled,
            "self_hosted": self_hosted,
            "user": serde_json::Value::Null,
        })),
    };
    (headers, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::Request;
    use serde_json::Value;
    use tower::ServiceExt;

    async fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-auth-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool, crate::config::Config::from_env()).await.unwrap();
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
    async fn better_auth_protocol_admin_plugin_enforces_admin_and_user_roles() {
        let dir = std::env::temp_dir().join(format!("krafprd-ba-protocol-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let mut cfg = crate::config::Config::from_env();
        cfg.admin_emails = vec!["boss@example.com".into()];
        let state = AppState::new(pool, cfg).await.unwrap();
        let app = Router::new().nest("/api", router()).with_state(state.clone());

        let signup = |email: &'static str| {
            let app = app.clone();
            async move {
                let resp = app
                    .oneshot(
                        Request::builder()
                            .method("POST")
                            .uri("/api/auth/sign-up/email")
                            .header("content-type", "application/json")
                            .body(Body::from(
                                json!({ "email": email, "password": "password123", "name": email })
                                    .to_string(),
                            ))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(resp.status(), StatusCode::OK);
                let cookie = resp
                    .headers()
                    .get_all(SET_COOKIE)
                    .iter()
                    .filter_map(|v| v.to_str().ok())
                    .map(cookie_pair)
                    .find(|c| c.starts_with(&format!("{}=", crate::auth::SESSION_COOKIE_NAME)))
                    .expect("session cookie");
                let body: Value =
                    serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap())
                        .unwrap();
                (cookie, body)
            }
        };

        let (boss_cookie, boss_body) = signup("boss@example.com").await;
        assert_eq!(boss_body["user"]["role"], "admin");
        let (user_cookie, user_body) = signup("member@example.com").await;
        assert_eq!(user_body["user"]["role"], "user");
        let user_id = user_body["user"]["id"].as_str().unwrap().to_string();

        // Standard Better Auth session endpoint sees the same role.
        let session_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/get-session")
                    .header(COOKIE, &user_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(session_resp.status(), StatusCode::OK);
        let session_body: Value =
            serde_json::from_slice(&to_bytes(session_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(session_body["user"]["role"], "user");

        // A normal user cannot call Better Auth admin plugin endpoints.
        let denied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/admin/set-role")
                    .header("content-type", "application/json")
                    .header("origin", "http://localhost:8787")
                    .header(COOKIE, &user_cookie)
                    .body(Body::from(
                        json!({ "userId": user_id, "role": "admin" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        // Admin promotes user through the Better Auth admin plugin.
        let promoted = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/admin/set-role")
                    .header("content-type", "application/json")
                    .header("origin", "http://localhost:8787")
                    .header(COOKIE, &boss_cookie)
                    .body(Body::from(
                        json!({ "userId": user_id, "role": "admin" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(promoted.status(), StatusCode::OK);

        let me_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .header(COOKIE, &user_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let me_body: Value =
            serde_json::from_slice(&to_bytes(me_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(me_body["user"]["role"], "admin");

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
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
        assert!(set_cookie.contains(&format!("{}=", crate::auth::SESSION_COOKIE_NAME)));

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

    #[tokio::test]
    async fn password_auth_is_rejected_when_disabled() {
        let dir = std::env::temp_dir().join(format!("krafprd-auth-disabled-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let mut cfg = crate::config::Config::from_env();
        cfg.password_auth_enabled = false;
        let state = AppState::new(pool, cfg).await.unwrap();
        let app = router().with_state(state.clone());

        for uri in ["/auth/register", "/auth/login"] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({ "email": "ali@example.com", "password": "password123" })
                                .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        }

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn google_oauth_start_and_callback_creates_user_and_session() {
        use axum::http::header::LOCATION;

        // Mock Google OAuth token + userinfo endpoints.
        let mock_router = Router::new()
            .route(
                "/token",
                post(|| async { Json(json!({ "access_token": "mock-google-access-token" })) }),
            )
            .route(
                "/userinfo",
                get(|| async {
                    Json(json!({
                        "email": "Aminah@Example.com",
                        "email_verified": true
                    }))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let mock_task = tokio::spawn(async move {
            axum::serve(listener, mock_router).await.unwrap();
        });

        let dir = std::env::temp_dir().join(format!("krafprd-google-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let mut cfg = crate::config::Config::from_env();
        cfg.google.client_id = "test-client-id".to_string();
        cfg.google.client_secret = "test-client-secret".to_string();
        cfg.google.redirect_uri = "http://localhost:8787/api/auth/google/callback".to_string();
        cfg.google.auth_url = "https://accounts.google.com/o/oauth2/v2/auth".to_string();
        cfg.google.token_url = format!("http://{mock_addr}/token");
        cfg.google.userinfo_url = format!("http://{mock_addr}/userinfo");

        let state = AppState::new(pool, cfg).await.unwrap();
        let app = router().with_state(state.clone());

        // 1. Start Google OAuth -> sets state cookie and redirects to Google.
        let start_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/auth/google")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(start_resp.status(), StatusCode::TEMPORARY_REDIRECT);
        let location = start_resp
            .headers()
            .get(LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(location.starts_with("https://accounts.google.com/o/oauth2/v2/auth"));
        assert!(location.contains("client_id=test-client-id"));

        let state_cookie = cookie_pair(
            start_resp
                .headers()
                .get(SET_COOKIE)
                .unwrap()
                .to_str()
                .unwrap(),
        );
        let state_val = state_cookie.split_once('=').unwrap().1.to_string();

        // 2. Mismatched state is rejected with auth_error=invalid_state.
        let bad_cb = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/auth/google/callback?code=abc&state=wrong")
                    .header(COOKIE, &state_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_cb.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            bad_cb.headers().get(LOCATION).unwrap().to_str().unwrap(),
            "/?auth_error=invalid_state"
        );

        // 3. Valid callback creates user, sets session cookie, and redirects to "/dashboard".
        let ok_cb = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/auth/google/callback?code=valid-code&state={state_val}"))
                    .header(COOKIE, &state_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_cb.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(ok_cb.headers().get(LOCATION).unwrap().to_str().unwrap(), "/dashboard");

        let session_cookie = ok_cb
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(cookie_pair)
            .find(|c| c.starts_with(&format!("{}=", crate::auth::SESSION_COOKIE_NAME)))
            .expect("session cookie set");

        // 4. /auth/me confirms user is signed in with normalized email.
        let me_resp = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/auth/me")
                    .header(COOKIE, &session_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let me_body: Value =
            serde_json::from_slice(&to_bytes(me_resp.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(me_body["authenticated"], true);
        assert_eq!(me_body["google_oauth_enabled"], true);
        assert_eq!(me_body["user"]["email"], "aminah@example.com");

        mock_task.abort();
        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn forgot_and_reset_password_updates_password_and_invalidates_token() {
        let (state, dir) = test_state().await;
        let app = router().with_state(state.clone());

        // 1. Register a user.
        let reg = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "admin@example.com", "password": "old-password-1" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg.status(), StatusCode::CREATED);
        let user = db::find_user_by_email(&state.pool, "admin@example.com")
            .await
            .unwrap()
            .unwrap();

        // 2. Request forgot-password (always returns 200 OK even for unknown emails).
        let fp_unknown = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/forgot-password")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "nobody@example.com" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(fp_unknown.status(), StatusCode::OK);

        // 3. Create a known reset token in DB and reset password via API.
        let raw_token = "test-reset-token-12345";
        let token_hash = hash_session_token(raw_token);
        let expires_at = (chrono::Utc::now() + Duration::minutes(30))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        db::create_password_reset_token(&state.pool, &token_hash, &user.id, &expires_at)
            .await
            .unwrap();

        let reset_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/reset-password")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "token": raw_token, "new_password": "new-password-99" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reset_resp.status(), StatusCode::OK);

        // 4. Reusing the same token fails.
        let reuse_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/reset-password")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "token": raw_token, "new_password": "another-password" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reuse_resp.status(), StatusCode::BAD_REQUEST);

        // 5. Old password fails, new password succeeds.
        let old_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "admin@example.com", "password": "old-password-1" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(old_login.status(), StatusCode::UNAUTHORIZED);

        let new_login = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "email": "admin@example.com", "password": "new-password-99" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(new_login.status(), StatusCode::OK);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
