use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::config::LlmDefaults;
use crate::error::{AppError, AppResult};
use crate::providers::{get_provider_preset, Protocol};

use super::{ByomConfig, LlmConfig, Msg};

pub(super) fn v1_fallback_hosts() -> &'static Mutex<HashSet<String>> {
    static HOSTS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    HOSTS.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(super) fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .read_timeout(std::time::Duration::from_secs(120))
            .connect_timeout(std::time::Duration::from_secs(30))
            .pool_max_idle_per_host(8)
            .tcp_nodelay(true)
            .build()
            .expect("failed to build HTTP client")
    })
}

fn trim_trailing_slashes(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}

fn strip_suffix_ignore_ascii_case<'a>(input: &'a str, suffix: &str) -> Option<&'a str> {
    if input.len() >= suffix.len() {
        let split = input.len() - suffix.len();
        if input.is_char_boundary(split) && input[split..].eq_ignore_ascii_case(suffix) {
            return Some(&input[..split]);
        }
    }
    None
}

pub(super) fn normalize_base_url(raw: &str, protocol: Protocol) -> String {
    let mut url = trim_trailing_slashes(raw);
    if url.is_empty() {
        return url;
    }
    if !url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/') {
        let scheme = if url.starts_with("localhost")
            || url.starts_with("127.0.0.1")
            || url.starts_with("0.0.0.0")
            || url.starts_with("[::1]")
        {
            "http://"
        } else {
            "https://"
        };
        url = format!("{scheme}{url}");
    }

    let suffixes: &[&str] = match protocol {
        Protocol::Openai => &["/chat/completions", "/completions"],
        Protocol::Anthropic => &["/messages"],
        Protocol::Gemini => &["/models"],
    };
    for suffix in suffixes {
        if let Some(stripped) = strip_suffix_ignore_ascii_case(&url, suffix) {
            url = trim_trailing_slashes(stripped);
            break;
        }
    }
    url
}

pub(super) fn normalize_api_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
    {
        rest.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn should_retry_with_v1(base_url: &str) -> bool {
    let lower = base_url.to_ascii_lowercase();
    ![
        "/v1",
        "/v2",
        "/v3",
        "/v4",
        "/v1beta",
        "/v1alpha",
        "/openai",
        "/api",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}

/* ------------------------------- resolution ------------------------------ */

/// Non-secret model metadata for server-side state/logging.
pub fn sanitize_active_model(byom: &Option<ByomConfig>) -> Option<Value> {
    let byom = byom.as_ref()?;
    if byom.use_server_default {
        return None;
    }
    let preset = get_provider_preset(byom.provider.as_deref().unwrap_or("openai"));
    let protocol_str = byom
        .protocol
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| preset.protocol.as_str());
    let protocol = Protocol::parse(protocol_str);
    let base_url = normalize_base_url(
        byom.base_url
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(preset.base_url),
        protocol,
    );
    let model = byom.model.clone().unwrap_or_default().trim().to_string();
    let prd_model = byom
        .prd_model
        .clone()
        .unwrap_or_default()
        .trim()
        .to_string();
    if model.is_empty() || base_url.is_empty() {
        return None;
    }
    Some(json!({
        "provider": preset.id,
        "protocol": protocol.as_str(),
        "baseUrl": base_url,
        "model": model,
        "prdModel": prd_model,
    }))
}

pub fn resolve_llm_config(
    byom: &Option<ByomConfig>,
    defaults: &LlmDefaults,
    use_prd_model: bool,
) -> LlmConfig {
    let use_server_default = byom
        .as_ref()
        .map(|b| b.use_server_default)
        .unwrap_or(true);

    if use_server_default {
        let preset = get_provider_preset(&defaults.provider);
        return LlmConfig {
            source: "server",
            provider: if defaults.provider.is_empty() {
                preset.id.to_string()
            } else {
                defaults.provider.clone()
            },
            protocol: defaults.protocol,
            base_url: normalize_base_url(&defaults.base_url, defaults.protocol),
            api_key: normalize_api_key(&defaults.api_key),
            requires_key: preset.requires_key,
            model: if use_prd_model {
                defaults.prd_model.clone()
            } else {
                defaults.model.clone()
            },
        };
    }

    let byom = byom.as_ref().expect("checked above");
    let preset = get_provider_preset(byom.provider.as_deref().unwrap_or("openai"));
    let protocol = Protocol::parse(
        byom.protocol
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| preset.protocol.as_str()),
    );
    let base_url = normalize_base_url(
        byom.base_url
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(preset.base_url),
        protocol,
    );

    let selected = if use_prd_model {
        byom.prd_model
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .or(byom.model.as_deref())
    } else {
        byom.model.as_deref()
    }
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
    .or_else(|| preset.models.first().map(|m| m.id.to_string()))
    .unwrap_or_default();

    LlmConfig {
        source: "byom",
        provider: preset.id.to_string(),
        protocol,
        base_url,
        api_key: normalize_api_key(byom.api_key.as_deref().unwrap_or("")),
        requires_key: byom.requires_key.unwrap_or(preset.requires_key),
        model: selected,
    }
}

fn is_disallowed_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

fn allow_local_llm() -> bool {
    if cfg!(test) {
        return true;
    }
    if let Ok(val) = std::env::var("ALLOW_LOCAL_LLM") {
        let lower = val.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "1" | "true" | "yes") {
            return true;
        }
        if matches!(lower.as_str(), "0" | "false" | "no") {
            return false;
        }
    }
    // Open-source local-first default: allow localhost/private LLM servers (e.g. Ollama)
    // unless ALLOW_LOCAL_LLM=0 is explicitly set for public multi-tenant deployments.
    true
}

pub fn assert_ready(cfg: &LlmConfig) -> AppResult<()> {
    if cfg.base_url.is_empty() {
        return Err(AppError::bad_request("Base URL model belum ditetapkan.")
            .with_code("MISSING_BASE_URL"));
    }
    let Ok(parsed) = reqwest::Url::parse(&cfg.base_url) else {
        return Err(AppError::bad_request(format!(
            "Base URL API tidak sah: \"{}\". Pastikan ia bermula dengan http:// atau https://.",
            cfg.base_url
        ))
        .with_code("INVALID_BASE_URL"));
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(AppError::bad_request(
            "Base URL API mestilah http:// atau https:// tanpa kelayakan dalam URL.",
        )
        .with_code("INVALID_BASE_URL"));
    }
    if !allow_local_llm() {
        let host = parsed.host_str().unwrap_or("").trim_end_matches('.');
        let is_local_name = host.eq_ignore_ascii_case("localhost")
            || host.to_ascii_lowercase().ends_with(".localhost")
            || host.to_ascii_lowercase().ends_with(".local")
            || host.to_ascii_lowercase().ends_with(".internal");
        if is_local_name {
            return Err(AppError::bad_request(
                "Base URL tidak boleh menghala ke hos tempatan atau rangkaian dalaman.",
            )
            .with_code("INVALID_BASE_URL"));
        }
        if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
            if is_disallowed_ip(ip) {
                return Err(AppError::bad_request(
                    "Base URL tidak boleh menghala ke alamat IP peribadi atau tempatan.",
                )
                .with_code("INVALID_BASE_URL"));
            }
        }
    }
    if cfg.model.is_empty() {
        return Err(
            AppError::bad_request("Nama model belum dipilih.").with_code("MISSING_MODEL")
        );
    }
    if cfg.requires_key && cfg.api_key.is_empty() {
        return Err(AppError::unauthorized(
            "Kunci API belum ditetapkan. Sila masukkan kunci API anda di tetapan BYOM.",
        )
        .with_code("MISSING_API_KEY"));
    }
    if !cfg.api_key.is_empty() && reqwest::header::HeaderValue::from_str(&cfg.api_key).is_err() {
        return Err(AppError::bad_request(
            "Kunci API mengandungi aksara tidak sah. Sila semak dan tampal semula kunci API anda.",
        )
        .with_code("INVALID_API_KEY"));
    }
    Ok(())
}

/* -------------------------------- helpers -------------------------------- */

pub(super) fn strip_model_namespace(model: &str) -> &str {
    let trimmed = model.trim();
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

pub(super) fn is_openai_reasoning_model(model: &str) -> bool {
    let lower = strip_model_namespace(model).to_ascii_lowercase();
    ["o1", "o3", "o4", "gpt-5"].iter().any(|prefix| {
        lower
            .strip_prefix(prefix)
            .map(|rest| rest.is_empty() || rest.starts_with('-') || rest.starts_with('.'))
            .unwrap_or(false)
    })
}

/// Known per-model hard output token ceilings so we don't trigger avoidable 400s.
pub(super) fn model_max_output_ceiling(model: &str) -> Option<u32> {
    let lower = strip_model_namespace(model).to_ascii_lowercase();
    if lower.starts_with("gpt-4o") || lower == "qwen-qwq-32b" || lower.starts_with("claude-3-7-") {
        return Some(16384);
    }
    if lower.starts_with("claude-3-5-") || lower.starts_with("claude-3.5-") {
        return Some(8192);
    }
    if lower.starts_with("claude-3-opus")
        || lower.starts_with("claude-3-sonnet")
        || lower.starts_with("claude-3-haiku")
    {
        return Some(4096);
    }
    if lower.starts_with("gemini-2.0-") || lower.starts_with("gemini-1.5-") {
        return Some(8192);
    }
    if lower == "deepseek-chat" {
        return Some(8192);
    }
    None
}

pub(super) fn clamp_max_tokens(model: &str, requested: u32) -> u32 {
    match model_max_output_ceiling(model) {
        Some(cap) => requested.min(cap),
        None => requested,
    }
}

/// Models that may spend a portion of `max_tokens` on internal chain-of-thought
/// (`reasoning_content` / thinking blocks) before emitting visible output tokens.
pub(super) fn is_thinking_capable_model(model: &str) -> bool {
    if is_openai_reasoning_model(model) {
        return true;
    }
    let lower = model.to_ascii_lowercase();
    [
        "deepseek",
        "reasoner",
        "r1",
        "qwq",
        "qwen3",
        "thinking",
        "gemini-2.5",
        "gemini-3",
        "claude-3-7",
        "claude-sonnet-4",
        "claude-opus-4",
        "claude-haiku-4",
        "grok-3-mini",
        "grok-4",
        "gpt-oss",
        "magistral",
        "phi-4-reasoning",
        "nemotron",
        "kimi",
        "glm",
        "minimax",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub(super) fn split_system_messages(messages: &[Msg]) -> (String, Vec<Msg>) {
    let mut system_parts = Vec::new();
    let mut rest: Vec<Msg> = Vec::new();
    for m in messages {
        if m.role == "system" {
            if !m.content.trim().is_empty() {
                system_parts.push(m.content.clone());
            }
        } else {
            if m.content.trim().is_empty() {
                continue;
            }
            let role = if m.role == "assistant" {
                "assistant"
            } else {
                "user"
            };
            // Coalesce consecutive same-role turns (Anthropic/Gemini require alternating roles).
            if let Some(last) = rest.last_mut().filter(|prev| prev.role == role) {
                last.content.push_str("\n\n");
                last.content.push_str(&m.content);
            } else {
                rest.push(Msg {
                    role: role.into(),
                    content: m.content.clone(),
                });
            }
        }
    }
    (system_parts.join("\n\n"), rest)
}


pub(super) fn resolve_stream_max_tokens(cfg: &LlmConfig, requested: u32) -> u32 {
    if requested != 8192 {
        return clamp_max_tokens(&cfg.model, requested);
    }
    // Request 32768 by default so full 13-section PRDs (and any internal
    // thinking tokens) finish in a single pass without truncation; models with
    // lower known caps are clamped upfront and stricter upstreams step down.
    clamp_max_tokens(&cfg.model, 32768)
}

