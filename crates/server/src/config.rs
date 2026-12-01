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

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub llm: LlmDefaults,
    pub billing: Billing,
    /// Empty disables `X-Admin-Key` header auth (admin User role via `ADMIN_EMAILS` still works).
    pub admin_key: String,
    /// Comma-separated emails automatically elevated to `admin` role.
    pub admin_emails: Vec<String>,
}

impl Config {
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

        let admin_emails = env_or("ADMIN_EMAILS", "")
            .split(',')
            .map(crate::auth::normalize_email)
            .filter(|s| !s.is_empty())
            .collect();

        Self {
            port,
            data_dir,
            static_dir,
            admin_key: env_or("ADMIN_KEY", ""),
            admin_emails,
            billing: Billing {
                secret_key: env_or("STRIPE_SECRET_KEY", ""),
                webhook_secret: env_or("STRIPE_WEBHOOK_SECRET", ""),
                price_subscription: env_or("STRIPE_PRICE_SUBSCRIPTION", ""),
                price_handoff: env_or("STRIPE_PRICE_HANDOFF", ""),
                price_prd_bundle: env_or("STRIPE_PRICE_PRD_BUNDLE", ""),
                price_both: env_or("STRIPE_PRICE_BOTH", ""),
                origin: trim_trailing_slashes(&env_or("APP_ORIGIN", "http://localhost:8787")),
                api_base: trim_trailing_slashes(&env_or(
                    "STRIPE_API_BASE",
                    "https://api.stripe.com/v1",
                )),
            },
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
