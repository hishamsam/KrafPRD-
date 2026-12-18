use std::path::{Path, PathBuf};

use crate::providers::{get_provider_preset, Protocol};

/// Server-side fallback LLM configuration (BYOM requests always take precedence).
#[derive(Debug, Clone)]
pub struct LlmDefaults {
    pub provider: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub prd_model: String,
    pub configured: bool,
}

/// Stripe billing configuration. All fields optional: when unset the
/// paywall degrades to "payments unavailable" and the free flow is untouched.
#[derive(Debug, Clone, Default)]
pub struct Billing {
    pub secret_key: String,
    pub webhook_secret: String,
    pub price_subscription: String,
    pub price_handoff: String,
    pub price_prd_bundle: String,
    pub price_both: String,
    pub origin: String,
    pub api_base: String,
}

impl Billing {
    pub fn enabled(&self) -> bool {
        !self.secret_key.is_empty() && !self.webhook_secret.is_empty()
    }

    pub fn subscription_enabled(&self) -> bool {
        self.enabled() && !self.price_subscription.is_empty()
    }

    #[allow(dead_code)]
    /// True when any Stripe configuration env var is present.
    pub fn any_configured(&self) -> bool {
        !self.secret_key.is_empty()
            || !self.webhook_secret.is_empty()
            || !self.price_subscription.is_empty()
            || !self.price_handoff.is_empty()
            || !self.price_prd_bundle.is_empty()
            || !self.price_both.is_empty()
    }

    pub fn price_for(&self, feature: &str) -> Option<&str> {
        let price = match feature {
            "handoff" => &self.price_handoff,
            "prd_bundle" => &self.price_prd_bundle,
            "both" => &self.price_both,
            _ => return None,
        };
        (!price.is_empty()).then_some(price.as_str())
    }
}

/// Umami analytics tracker. Injected into the served SPA at runtime so a
/// single image works with or without analytics.
#[derive(Debug, Clone)]
pub struct Umami {
    /// Public URL of the tracker script (e.g. `https://analytics.example.com/script.js`).
    pub script_url: String,
    /// Website ID shown in the Umami dashboard (`data-website-id`).
    pub website_id: String,
}

/// Google OAuth 2.0 configuration.
#[derive(Debug, Clone, Default)]
pub struct GoogleOAuth {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub auth_url: String,
    pub token_url: String,
    pub userinfo_url: String,
}

impl GoogleOAuth {
    pub fn enabled(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub umami: Option<Umami>,
    pub llm: LlmDefaults,
    pub billing: Billing,
    pub google: GoogleOAuth,
    /// Enables `/api/auth/register` and `/api/auth/login` alongside Google OAuth.
    pub password_auth_enabled: bool,
    /// Optional Resend API key for sending password-reset emails.
    pub resend_api_key: String,
    pub resend_from: String,
    /// Empty disables `X-Admin-Key` header auth (admin User role via `ADMIN_EMAILS` still works).
    pub admin_key: String,
    /// Signing secret for the Better Auth Rust engine.
    pub better_auth_secret: String,
    /// Comma-separated emails automatically elevated to `admin` role.
    pub admin_emails: Vec<String>,
    /// Optional override for open-source self-hosted mode (`KRAFPRD_SELF_HOSTED`).
    /// When `None`, `is_self_hosted()` returns `true` iff no Stripe billing vars are set.
    pub self_hosted_override: Option<bool>,
}

impl Config {
    /// Open-source mode: always enabled by default so PRDs, PDF export,
    /// and full agent handoff are unlocked without subscriptions or paywalls.
    pub fn is_self_hosted(&self) -> bool {
        self.self_hosted_override.unwrap_or(true)
    }

    pub fn is_admin_email(&self, email: &str) -> bool {
        let normalized = crate::auth::normalize_email(email);
        !normalized.is_empty() && self.admin_emails.iter().any(|e| e == &normalized)
    }
}

fn load_env_files() {
    // Best effort: the first file found wins, later files never override existing vars.
    for candidate in [
        ".env",
        "server/.env",
        "crates/server/.env",
        "../.env",
        "../server/.env",
    ] {
        let path = Path::new(candidate);
        if path.exists() {
            let _ = dotenvy::from_path(path);
        }
    }
}

fn env_or(key: &str, fallback: impl Into<String>) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| fallback.into())
}

fn trim_trailing_slashes(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}

impl Config {
    pub fn from_env() -> Self {
        load_env_files();

        let provider = env_or("LLM_PROVIDER", "openai");
        let preset = get_provider_preset(&provider);

        let base_url = trim_trailing_slashes(&env_or("OPENAI_BASE_URL", preset.base_url));
        let api_key = env_or("OPENAI_API_KEY", "");
        let model = env_or(
            "OPENAI_MODEL",
            preset.models.first().map(|m| m.id).unwrap_or(""),
        );
        let prd_model = env_or("OPENAI_PRD_MODEL", &model);

        let configured = !api_key.is_empty()
            || (preset.id == "ollama" && !model.is_empty())
            || (preset.id == "custom"
                && std::env::var("OPENAI_BASE_URL").is_ok()
                && !model.is_empty());

        let port = env_or("PORT", "8787").parse().unwrap_or(8787);
        let data_dir = PathBuf::from(env_or("DATA_DIR", "./data"));
        let static_dir = PathBuf::from(env_or("KRAFPRD_STATIC_DIR", "crates/app/dist"));

        let umami_script_url = env_or("UMAMI_SCRIPT_URL", "");
        let umami_website_id = env_or("UMAMI_WEBSITE_ID", "");
        let umami = match (umami_script_url.is_empty(), umami_website_id.is_empty()) {
            (false, false) => Some(Umami {
                script_url: umami_script_url,
                website_id: umami_website_id,
            }),
            (true, true) => None,
            _ => {
                tracing::warn!(
                    "Umami analytics disabled: set both UMAMI_SCRIPT_URL and UMAMI_WEBSITE_ID"
                );
                None
            }
        };

        let admin_emails = env_or("ADMIN_EMAILS", "")
            .split(',')
            .map(crate::auth::normalize_email)
            .filter(|s| !s.is_empty())
            .collect();

        let origin = trim_trailing_slashes(&env_or("APP_ORIGIN", "http://localhost:8787"));
        let google_redirect_uri = env_or(
            "GOOGLE_REDIRECT_URI",
            format!("{origin}/api/auth/google/callback"),
        );
        let password_auth_enabled = match std::env::var("ALLOW_PASSWORD_AUTH") {
            Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
            Err(_) => true,
        };

        let better_auth_secret = env_or(
            "BETTER_AUTH_SECRET",
            env_or(
                "AUTH_SECRET",
                "krafprd-better-auth-development-secret-change-me",
            ),
        );

        let billing = Billing {
            secret_key: env_or("STRIPE_SECRET_KEY", ""),
            webhook_secret: env_or("STRIPE_WEBHOOK_SECRET", ""),
            price_subscription: env_or("STRIPE_PRICE_SUBSCRIPTION", ""),
            price_handoff: env_or("STRIPE_PRICE_HANDOFF", ""),
            price_prd_bundle: env_or("STRIPE_PRICE_PRD_BUNDLE", ""),
            price_both: env_or("STRIPE_PRICE_BOTH", ""),
            origin,
            api_base: trim_trailing_slashes(&env_or(
                "STRIPE_API_BASE",
                "https://api.stripe.com/v1",
            )),
        };

        let self_hosted_override = std::env::var("KRAFPRD_SELF_HOSTED")
            .or_else(|_| std::env::var("SELF_HOSTED"))
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));

        Self {
            port,
            data_dir,
            static_dir,
            umami,
            admin_key: env_or("ADMIN_KEY", ""),
            better_auth_secret,
            admin_emails,
            self_hosted_override,
            password_auth_enabled,
            resend_api_key: env_or("RESEND_API_KEY", ""),
            resend_from: env_or("RESEND_FROM", "KrafPRD <onboarding@resend.dev>"),
            google: GoogleOAuth {
                client_id: env_or("GOOGLE_CLIENT_ID", ""),
                client_secret: env_or("GOOGLE_CLIENT_SECRET", ""),
                redirect_uri: google_redirect_uri,
                auth_url: env_or(
                    "GOOGLE_AUTH_URL",
                    "https://accounts.google.com/o/oauth2/v2/auth",
                ),
                token_url: env_or(
                    "GOOGLE_TOKEN_URL",
                    "https://oauth2.googleapis.com/token",
                ),
                userinfo_url: env_or(
                    "GOOGLE_USERINFO_URL",
                    "https://openidconnect.googleapis.com/v1/userinfo",
                ),
            },
            billing,
            llm: LlmDefaults {
                provider,
                protocol: Protocol::parse(&env_or("LLM_PROTOCOL", preset.protocol.as_str())),
                base_url,
                api_key,
                model,
                prd_model,
                configured,
            },
        }
    }
}
