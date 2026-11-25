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

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub llm: LlmDefaults,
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
        let static_dir = PathBuf::from(env_or("SPECKRAF_STATIC_DIR", "crates/app/dist"));

        Self {
            port,
            data_dir,
            static_dir,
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
