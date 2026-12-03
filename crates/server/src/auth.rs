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

pub const SESSION_COOKIE_NAME: &str = "krafprd_session";
pub const OAUTH_STATE_COOKIE_NAME: &str = "krafprd_oauth_state";
pub const SESSION_TTL_DAYS: i64 = 30;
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

pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    extract_cookie(headers, SESSION_COOKIE_NAME)
}

pub fn extract_oauth_state_cookie(headers: &HeaderMap) -> Option<String> {
    extract_cookie(headers, OAUTH_STATE_COOKIE_NAME)
}

pub fn build_cookie(name: &str, value: &str, max_age_secs: i64, origin: &str) -> String {
    let secure = if origin.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure}")
}

pub fn build_session_cookie(token: &str, max_age_secs: i64, origin: &str) -> String {
    build_cookie(SESSION_COOKIE_NAME, token, max_age_secs, origin)
}

pub fn set_session_cookie(headers: &mut HeaderMap, token: &str, origin: &str) {
    let max_age = SESSION_TTL_DAYS * 24 * 60 * 60;
    if let Ok(val) = build_session_cookie(token, max_age, origin).parse() {
        headers.append(SET_COOKIE, val);
    }
}

pub fn clear_session_cookie(headers: &mut HeaderMap, origin: &str) {
    if let Ok(val) = build_session_cookie("", 0, origin).parse() {
        headers.append(SET_COOKIE, val);
    }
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

/// Authenticated user extractor; rejects unauthenticated requests with 401.
#[derive(Debug, Clone)]
pub struct AuthUser(pub UserRow);

/// Optional authenticated user extractor; yields `None` when unauthenticated.
#[derive(Debug, Clone)]
pub struct OptionalAuthUser(pub Option<UserRow>);

impl FromRequestParts<AppState> for OptionalAuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Some(token) = extract_session_cookie(&parts.headers) else {
            return Ok(OptionalAuthUser(None));
        };
        let token_hash = hash_session_token(&token);
        let mut user = db::find_session_user(&state.pool, &token_hash, &db::now_iso()).await?;
        if let Some(ref mut u) = user {
            if state.config.is_admin_email(&u.email) && u.role != "admin" {
                db::update_user_role(&state.pool, &u.id, "admin").await?;
                u.role = "admin".to_string();
            }
        }
        Ok(OptionalAuthUser(user))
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
