use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::model::UserRow;
use crate::routes::AppState;

pub(crate) fn api_error(e: even_better_auth::ApiError) -> AppError {
    let message = e
        .body
        .get("message")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Authentication error")
        .to_string();
    let code = e.body.get("code").and_then(serde_json::Value::as_str);
    let mut status = e.status;
    if matches!(
        code,
        Some("USER_ALREADY_EXISTS") | Some("USER_ALREADY_EXISTS_USE_ANOTHER_EMAIL")
    ) {
        status = StatusCode::CONFLICT;
    }
    let err = AppError::new(status, message);
    match code {
        Some("INVALID_EMAIL_OR_PASSWORD") => err.with_code("INVALID_EMAIL_OR_PASSWORD"),
        Some("USER_ALREADY_EXISTS") | Some("USER_ALREADY_EXISTS_USE_ANOTHER_EMAIL") => {
            err.with_code("EMAIL_EXISTS")
        }
        Some("INVALID_TOKEN") => err.with_code("INVALID_RESET_TOKEN"),
        _ => err,
    }
}

pub(crate) fn better_auth_error(e: even_better_auth::Error) -> AppError {
    match e {
        even_better_auth::Error::Api(api) => api_error(api),
        other => AppError::internal(other.to_string()),
    }
}

async fn seed_legacy_users(pool: &sqlx::SqlitePool) -> AppResult<()> {
    let rows = sqlx::query(
        "SELECT id, email, password_hash, role, created_at, updated_at FROM users",
    )
    .fetch_all(pool)
    .await?;
    for row in rows {
        use sqlx::Row;
        let id: String = row.try_get("id")?;
        let email: String = row.try_get("email")?;
        let hash: String = row.try_get("password_hash")?;
        let role: String = row.try_get("role")?;
        let created_at: String = row.try_get("created_at")?;
        let updated_at: String = row.try_get("updated_at")?;
        let role = if role == "admin" { "admin" } else { "user" };
        let name = email.split('@').next().unwrap_or("User").to_string();
        sqlx::query(
            "INSERT OR IGNORE INTO \"user\" (id, name, email, emailVerified, createdAt, updatedAt, role)
             VALUES (?, ?, ?, 1, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(&email)
        .bind(&created_at)
        .bind(&updated_at)
        .bind(role)
        .execute(pool)
        .await?;
        if !hash.starts_with('!') {
            sqlx::query(
                "INSERT OR IGNORE INTO account (id, accountId, providerId, userId, password, createdAt, updatedAt)
                 VALUES (?, ?, 'credential', ?, ?, ?, ?)",
            )
            .bind(format!("legacy-cred-{id}"))
            .bind(&id)
            .bind(&id)
            .bind(&hash)
            .bind(&created_at)
            .bind(&updated_at)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// Builds the Better Auth Rust engine backed by the same SQLite pool, with the
/// built-in admin plugin defining the `admin` and `user` roles.
pub async fn build_better_auth(
    pool: &sqlx::SqlitePool,
    config: &crate::config::Config,
) -> AppResult<even_better_auth::BetterAuth> {
    use even_better_auth::options::CookieOverride;
    use even_better_auth::{BetterAuth, BetterAuthOptions, Callback, EmailAndPasswordOptions, PasswordHasher};
    use serde_json::json;

    let adapter = even_better_auth_sqlx::SqlxAdapter::sqlite(pool.clone());
    let mut options = BetterAuthOptions::new(std::sync::Arc::new(adapter));
    options.app_name = "KrafPRD".into();
    options.base_url = Some(config.billing.origin.clone());
    options.secret = Some(config.better_auth_secret.clone());
    options.advanced.cookies.push((
        "session_token".into(),
        CookieOverride {
            name: Some(SESSION_COOKIE_NAME.into()),
            ..Default::default()
        },
    ));
    // Preserve Argon2 hashes from the previous self-hosted auth implementation.
    let hasher = PasswordHasher {
        hash: std::sync::Arc::new(|password| {
            Box::pin(async move {
                hash_password(&password).map_err(|e| even_better_auth::Error::Crypto(e.message))
            })
        }),
        verify: std::sync::Arc::new(|hash, password| {
            Box::pin(async move { Ok(verify_password(&password, &hash)) })
        }),
    };
    let origin = config.billing.origin.clone();
    let resend_api_key = config.resend_api_key.clone();
    let resend_from = config.resend_from.clone();
    let send_reset = Callback::new(move |payload: even_better_auth::options::UserTokenEmail| {
        let origin = origin.clone();
        let resend_api_key = resend_api_key.clone();
        let resend_from = resend_from.clone();
        async move {
            let reset_url = format!("{origin}/?reset_token={}", payload.token);
            tracing::info!(email = %payload.user.email, "Password reset requested");
            if !resend_api_key.is_empty() {
                let client = reqwest::Client::new();
                if let Err(e) = client
                    .post("https://api.resend.com/emails")
                    .bearer_auth(&resend_api_key)
                    .json(&json!({
                        "from": resend_from,
                        "to": [payload.user.email],
                        "subject": "KrafPRD — Tetapan Semula Kata Laluan / Password Reset",
                        "text": format!(
                            "Klik pautan ini untuk menetapkan semula kata laluan anda (sah selama 30 minit):\n{reset_url}\n\nClick this link to reset your password (valid for 30 minutes):\n{reset_url}"
                        ),
                    }))
                    .send()
                    .await
                {
                    tracing::warn!("Failed to send password reset email via Resend: {e}");
                }
            }
            Ok(())
        }
    });
    options.email_and_password = EmailAndPasswordOptions {
        enabled: config.password_auth_enabled,
        min_password_length: 8,
        max_password_length: 128,
        password: Some(hasher),
        send_reset_password: Some(send_reset),
        revoke_sessions_on_password_reset: true,
        ..Default::default()
    };
    let admin = even_better_auth::plugins::admin::admin(
        even_better_auth::plugins::admin::AdminOptions {
            default_role: "user".into(),
            admin_roles: vec!["admin".into()],
            ..Default::default()
        },
    )
    .map_err(better_auth_error)?;
    options.plugins.push(admin);

    let sync_pool = pool.clone();
    let admin_emails = config.admin_emails.clone();
    let mut hooks = even_better_auth::db::hooks::DatabaseHooks::new();
    {
        let admin_emails = admin_emails.clone();
        hooks = hooks.before(
            "user",
            even_better_auth::db::hooks::Operation::Create,
            move |user| {
                let admin_emails = admin_emails.clone();
                async move {
                    if let Some(email) = user.get("email").and_then(serde_json::Value::as_str) {
                        if admin_emails.contains(&email.to_lowercase()) {
                            let mut data = even_better_auth::db::Record::new();
                            data.insert("role".into(), serde_json::json!("admin"));
                            return Ok(even_better_auth::db::hooks::BeforeOutcome::Merge(data));
                        }
                    }
                    Ok(even_better_auth::db::hooks::BeforeOutcome::Continue)
                }
            },
        );
    }
    for op in [
        even_better_auth::db::hooks::Operation::Create,
        even_better_auth::db::hooks::Operation::Update,
    ] {
        let sync_pool = sync_pool.clone();
        let admin_emails = admin_emails.clone();
        hooks = hooks.after("user", op, move |user| {
            let sync_pool = sync_pool.clone();
            let admin_emails = admin_emails.clone();
            async move {
                use serde_json::Value;
                let Some(id) = user.get("id").and_then(Value::as_str) else {
                    return Ok(());
                };
                let Some(email) = user.get("email").and_then(Value::as_str) else {
                    return Ok(());
                };
                let mut role = user
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("user")
                    .to_string();
                if admin_emails.iter().any(|e| e == &email.to_lowercase()) {
                    role = "admin".into();
                }
                if let Err(e) = db::upsert_user_profile(&sync_pool, id, email, &role).await {
                    tracing::warn!(error = %e, "failed to sync app profile for Better Auth user");
                }
                Ok(())
            }
        });
    }
    options.database_hooks = hooks;

    let auth = BetterAuth::new(options)
        .await
        .map_err(better_auth_error)?;
    auth.migrate().await.map_err(better_auth_error)?;
    seed_legacy_users(pool).await?;
    Ok(auth)
}

pub const SESSION_COOKIE_NAME: &str = "krafprd_session";
pub const GUEST_COOKIE_NAME: &str = "krafprd_guest";
pub const OAUTH_STATE_COOKIE_NAME: &str = "krafprd_oauth_state";
pub const GUEST_TTL_SECS: i64 = 365 * 24 * 60 * 60;
pub const OAUTH_STATE_TTL_SECS: i64 = 600;

pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

pub fn validate_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(char::is_whitespace)
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::internal(format!("Password hashing failed: {e}")))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn hash_session_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn extract_cookie(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    for value in headers.get_all(COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some((name, val)) = trimmed.split_once('=') {
                if name.trim() == cookie_name {
                    let token = val.trim();
                    if !token.is_empty() {
                        return Some(token.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn extract_oauth_state_cookie(headers: &HeaderMap) -> Option<String> {
    extract_cookie(headers, OAUTH_STATE_COOKIE_NAME)
}

/// Returns the hashed guest token from the browser cookie, if present.
pub fn extract_guest_id(headers: &HeaderMap) -> Option<String> {
    extract_cookie(headers, GUEST_COOKIE_NAME).map(|token| hash_session_token(&token))
}

pub fn build_cookie(name: &str, value: &str, max_age_secs: i64, origin: &str) -> String {
    let secure = if origin.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure}")
}

pub fn set_oauth_state_cookie(headers: &mut HeaderMap, state: &str, origin: &str) {
    if let Ok(val) = build_cookie(OAUTH_STATE_COOKIE_NAME, state, OAUTH_STATE_TTL_SECS, origin).parse()
    {
        headers.append(SET_COOKIE, val);
    }
}

pub fn clear_oauth_state_cookie(headers: &mut HeaderMap, origin: &str) {
    if let Ok(val) = build_cookie(OAUTH_STATE_COOKIE_NAME, "", 0, origin).parse() {
        headers.append(SET_COOKIE, val);
    }
}

pub fn set_guest_cookie(headers: &mut HeaderMap, token: &str, origin: &str) {
    if let Ok(val) = build_cookie(GUEST_COOKIE_NAME, token, GUEST_TTL_SECS, origin).parse() {
        headers.append(SET_COOKIE, val);
    }
}

pub fn clear_guest_cookie(headers: &mut HeaderMap, origin: &str) {
    if let Ok(val) = build_cookie(GUEST_COOKIE_NAME, "", 0, origin).parse() {
        headers.append(SET_COOKIE, val);
    }
}

/// Authenticated user extractor; rejects unauthenticated requests with 401.
#[derive(Debug, Clone)]
pub struct AuthUser(pub UserRow);

/// Optional authenticated user extractor; yields `None` when unauthenticated.
#[derive(Debug, Clone)]
pub struct OptionalAuthUser(pub Option<UserRow>);

/// Anonymous browser identity: the hashed guest cookie token, when present.
#[derive(Debug, Clone)]
pub struct GuestId(pub Option<String>);

impl FromRequestParts<AppState> for GuestId {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(GuestId(extract_guest_id(&parts.headers)))
    }
}

impl FromRequestParts<AppState> for OptionalAuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Some(session) = state
            .auth
            .get_session(&parts.headers)
            .await
            .map_err(better_auth_error)?
        else {
            return Ok(OptionalAuthUser(None));
        };
        let ba_user = session.user;
        let role = ba_user
            .extra
            .get("role")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("user");
        let mut user = match db::find_user_by_id(&state.pool, &ba_user.id).await? {
            Some(existing) => existing,
            None => {
                db::upsert_user_profile(&state.pool, &ba_user.id, &ba_user.email, role).await?
            }
        };
        if user.role != role {
            db::update_user_role(&state.pool, &user.id, role).await?;
            user.role = role.to_string();
        }
        if state.config.is_admin_email(&user.email) && user.role != "admin" {
            let mut data = even_better_auth::db::Record::new();
            data.insert("role".into(), serde_json::Value::String("admin".into()));
            state
                .auth
                .context()
                .internal_adapter
                .update_user(&user.id, data)
                .await
                .map_err(better_auth_error)?;
            db::update_user_role(&state.pool, &user.id, "admin").await?;
            user.role = "admin".to_string();
        }
        if let Some(guest_id) = extract_guest_id(&parts.headers) {
            db::claim_guest_plans(&state.pool, &user.id, &guest_id).await?;
        }
        Ok(OptionalAuthUser(Some(user)))
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let OptionalAuthUser(maybe) = OptionalAuthUser::from_request_parts(parts, state).await?;
        maybe.map(AuthUser).ok_or_else(|| {
            AppError::unauthorized(
                "Sila log masuk untuk meneruskan. / Please sign in to continue.",
            )
            .with_code("UNAUTHORIZED")
        })
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Admin authorization extractor: accepts either a valid `X-Admin-Key` header
/// or an authenticated `admin` User session.
#[derive(Debug, Clone)]
pub struct AdminAuth;

impl FromRequestParts<AppState> for AdminAuth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(header_val) = parts.headers.get("x-admin-key") {
            let provided = header_val.to_str().unwrap_or("");
            if !state.config.admin_key.is_empty()
                && constant_time_eq(provided.as_bytes(), state.config.admin_key.as_bytes())
            {
                return Ok(AdminAuth);
            }
            return Err(AppError::unauthorized(
                "Kunci admin tidak sah. / Invalid admin key.",
            )
            .with_code("INVALID_ADMIN_KEY"));
        }

        let OptionalAuthUser(maybe) = OptionalAuthUser::from_request_parts(parts, state).await?;
        match maybe {
            None => Err(AppError::unauthorized(
                "Sila log masuk untuk meneruskan. / Please sign in to continue.",
            )
            .with_code("UNAUTHORIZED")),
            Some(user) if user.role == "admin" => Ok(AdminAuth),
            Some(_) => Err(AppError::new(
                StatusCode::FORBIDDEN,
                "Akses admin diperlukan. / Admin access required.",
            )
            .with_code("FORBIDDEN")),
        }
    }
}
