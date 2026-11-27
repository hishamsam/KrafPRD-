use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::config::LlmDefaults;
use crate::error::{AppError, AppResult};
use crate::providers::{get_provider_preset, Protocol};

/* --------------------------------- types --------------------------------- */

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Msg {
    pub role: String,
    pub content: String,
}

impl Msg {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
        }
    }
}

/// Per-request BYOM payload supplied by the browser. API keys are held in memory
/// only for the duration of the upstream call and are never persisted or logged.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ByomConfig {
    #[serde(default)]
    pub use_server_default: bool,
    pub provider: Option<String>,
    pub protocol: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: Option<String>,
    pub prd_model: Option<String>,
    pub requires_key: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    #[allow(dead_code)]
    pub source: &'static str,
    pub provider: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub api_key: String,
    pub requires_key: bool,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct StreamOutcome {
    pub text: String,
    pub finish_reason: Option<String>,
    pub completed: bool,
    pub had_reasoning: bool,
}

#[derive(Debug, Clone)]
struct CompletionOutcome {
    text: String,
    finish_reason: Option<String>,
    had_reasoning: bool,
}

fn v1_fallback_hosts() -> &'static Mutex<HashSet<String>> {
    static HOSTS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    HOSTS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(600))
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

fn normalize_base_url(raw: &str, protocol: Protocol) -> String {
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

fn normalize_api_key(raw: &str) -> String {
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

fn should_retry_with_v1(base_url: &str) -> bool {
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

pub fn assert_ready(cfg: &LlmConfig) -> AppResult<()> {
    if cfg.base_url.is_empty() {
        return Err(AppError::bad_request("Base URL model belum ditetapkan.")
            .with_code("MISSING_BASE_URL"));
    }
    if reqwest::Url::parse(&cfg.base_url).is_err() {
        return Err(AppError::bad_request(format!(
            "Base URL API tidak sah: \"{}\". Pastikan ia bermula dengan http:// atau https://.",
            cfg.base_url
        ))
        .with_code("INVALID_BASE_URL"));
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

fn strip_model_namespace(model: &str) -> &str {
    let trimmed = model.trim();
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

fn is_openai_reasoning_model(model: &str) -> bool {
    let lower = strip_model_namespace(model).to_ascii_lowercase();
    ["o1", "o3", "o4", "gpt-5"].iter().any(|prefix| {
        lower
            .strip_prefix(prefix)
            .map(|rest| rest.is_empty() || rest.starts_with('-') || rest.starts_with('.'))
            .unwrap_or(false)
    })
}

/// Known per-model hard output token ceilings so we don't trigger avoidable 400s.
fn model_max_output_ceiling(model: &str) -> Option<u32> {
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

fn clamp_max_tokens(model: &str, requested: u32) -> u32 {
    match model_max_output_ceiling(model) {
        Some(cap) => requested.min(cap),
        None => requested,
    }
}

/// Models that may spend a portion of `max_tokens` on internal chain-of-thought
/// (`reasoning_content` / thinking blocks) before emitting visible output tokens.
fn is_thinking_capable_model(model: &str) -> bool {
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

fn split_system_messages(messages: &[Msg]) -> (String, Vec<Msg>) {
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

fn extract_text_value(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter(|item| {
                !matches!(
                    item.get("type").and_then(Value::as_str),
                    Some("thinking" | "reasoning")
                )
            })
            .map(|item| match item {
                Value::String(s) => s.clone(),
                other => other
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
            .collect::<Vec<_>>()
            .join(""),
        Value::Null => String::new(),
        _ => String::new(),
    }
}

fn extract_openai_choice_text(choice: &Value) -> String {
    let candidates = [
        choice.pointer("/delta/content"),
        choice.pointer("/delta/text"),
        choice.pointer("/message/content"),
        choice.get("text"),
    ];
    for candidate in candidates.into_iter().flatten() {
        let text = extract_text_value(candidate);
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

async fn read_error_body(response: reqwest::Response) -> String {
    let text = response.text().await.unwrap_or_default();
    if let Ok(parsed) = serde_json::from_str::<Value>(&text) {
        if let Some(message) = parsed
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| parsed.get("error").and_then(Value::as_str))
            .or_else(|| parsed.pointer("/0/error/message").and_then(Value::as_str))
            .or_else(|| parsed.get("message").and_then(Value::as_str))
            .or_else(|| parsed.get("detail").and_then(Value::as_str))
        {
            return message.chars().take(400).collect();
        }
    }
    text.chars().take(400).collect()
}

async fn upstream_error(prefix: &str, response: reqwest::Response) -> AppError {
    let status = response.status().as_u16();
    let detail = read_error_body(response).await;
    match status {
        401 | 403 => AppError::new(
            axum::http::StatusCode::UNAUTHORIZED,
            format!("{prefix} ({status}): {detail} — Semak kunci API dan kebenaran model dalam tetapan BYOM."),
        )
        .with_code("LLM_AUTH_ERROR"),
        429 => AppError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            format!("{prefix} (429): {detail} — Had kadar atau kuota API tercapai. Cuba sebentar lagi atau tukar model dalam tetapan BYOM."),
        )
        .with_code("LLM_RATE_LIMITED"),
        404 => AppError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            format!("{prefix} (404): {detail} — Semak nama model dan Base URL dalam tetapan BYOM."),
        )
        .with_code("LLM_NOT_FOUND"),
        _ => AppError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            format!("{prefix} ({status}): {detail}"),
        ),
    }
}

/// Reads a byte stream line by line using a cursor so each chunk compacts at most once.
async fn read_stream_lines<F>(response: reqwest::Response, mut on_line: F) -> AppResult<()>
where
    F: FnMut(&str) -> AppResult<()>,
{
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        buffer.extend_from_slice(&chunk);
        let mut start = 0usize;
        while let Some(rel) = buffer[start..].iter().position(|b| *b == b'\n') {
            let end = start + rel;
            let line = String::from_utf8_lossy(&buffer[start..end]);
            on_line(line.trim_end_matches('\r'))?;
            start = end + 1;
        }
        if start > 0 {
            buffer.drain(..start);
        }
    }
    if !buffer.is_empty() {
        let line = String::from_utf8_lossy(&buffer);
        on_line(line.trim_end_matches(['\r', '\n']))?;
    }
    Ok(())
}

/* ----------------------------- OpenAI protocol --------------------------- */

fn openai_headers(cfg: &LlmConfig) -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    if !cfg.api_key.is_empty() {
        if let Ok(value) = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", cfg.api_key))
        {
            headers.insert(reqwest::header::AUTHORIZATION, value);
        }
    }
    if cfg.provider == "openrouter" {
        headers.insert(
            reqwest::header::HeaderName::from_static("http-referer"),
            reqwest::header::HeaderValue::from_static("https://github.com/krafprd/krafprd"),
        );
        headers.insert(
            reqwest::header::HeaderName::from_static("x-title"),
            reqwest::header::HeaderValue::from_static("KrafPRD"),
        );
    }
    headers
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenAiRequestMode {
    use_completion_tokens: bool,
    include_temperature: bool,
    merge_system_into_user: bool,
}

impl OpenAiRequestMode {
    fn for_model(model: &str) -> Self {
        let reasoning = is_openai_reasoning_model(model);
        Self {
            use_completion_tokens: reasoning,
            include_temperature: !reasoning,
            merge_system_into_user: false,
        }
    }
}

fn openai_payload_with_options(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
    mode: OpenAiRequestMode,
) -> Value {
    let formatted_messages: Vec<Value> = if mode.merge_system_into_user {
        let (system, mut chat) = split_system_messages(messages);
        if !system.is_empty() {
            if let Some(first_user) = chat.iter_mut().find(|m| m.role == "user") {
                first_user.content = format!("{system}\n\n{}", first_user.content);
            } else {
                chat.insert(0, Msg::new("user", system));
            }
        }
        chat.into_iter()
            .map(|m| json!({"role": m.role, "content": m.content}))
            .collect()
    } else {
        messages
            .iter()
            .map(|m| json!({"role": m.role, "content": m.content}))
            .collect()
    };

    let mut payload = json!({
        "model": cfg.model,
        "messages": formatted_messages,
        "stream": stream,
    });
    if mode.use_completion_tokens {
        payload["max_completion_tokens"] = json!(max_tokens);
    } else {
        payload["max_tokens"] = json!(max_tokens);
    }
    if mode.include_temperature {
        payload["temperature"] = json!(temperature);
    }
    payload
}

#[cfg(test)]
fn openai_payload_with_mode(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
    use_completion_tokens: bool,
) -> Value {
    openai_payload_with_options(
        messages,
        cfg,
        temperature,
        max_tokens,
        stream,
        OpenAiRequestMode {
            use_completion_tokens,
            include_temperature: !use_completion_tokens,
            merge_system_into_user: false,
        },
    )
}

fn adapt_openai_mode(err: &AppError, current: OpenAiRequestMode) -> Option<OpenAiRequestMode> {
    let lower = err.message.to_ascii_lowercase();
    let is_param_err = lower.contains("400")
        || lower.contains("422")
        || lower.contains("unsupported")
        || lower.contains("unrecognized")
        || lower.contains("unknown")
        || lower.contains("invalid");
    if !is_param_err {
        return None;
    }

    let mut next = current;
    if current.use_completion_tokens && lower.contains("max_completion_tokens") {
        next.use_completion_tokens = false;
    } else if !current.use_completion_tokens
        && lower.contains("max_tokens")
        && (lower.contains("unsupported")
            || lower.contains("not supported")
            || lower.contains("max_completion_tokens"))
    {
        next.use_completion_tokens = true;
    }

    if current.include_temperature
        && lower.contains("temperature")
        && (lower.contains("unsupported")
            || lower.contains("not supported")
            || lower.contains("only the default")
            || lower.contains("does not support"))
    {
        next.include_temperature = false;
    }

    if !current.merge_system_into_user
        && (lower.contains("system") || lower.contains("messages[0].role"))
        && (lower.contains("role")
            || lower.contains("unsupported")
            || lower.contains("not supported")
            || lower.contains("developer"))
    {
        next.merge_system_into_user = true;
    }

    (next != current).then_some(next)
}

async fn post_openai_with_adaptive_retry(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
) -> AppResult<reqwest::Response> {
    let mut mode = OpenAiRequestMode::for_model(&cfg.model);
    for _attempt in 0..4 {
        let payload =
            openai_payload_with_options(messages, cfg, temperature, max_tokens, stream, mode);
        let response = post_openai(cfg, &payload).await?;
        if response.status().is_success() {
            return Ok(response);
        }
        let err = upstream_error("LLM error", response).await;
        if let Some(next_mode) = adapt_openai_mode(&err, mode) {
            tracing::info!(
                model = %cfg.model,
                ?mode,
                ?next_mode,
                "adapting OpenAI-compatible request parameters after 400/422"
            );
            mode = next_mode;
            continue;
        }
        return Err(err);
    }
    unreachable!("loop always returns within 4 attempts")
}

fn is_html_response(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.to_ascii_lowercase().contains("text/html"))
        .unwrap_or(false)
}

async fn post_openai(cfg: &LlmConfig, payload: &Value) -> AppResult<reqwest::Response> {
    let headers = openai_headers(cfg);
    let cached_v1 = should_retry_with_v1(&cfg.base_url)
        && v1_fallback_hosts()
            .lock()
            .map(|set| set.contains(&cfg.base_url))
            .unwrap_or(false);

    if cached_v1 {
        let direct_v1 = format!("{}/v1/chat/completions", cfg.base_url);
        return Ok(http_client()
            .post(direct_v1)
            .headers(headers)
            .json(payload)
            .send()
            .await?);
    }

    let url = format!("{}/chat/completions", cfg.base_url);
    let response = http_client()
        .post(&url)
        .headers(headers.clone())
        .json(payload)
        .send()
        .await?;

    let needs_v1_retry = (matches!(
        response.status(),
        reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::METHOD_NOT_ALLOWED
    ) || (response.status().is_success() && is_html_response(&response)))
        && should_retry_with_v1(&cfg.base_url);

    if needs_v1_retry {
        let fallback_url = format!("{}/v1/chat/completions", cfg.base_url);
        tracing::info!(
            from = %url,
            to = %fallback_url,
            "retrying OpenAI-compatible request with /v1 prefix"
        );
        let retried = http_client()
            .post(fallback_url)
            .headers(headers)
            .json(payload)
            .send()
            .await?;
        if retried.status().is_success() && !is_html_response(&retried) {
            if let Ok(mut set) = v1_fallback_hosts().lock() {
                set.insert(cfg.base_url.clone());
            }
        }
        return Ok(retried);
    }

    Ok(response)
}

fn choice_has_reasoning(choice: &Value) -> bool {
    [
        choice.pointer("/delta/reasoning_content"),
        choice.pointer("/delta/reasoning"),
        choice.pointer("/message/reasoning_content"),
        choice.pointer("/message/reasoning"),
    ]
    .into_iter()
    .flatten()
    .any(|v| v.as_str().map(|s| !s.is_empty()).unwrap_or(false))
}

async fn openai_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    let response =
        post_openai_with_adaptive_retry(messages, cfg, temperature, max_tokens, false).await?;

    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of a JSON API response. Check your API Base URL (e.g. ensure `/v1` is correct).",
            cfg.base_url
        )));
    }

    let data: Value = response.json().await?;
    if let Some(error) = data.get("error") {
        let detail = error
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| error.to_string());
        return Err(AppError::upstream(format!(
            "LLM error: {}",
            detail.chars().take(400).collect::<String>()
        )));
    }
    let choice = data.pointer("/choices/0").unwrap_or(&Value::Null);
    let finish_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(str::to_string);
    let had_reasoning = choice_has_reasoning(choice);
    Ok(CompletionOutcome {
        text: extract_openai_choice_text(choice),
        finish_reason,
        had_reasoning,
    })
}

async fn openai_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let response =
        post_openai_with_adaptive_retry(messages, cfg, temperature, max_tokens, true).await?;

    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of an SSE/JSON model stream. Check your API Base URL (e.g. ensure `/v1` is correct).",
            cfg.base_url
        )));
    }

    // Some OpenAI-compatible proxies ignore `stream: true` and answer with one JSON body.
    let is_json = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("application/json"))
        .unwrap_or(false);

    if is_json {
        let data: Value = response.json().await?;
        if let Some(error) = data.get("error") {
            let detail = error
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Err(AppError::upstream(format!(
                "LLM error: {}",
                detail.chars().take(400).collect::<String>()
            )));
        }
        let choice = data.pointer("/choices/0").unwrap_or(&Value::Null);
        let text = extract_openai_choice_text(choice);
        let had_reasoning = choice_has_reasoning(choice);
        if !text.is_empty() {
            sink(&text);
        }
        let finish = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .unwrap_or("stop")
            .to_string();
        return Ok(StreamOutcome {
            completed: !is_length_stop(Some(&finish)),
            text,
            finish_reason: Some(finish),
            had_reasoning,
        });
    }

    let mut full = String::new();
    let mut saw_sse_data = false;
    let mut saw_done = false;
    let mut saw_reasoning = false;
    let mut finish_reason: Option<String> = None;
    let mut raw_lines: Vec<String> = Vec::new();
    let mut stream_error: Option<AppError> = None;

    read_stream_lines(response, |line| {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        if !trimmed.starts_with("data:") {
            if !saw_sse_data {
                raw_lines.push(trimmed.to_string());
            } else if trimmed.starts_with('{') {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    if let Some(error) = parsed.get("error") {
                        let detail = error
                            .get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| error.to_string());
                        stream_error = Some(AppError::upstream(format!(
                            "LLM stream error: {}",
                            detail.chars().take(400).collect::<String>()
                        )));
                    }
                }
            }
            return Ok(());
        }
        saw_sse_data = true;
        let payload = trimmed[5..].trim();
        if payload.is_empty() {
            return Ok(());
        }
        if payload == "[DONE]" {
            saw_done = true;
            return Ok(());
        }
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            return Ok(());
        };
        if let Some(error) = chunk.get("error") {
            let detail = error
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            stream_error = Some(AppError::upstream(format!(
                "LLM stream error: {}",
                detail.chars().take(400).collect::<String>()
            )));
            return Ok(());
        }
        let choice = chunk.pointer("/choices/0").unwrap_or(&Value::Null);
        if choice_has_reasoning(choice) {
            saw_reasoning = true;
        }
        if let Some(reason) = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            finish_reason = Some(reason.to_string());
        }
        let delta = extract_openai_choice_text(choice);
        if !delta.is_empty() {
            full.push_str(&delta);
            sink(&delta);
        }
        Ok(())
    })
    .await?;

    if let Some(error) = stream_error {
        return Err(error);
    }

    // Fallback for a non-SSE JSON body without the proper content type.
    if !saw_sse_data && !raw_lines.is_empty() {
        if let Ok(data) = serde_json::from_str::<Value>(&raw_lines.join("\n")) {
            if let Some(error) = data.get("error") {
                let detail = error
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| error.to_string());
                return Err(AppError::upstream(format!(
                    "LLM error: {}",
                    detail.chars().take(400).collect::<String>()
                )));
            }
            let choice = data.pointer("/choices/0").unwrap_or(&Value::Null);
            let text = extract_openai_choice_text(choice);
            let had_reasoning = choice_has_reasoning(choice);
            if !text.is_empty() {
                sink(&text);
                let finish = choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .unwrap_or("stop")
                    .to_string();
                return Ok(StreamOutcome {
                    completed: !is_length_stop(Some(&finish)),
                    text,
                    finish_reason: Some(finish),
                    had_reasoning,
                });
            }
        }
    }

    let completed = match finish_reason.as_deref() {
        Some(r) => !is_length_stop(Some(r)),
        None => saw_done && !full.trim().is_empty(),
    };
    let normalized_finish = if is_length_stop(finish_reason.as_deref()) {
        Some("length".to_string())
    } else {
        finish_reason
    };
    Ok(StreamOutcome {
        text: full,
        finish_reason: normalized_finish,
        completed,
        had_reasoning: saw_reasoning,
    })
}

/* ---------------------------- Anthropic protocol ------------------------- */

fn anthropic_body(messages: &[Msg], cfg: &LlmConfig, temperature: f32, max_tokens: u32, stream: bool) -> Value {
    let (system, chat) = split_system_messages(messages);
    let mut body = json!({
        "model": cfg.model,
        "max_tokens": max_tokens,
        "temperature": temperature,
        "messages": chat.iter().map(|m| json!({"role": m.role, "content": m.content})).collect::<Vec<_>>(),
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if stream {
        body["stream"] = json!(true);
    }
    body
}

async fn anthropic_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    let mut req = http_client()
        .post(format!("{}/messages", cfg.base_url))
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01");
    if !cfg.api_key.is_empty() {
        req = req.header("x-api-key", &cfg.api_key);
    }
    let response = req
        .json(&anthropic_body(messages, cfg, temperature, max_tokens, false))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Anthropic error", response).await);
    }
    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of an Anthropic API response. Check your API Base URL.",
            cfg.base_url
        )));
    }

    let data: Value = response.json().await?;
    if let Some(error) = data.get("error") {
        let detail = error
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| error.to_string());
        return Err(AppError::upstream(format!(
            "Anthropic error: {}",
            detail.chars().take(400).collect::<String>()
        )));
    }
    let stop_reason = data
        .get("stop_reason")
        .and_then(Value::as_str)
        .map(|r| if r == "max_tokens" { "length".into() } else { r.to_string() });
    let blocks = data.get("content").and_then(Value::as_array);
    let had_reasoning = blocks
        .map(|items| {
            items
                .iter()
                .any(|b| b.get("type").and_then(Value::as_str) == Some("thinking"))
        })
        .unwrap_or(false);
    let text = blocks
        .map(|items| {
            items
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    Ok(CompletionOutcome {
        text,
        finish_reason: stop_reason,
        had_reasoning,
    })
}

async fn anthropic_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let mut req = http_client()
        .post(format!("{}/messages", cfg.base_url))
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01");
    if !cfg.api_key.is_empty() {
        req = req.header("x-api-key", &cfg.api_key);
    }
    let response = req
        .json(&anthropic_body(messages, cfg, temperature, max_tokens, true))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Anthropic error", response).await);
    }
    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of an Anthropic SSE stream. Check your API Base URL.",
            cfg.base_url
        )));
    }

    let is_json = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("application/json"))
        .unwrap_or(false);

    if is_json {
        let data: Value = response.json().await?;
        if let Some(error) = data.get("error") {
            let detail = error
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Err(AppError::upstream(format!(
                "Anthropic error: {}",
                detail.chars().take(400).collect::<String>()
            )));
        }
        let stop_reason = data
            .get("stop_reason")
            .and_then(Value::as_str)
            .map(|r| if r == "max_tokens" { "length".into() } else { r.to_string() });
        let blocks = data.get("content").and_then(Value::as_array);
        let had_reasoning = blocks
            .map(|items| {
                items
                    .iter()
                    .any(|b| b.get("type").and_then(Value::as_str) == Some("thinking"))
            })
            .unwrap_or(false);
        let text = blocks
            .map(|items| {
                items
                    .iter()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        if !text.is_empty() {
            sink(&text);
        }
        return Ok(StreamOutcome {
            completed: !is_length_stop(stop_reason.as_deref()),
            text,
            finish_reason: stop_reason,
            had_reasoning,
        });
    }

    let mut full = String::new();
    let mut stop_reason: Option<String> = None;
    let mut saw_stop = false;
    let mut saw_reasoning = false;
    let mut stream_error: Option<AppError> = None;

    read_stream_lines(response, |line| {
        let trimmed = line.trim();
        let Some(payload) = trimmed.strip_prefix("data:") else {
            return Ok(());
        };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            return Ok(());
        }
        let Ok(event) = serde_json::from_str::<Value>(payload) else {
            return Ok(());
        };
        match event.get("type").and_then(Value::as_str) {
            Some("content_block_start") => {
                if event.pointer("/content_block/type").and_then(Value::as_str) == Some("thinking") {
                    saw_reasoning = true;
                }
            }
            Some("content_block_delta") => match event.pointer("/delta/type").and_then(Value::as_str) {
                Some("text_delta") => {
                    if let Some(text) = event.pointer("/delta/text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            full.push_str(text);
                            sink(text);
                        }
                    }
                }
                Some("thinking_delta") => {
                    saw_reasoning = true;
                }
                _ => {}
            },
            Some("message_delta") => {
                if let Some(reason) = event.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    stop_reason = Some(reason.to_string());
                }
            }
            Some("message_stop") => saw_stop = true,
            Some("error") => {
                let detail = event
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Anthropic stream error");
                stream_error = Some(AppError::upstream(detail.to_string()));
            }
            _ => {}
        }
        Ok(())
    })
    .await?;

    if let Some(error) = stream_error {
        return Err(error);
    }

    let completed = (saw_stop && stop_reason.as_deref() != Some("max_tokens"))
        || stop_reason
            .as_deref()
            .map(|r| r != "max_tokens")
            .unwrap_or(false);
    let finish_reason = if stop_reason.as_deref() == Some("max_tokens") {
        Some("length".to_string())
    } else {
        stop_reason
    };
    Ok(StreamOutcome {
        text: full,
        finish_reason,
        completed,
        had_reasoning: saw_reasoning,
    })
}

/* ------------------------------ Gemini protocol -------------------------- */

fn gemini_body(messages: &[Msg], temperature: f32, max_tokens: u32) -> Value {
    let (system, chat) = split_system_messages(messages);
    let mut body = json!({
        "contents": chat.iter().map(|m| json!({
            "role": if m.role == "assistant" { "model" } else { "user" },
            "parts": [{ "text": m.content }],
        })).collect::<Vec<_>>(),
        "generationConfig": {
            "temperature": temperature,
            "maxOutputTokens": max_tokens,
        },
    });
    if !system.is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }
    body
}

fn extract_gemini_parts_text(parts: Option<&Value>) -> String {
    parts
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

fn clean_gemini_model_id(model: &str) -> &str {
    model.trim().strip_prefix("models/").unwrap_or(model.trim())
}

async fn gemini_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    let url = format!(
        "{}/models/{}:generateContent",
        cfg.base_url,
        urlencoding(clean_gemini_model_id(&cfg.model))
    );
    let mut req = http_client()
        .post(url)
        .header("Content-Type", "application/json");
    if !cfg.api_key.is_empty() {
        req = req.header("x-goog-api-key", &cfg.api_key);
    }
    let response = req
        .json(&gemini_body(messages, temperature, max_tokens))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Gemini error", response).await);
    }
    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of a Gemini API response. Check your API Base URL.",
            cfg.base_url
        )));
    }

    let data: Value = response.json().await?;
    if let Some(block) = data.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
        return Err(AppError::upstream(format!(
            "Gemini blocked the prompt ({block})."
        )));
    }
    let candidate = data.pointer("/candidates/0").unwrap_or(&Value::Null);
    let raw_finish = candidate
        .get("finishReason")
        .and_then(Value::as_str)
        .map(str::to_string);
    let parts = candidate.pointer("/content/parts");
    let had_reasoning = parts
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .any(|p| p.get("thought").and_then(Value::as_bool) == Some(true))
        })
        .unwrap_or(false);
    let text = extract_gemini_parts_text(parts);
    if text.trim().is_empty()
        && matches!(raw_finish.as_deref(), Some("SAFETY" | "RECITATION" | "PROHIBITED_CONTENT"))
    {
        return Err(AppError::upstream(format!(
            "Gemini stopped generation due to {}.",
            raw_finish.unwrap_or_default()
        )));
    }
    let finish_reason = raw_finish.map(|r| if r == "MAX_TOKENS" { "length".into() } else { r });
    Ok(CompletionOutcome {
        text,
        finish_reason,
        had_reasoning,
    })
}

fn extract_gemini_json_outcome(data: &Value) -> AppResult<(String, Option<String>, bool)> {
    if let Some(error) = data.get("error") {
        let detail = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Gemini stream error");
        return Err(AppError::upstream(detail.to_string()));
    }
    if let Some(block) = data.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
        return Err(AppError::upstream(format!(
            "Gemini blocked the prompt ({block})."
        )));
    }
    let candidate = data.pointer("/candidates/0").unwrap_or(&Value::Null);
    let raw_finish = candidate
        .get("finishReason")
        .and_then(Value::as_str)
        .map(str::to_string);
    let parts = candidate.pointer("/content/parts");
    let had_reasoning = parts
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .any(|p| p.get("thought").and_then(Value::as_bool) == Some(true))
        })
        .unwrap_or(false);
    let text = extract_gemini_parts_text(parts);
    Ok((text, raw_finish, had_reasoning))
}

async fn gemini_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let url = format!(
        "{}/models/{}:streamGenerateContent?alt=sse",
        cfg.base_url,
        urlencoding(clean_gemini_model_id(&cfg.model))
    );
    let mut req = http_client()
        .post(url)
        .header("Content-Type", "application/json");
    if !cfg.api_key.is_empty() {
        req = req.header("x-goog-api-key", &cfg.api_key);
    }
    let response = req
        .json(&gemini_body(messages, temperature, max_tokens))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Gemini error", response).await);
    }
    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of a Gemini SSE stream. Check your API Base URL.",
            cfg.base_url
        )));
    }

    // Some Gemini-compatible proxies ignore `?alt=sse` and answer with a JSON body/array.
    let is_json = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("application/json"))
        .unwrap_or(false);

    if is_json {
        let data: Value = response.json().await?;
        let mut full = String::new();
        let mut raw_finish: Option<String> = None;
        let mut had_reasoning = false;
        let items = match &data {
            Value::Array(arr) => arr.as_slice(),
            single => std::slice::from_ref(single),
        };
        for item in items {
            let (text, finish, reasoning) = extract_gemini_json_outcome(item)?;
            if reasoning {
                had_reasoning = true;
            }
            if finish.is_some() {
                raw_finish = finish;
            }
            if !text.is_empty() {
                full.push_str(&text);
                sink(&text);
            }
        }
        if full.trim().is_empty()
            && matches!(
                raw_finish.as_deref(),
                Some("SAFETY" | "RECITATION" | "PROHIBITED_CONTENT")
            )
        {
            return Err(AppError::upstream(format!(
                "Gemini stopped generation due to {}.",
                raw_finish.unwrap_or_default()
            )));
        }
        let completed = raw_finish
            .as_deref()
            .map(|r| r != "MAX_TOKENS")
            .unwrap_or(!full.trim().is_empty());
        let finish_reason = if raw_finish.as_deref() == Some("MAX_TOKENS") {
            Some("length".to_string())
        } else {
            raw_finish
        };
        return Ok(StreamOutcome {
            text: full,
            finish_reason,
            completed,
            had_reasoning,
        });
    }

    let mut full = String::new();
    let mut finish_reason: Option<String> = None;
    let mut saw_reasoning = false;
    let mut saw_sse_data = false;
    let mut raw_lines: Vec<String> = Vec::new();
    let mut stream_error: Option<AppError> = None;

    read_stream_lines(response, |line| {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let Some(payload) = trimmed.strip_prefix("data:") else {
            if !saw_sse_data {
                raw_lines.push(trimmed.to_string());
            }
            return Ok(());
        };
        saw_sse_data = true;
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            return Ok(());
        }
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            return Ok(());
        };
        match extract_gemini_json_outcome(&chunk) {
            Ok((text, finish, reasoning)) => {
                if reasoning {
                    saw_reasoning = true;
                }
                if finish.is_some() {
                    finish_reason = finish;
                }
                if !text.is_empty() {
                    full.push_str(&text);
                    sink(&text);
                }
            }
            Err(err) => {
                stream_error = Some(err);
            }
        }
        Ok(())
    })
    .await?;

    if let Some(error) = stream_error {
        return Err(error);
    }

    if !saw_sse_data && !raw_lines.is_empty() {
        if let Ok(data) = serde_json::from_str::<Value>(&raw_lines.join("\n")) {
            let items = match &data {
                Value::Array(arr) => arr.as_slice(),
                single => std::slice::from_ref(single),
            };
            for item in items {
                let (text, finish, reasoning) = extract_gemini_json_outcome(item)?;
                if reasoning {
                    saw_reasoning = true;
                }
                if finish.is_some() {
                    finish_reason = finish;
                }
                if !text.is_empty() {
                    full.push_str(&text);
                    sink(&text);
                }
            }
        }
    }
    if full.trim().is_empty()
        && matches!(
            finish_reason.as_deref(),
            Some("SAFETY" | "RECITATION" | "PROHIBITED_CONTENT")
        )
    {
        return Err(AppError::upstream(format!(
            "Gemini stopped generation due to {}.",
            finish_reason.unwrap_or_default()
        )));
    }

    let completed = finish_reason
        .as_deref()
        .map(|r| r != "MAX_TOKENS")
        .unwrap_or(false);
    let finish_reason = if finish_reason.as_deref() == Some("MAX_TOKENS") {
        Some("length".to_string())
    } else {
        finish_reason
    };
    Ok(StreamOutcome {
        text: full,
        finish_reason,
        completed,
        had_reasoning: saw_reasoning,
    })
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/* ------------------------------- public API ------------------------------ */

async fn run_protocol_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    match cfg.protocol {
        Protocol::Anthropic => anthropic_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Gemini => gemini_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Openai => openai_complete(messages, cfg, temperature, max_tokens).await,
    }
}

async fn complete_with_meta(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    assert_ready(cfg)?;
    let target_max = if max_tokens >= 1000 && max_tokens < 8192 && is_thinking_capable_model(&cfg.model) {
        clamp_max_tokens(&cfg.model, 8192)
    } else {
        clamp_max_tokens(&cfg.model, max_tokens)
    };
    tracing::info!(
        provider = %cfg.provider,
        model = %cfg.model,
        base_url = %cfg.base_url,
        max_tokens = target_max,
        "llm complete"
    );

    let mut current_max = target_max;
    let first = loop {
        match run_protocol_complete(messages, cfg, temperature, current_max).await {
            Ok(outcome) => break outcome,
            Err(err) if is_max_tokens_rejected(&err) => {
                let next_cap = [16384u32, 8192, 4096]
                    .into_iter()
                    .find(|&cap| cap < current_max);
                if let Some(cap) = next_cap {
                    current_max = cap;
                    continue;
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    };

    // If internal reasoning consumed the entire token budget leaving empty output,
    // retry once with a higher ceiling + concise reasoning hint.
    if first.text.trim().is_empty()
        && (first.had_reasoning || is_length_stop(first.finish_reason.as_deref()))
        && max_tokens >= 500
    {
        let mut concise_msgs = messages.to_vec();
        concise_msgs.push(Msg::new(
            "user",
            "Keep internal reasoning brief and emit the final response immediately.",
        ));
        let boosted = target_max.saturating_mul(2).clamp(8192, 16384);
        if let Ok(retried) = run_protocol_complete(&concise_msgs, cfg, temperature, boosted).await {
            if !retried.text.trim().is_empty() {
                return Ok(retried);
            }
        }
        if boosted > 8192 {
            if let Ok(retried) = run_protocol_complete(&concise_msgs, cfg, temperature, 8192).await {
                if !retried.text.trim().is_empty() {
                    return Ok(retried);
                }
            }
        }
    }

    Ok(first)
}

pub async fn complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<String> {
    Ok(complete_with_meta(messages, cfg, temperature, max_tokens)
        .await?
        .text)
}

/// Checks whether a JSON response was cut off mid-object/array/string so we can
/// continue generating the missing tail rather than silently amputating items.
pub fn looks_truncated_json(raw: &str) -> bool {
    let cleaned = strip_think_blocks(raw).trim().to_string();
    if cleaned.is_empty() {
        return false;
    }
    let body = if let Some(start) = cleaned.find("```") {
        let after = &cleaned[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        match after.find("```") {
            Some(end) => after[..end].trim(),
            None => after.trim(),
        }
    } else {
        cleaned.as_str()
    };

    let Some(start) = body.find(['{', '[']) else {
        return false;
    };
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for ch in body[start..].chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    in_string || depth > 0
}

pub async fn complete_json(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<Value> {
    let effective_budget = max_tokens.max(6144);
    let mut outcome = complete_with_meta(messages, cfg, temperature, effective_budget).await?;
    let mut combined = strip_think_blocks(&outcome.text).trim().to_string();

    // If the model hit its token limit mid-JSON, continue generating the rest of
    // the JSON instead of letting the repair pass truncate half the list!
    for _pass in 0..2 {
        if !is_length_stop(outcome.finish_reason.as_deref()) && !looks_truncated_json(&combined) {
            break;
        }
        if parse_json(&combined).is_ok() {
            break;
        }
        tracing::info!(
            model = %cfg.model,
            chars = combined.len(),
            "continuing truncated JSON response"
        );
        let mut cont = messages.to_vec();
        cont.push(Msg::new("assistant", combined.clone()));
        cont.push(Msg::new(
            "user",
            "Continue the JSON output IMMEDIATELY from the exact character where you stopped so all remaining items and closing brackets are completed cleanly. Output ONLY the remaining JSON tail without repeating earlier text and without markdown fences.",
        ));
        match complete_with_meta(&cont, cfg, temperature, effective_budget).await {
            Ok(next) if !next.text.trim().is_empty() => {
                let tail = strip_think_blocks(&next.text);
                let deduped = strip_boundary_overlap(&combined, tail.trim_start_matches(['\r', '\n']));
                combined.push_str(&deduped);
                outcome = next;
            }
            _ => break,
        }
    }

    match parse_json(&combined) {
        Ok(value) => Ok(value),
        Err(first_error) => {
            // One deterministic repair pass for malformed JSON syntax from any BYOM provider.
            let repair = vec![
                Msg::new(
                    "system",
                    "You fix malformed JSON syntax. Return ONLY valid, strictly parseable JSON preserving every complete item and field from the input. Escape any inner double quotes inside string values and remove trailing commas. Output nothing except the JSON.",
                ),
                Msg::new(
                    "user",
                    format!(
                        "Fix this invalid JSON (error: {}):\n\n{}",
                        first_error.message,
                        combined.chars().take(16000).collect::<String>()
                    ),
                ),
            ];
            match complete(&repair, cfg, 0.0, effective_budget.max(6144)).await {
                Ok(repaired) => parse_json(&repaired).map_err(|_| first_error),
                Err(_) => Err(first_error),
            }
        }
    }
}

pub fn strip_think_blocks(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(start_rel) = lower[cursor..].find("<think>") {
        let start = cursor + start_rel;
        out.push_str(&input[cursor..start]);
        match lower[start..].find("</think>") {
            Some(end_rel) => cursor = start + end_rel + "</think>".len(),
            None => return out,
        }
    }
    out.push_str(&input[cursor..]);
    out
}

/// Incremental filter that suppresses inline `<think>...</think>` blocks emitted
/// by some OpenAI-compatible reasoning proxies inside `delta.content`.
struct ThinkFilter {
    in_think: bool,
    pending: String,
    saw_think: bool,
}

impl ThinkFilter {
    fn new() -> Self {
        Self {
            in_think: false,
            pending: String::new(),
            saw_think: false,
        }
    }

    fn push(&mut self, chunk: &str, emit: &mut dyn FnMut(&str)) {
        self.pending.push_str(chunk);
        loop {
            if self.in_think {
                let lower = self.pending.to_ascii_lowercase();
                if let Some(pos) = lower.find("</think>") {
                    self.pending.drain(..pos + "</think>".len());
                    self.in_think = false;
                    // Strip leading blank lines directly after </think>
                    let trimmed_len = self.pending.len() - self.pending.trim_start_matches(['\r', '\n']).len();
                    if trimmed_len > 0 {
                        self.pending.drain(..trimmed_len);
                    }
                    continue;
                }
                // Keep at most 8 bytes so a split `</think>` tag can still match.
                if self.pending.len() > 8 {
                    let mut cut = self.pending.len() - 8;
                    while cut > 0 && !self.pending.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    self.pending.drain(..cut);
                }
                break;
            } else {
                let lower = self.pending.to_ascii_lowercase();
                if let Some(pos) = lower.find("<think>") {
                    if pos > 0 {
                        emit(&self.pending[..pos]);
                    }
                    self.pending.drain(..pos + "<think>".len());
                    self.in_think = true;
                    self.saw_think = true;
                    continue;
                }
                // Hold trailing bytes if they could be the start of `<think>`.
                let keep = Self::trailing_tag_prefix_len(&lower, "<think>");
                let emit_len = self.pending.len() - keep;
                if emit_len > 0 {
                    let mut safe = emit_len;
                    while safe > 0 && !self.pending.is_char_boundary(safe) {
                        safe -= 1;
                    }
                    if safe > 0 {
                        emit(&self.pending[..safe]);
                        self.pending.drain(..safe);
                    }
                }
                break;
            }
        }
    }

    fn flush(&mut self, emit: &mut dyn FnMut(&str)) {
        if !self.in_think && !self.pending.is_empty() {
            emit(&self.pending);
        }
        self.pending.clear();
    }

    fn trailing_tag_prefix_len(lower: &str, tag: &str) -> usize {
        let max_check = lower.len().min(tag.len().saturating_sub(1));
        for len in (1..=max_check).rev() {
            if lower.is_char_boundary(lower.len() - len)
                && lower.ends_with(&tag[..len])
            {
                return len;
            }
        }
        0
    }
}

/// Extracts the first balanced `{...}` or `[...]` block, respecting string literals.
fn extract_balanced_json(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let start = bytes.iter().position(|b| *b == b'{' || *b == b'[')?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;

    for i in start..bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(input[start..=i].to_string());
                }
            }
            _ => {}
        }
    }

    let end = bytes
        .iter()
        .rposition(|b| *b == b'}' || *b == b']')
        .unwrap_or(0);
    if end > start {
        Some(input[start..=end].to_string())
    } else {
        None
    }
}

fn sanitize_json_candidate(candidate: &str) -> String {
    let mut out = String::with_capacity(candidate.len());
    let mut in_string = false;
    let mut escaped = false;

    for ch in candidate.chars() {
        if in_string {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => {
                    out.push(ch);
                    escaped = true;
                }
                '"' => {
                    in_string = false;
                    out.push(ch);
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                other => out.push(other),
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
    }

    remove_trailing_commas(&out)
}

fn remove_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn parse_json(text: &str) -> AppResult<Value> {
    let without_think = strip_think_blocks(text).trim().to_string();

    let cleaned = if let Some(start) = without_think.find("```") {
        let after = &without_think[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        match after.find("```") {
            Some(end) => after[..end].trim().to_string(),
            None => after.trim().to_string(),
        }
    } else {
        without_think.clone()
    };

    if let Ok(value) = serde_json::from_str::<Value>(&cleaned) {
        return Ok(value);
    }

    let extracted = extract_balanced_json(&cleaned).unwrap_or_else(|| cleaned.clone());
    if let Ok(value) = serde_json::from_str::<Value>(&extracted) {
        return Ok(value);
    }

    let sanitized = sanitize_json_candidate(&extracted);
    match serde_json::from_str::<Value>(&sanitized) {
        Ok(value) => Ok(value),
        Err(err) => Err(AppError::upstream(format!(
            "Model did not return valid JSON ({}; received: \"{}\")",
            err,
            cleaned.chars().take(80).collect::<String>()
        ))),
    }
}

fn resolve_stream_max_tokens(cfg: &LlmConfig, requested: u32) -> u32 {
    if requested != 8192 {
        return clamp_max_tokens(&cfg.model, requested);
    }
    // Request 32768 by default so full 13-section PRDs (and any internal
    // thinking tokens) finish in a single pass without truncation; models with
    // lower known caps are clamped upfront and stricter upstreams step down.
    clamp_max_tokens(&cfg.model, 32768)
}

fn is_length_stop(reason: Option<&str>) -> bool {
    let Some(r) = reason else {
        return false;
    };
    matches!(
        r.trim().to_ascii_lowercase().as_str(),
        "length" | "max_tokens" | "max_output_tokens" | "model_length" | "token_limit"
    )
}

fn has_clean_markdown_ending(text: &str) -> bool {
    let trimmed = text.trim_end();
    if trimmed.is_empty() {
        return false;
    }
    trimmed.ends_with(['.', '!', '?', '`', '|', ')', ']', '*', '"', '\''])
}

fn has_prd_final_section(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("## 13.")
        || lower.contains("## 13 ")
        || lower.contains("## 13:")
        || lower.contains("## bab 13")
        || lower.contains("## section 13")
        || (lower.contains("## 12.")
            && (lower.contains("## glosarium") || lower.contains("## glossary")))
}

/// Detects structural truncation in streamed Markdown (unclosed fences,
/// mid-row tables like `| **PAY-`, unclosed bold/code spans, dangling headings,
/// or a 13-section PRD that stopped before Section 13).
pub fn looks_truncated_markdown(text: &str) -> bool {
    let trimmed = text.trim_end();
    if trimmed.is_empty() {
        return false;
    }

    let fence_count = trimmed
        .lines()
        .filter(|line| line.trim_start().starts_with("```"))
        .count();
    if fence_count % 2 == 1 {
        return true;
    }

    let last_line = trimmed
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();

    if last_line.starts_with('|') && !last_line.ends_with('|') {
        return true;
    }
    if last_line.matches("**").count() % 2 == 1 {
        return true;
    }
    if last_line.bytes().filter(|&b| b == b'`').count() % 2 == 1 {
        return true;
    }
    if last_line.starts_with('#') {
        return true;
    }
    if trimmed.ends_with([',', ':', '(', '[', '\\', '/'])
        || trimmed.ends_with("-->")
        || (trimmed.ends_with('-') && !trimmed.ends_with("---"))
    {
        return true;
    }

    // A 13-section PRD that didn't reach the final Section 13 is incomplete.
    let is_prd = trimmed.contains("\n## 1.") || trimmed.starts_with("## 1.");
    if is_prd && !has_prd_final_section(trimmed) {
        return true;
    }

    false
}

fn clean_continuation_prefix(chunk: &str) -> &str {
    let trimmed = chunk.trim_start_matches(['\r', '\n']);
    for tag in ["```markdown\n", "```markdown\r\n", "```md\n", "```md\r\n", "```\n", "```\r\n"] {
        if let Some(rest) = trimmed.strip_prefix(tag) {
            return rest;
        }
    }
    chunk
}

/// Strips up to 200 chars of boundary overlap between `existing` and `addition`
/// without allocating intermediate `Vec<char>` buffers.
fn strip_boundary_overlap(existing: &str, addition: &str) -> String {
    let addition = clean_continuation_prefix(addition);
    if existing.is_empty() || addition.is_empty() {
        return addition.to_string();
    }

    if let Some(stripped) = strip_exact_boundary_overlap(existing, addition, 5) {
        return stripped;
    }
    if !existing.ends_with('\n') && addition.starts_with(['\r', '\n']) {
        let trimmed_add = addition.trim_start_matches(['\r', '\n']);
        if let Some(stripped) = strip_exact_boundary_overlap(existing, trimmed_add, 8) {
            return stripped;
        }
    }
    addition.to_string()
}

fn strip_exact_boundary_overlap(existing: &str, addition: &str, min_overlap: usize) -> Option<String> {
    if addition.is_empty() {
        return None;
    }
    let tail_start = existing
        .char_indices()
        .rev()
        .nth(199)
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    let tail = &existing[tail_start..];

    let max_chars = tail.chars().count().min(addition.chars().count());
    let add_bounds: Vec<usize> = addition
        .char_indices()
        .take(max_chars + 1)
        .map(|(idx, _)| idx)
        .collect();
    let tail_bounds: Vec<usize> = tail.char_indices().map(|(idx, _)| idx).collect();
    let tail_total = tail_bounds.len();

    let mut len = max_chars.min(add_bounds.len().saturating_sub(1));
    while len >= min_overlap {
        let add_end = add_bounds.get(len).copied().unwrap_or(addition.len());
        let tail_offset = tail_bounds[tail_total - len];
        if tail[tail_offset..] == addition[..add_end] {
            return Some(addition[add_end..].to_string());
        }
        len -= 1;
    }
    None
}

async fn run_protocol_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    match cfg.protocol {
        Protocol::Anthropic => anthropic_stream(messages, cfg, temperature, max_tokens, sink).await,
        Protocol::Gemini => gemini_stream(messages, cfg, temperature, max_tokens, sink).await,
        Protocol::Openai => openai_stream(messages, cfg, temperature, max_tokens, sink).await,
    }
}

fn is_max_tokens_rejected(err: &AppError) -> bool {
    let lower = err.message.to_ascii_lowercase();
    (lower.contains("400") || lower.contains("422") || lower.contains("invalid"))
        && (lower.contains("max_tokens")
            || lower.contains("max_completion_tokens")
            || lower.contains("maxoutputtokens")
            || lower.contains("token")
            || lower.contains("range")
            || lower.contains("limit")
            || lower.contains("exceed")
            || lower.contains("output")
            || lower.contains("8192")
            || lower.contains("4096"))
}

async fn run_protocol_stream_filtered(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let mut filter = ThinkFilter::new();
    let mut cleaned = String::new();
    let mut wrapped = |delta: &str| {
        filter.push(delta, &mut |clean| {
            cleaned.push_str(clean);
            sink(clean);
        });
    };
    let mut outcome = run_protocol_stream(messages, cfg, temperature, max_tokens, &mut wrapped).await?;
    filter.flush(&mut |clean| {
        cleaned.push_str(clean);
        sink(clean);
    });
    if filter.saw_think {
        outcome.had_reasoning = true;
    }
    outcome.text = cleaned;
    Ok(outcome)
}

async fn run_protocol_stream_with_fallback(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<(StreamOutcome, u32)> {
    let mut current_max = max_tokens;
    loop {
        let mut emitted = false;
        let result = {
            let mut tracked_sink = |delta: &str| {
                if !delta.is_empty() {
                    emitted = true;
                    sink(delta);
                }
            };
            run_protocol_stream_filtered(messages, cfg, temperature, current_max, &mut tracked_sink)
                .await
        };
        match result {
            Ok(outcome) => return Ok((outcome, current_max)),
            Err(err) if !emitted && is_max_tokens_rejected(&err) => {
                let next_cap = [16384u32, 8192, 4096]
                    .into_iter()
                    .find(|&cap| cap < current_max);
                if let Some(cap) = next_cap {
                    tracing::warn!(
                        model = %cfg.model,
                        from = current_max,
                        to = cap,
                        "upstream rejected max_tokens, retrying with lower cap"
                    );
                    current_max = cap;
                    continue;
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Streaming completion across any supported BYOM protocol.
///
/// Falls back to a non-streaming completion when the stream yields no text, and
/// automatically continues when cut off by a token limit or mid-document truncation.
pub async fn stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    auto_continue: bool,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<String> {
    assert_ready(cfg)?;
    tracing::info!(
        provider = %cfg.provider,
        model = %cfg.model,
        base_url = %cfg.base_url,
        "llm stream"
    );

    let initial_max = resolve_stream_max_tokens(cfg, max_tokens);
    let (first, effective_max) =
        run_protocol_stream_with_fallback(messages, cfg, temperature, initial_max, sink).await?;

    let full = first.text;
    if full.trim().is_empty() {
        let mut fallback_msgs = messages.to_vec();
        if first.had_reasoning || is_thinking_capable_model(&cfg.model) {
            fallback_msgs.push(Msg::new(
                "user",
                "Keep internal reasoning brief and write the complete Markdown document directly now.",
            ));
        }
        let fallback_raw = complete(&fallback_msgs, cfg, temperature, effective_max.max(4096)).await?;
        let fallback = strip_think_blocks(&fallback_raw).trim_start_matches(['\r', '\n']).to_string();
        if !fallback.trim().is_empty() {
            sink(&fallback);
            if auto_continue && looks_truncated_markdown(&fallback) {
                return continue_from_prefix(
                    messages,
                    cfg,
                    temperature,
                    effective_max.max(4096),
                    fallback,
                    true,
                    sink,
                )
                .await;
            }
            return Ok(fallback);
        }
        return Err(AppError::upstream(
            "Model mengembalikan respons kosong. Sila cuba lagi atau semak tetapan model AI anda.",
        )
        .with_code("EMPTY_RESPONSE"));
    }

    let needs_continue = auto_continue
        && (is_length_stop(first.finish_reason.as_deref())
            || looks_truncated_markdown(&full)
            || (!first.completed && !has_clean_markdown_ending(&full)));

    if !needs_continue {
        return Ok(full);
    }

    continue_from_prefix(messages, cfg, temperature, effective_max, full, true, sink).await
}

/// Continues an already-started Markdown stream (e.g. a previously saved PRD
/// that stopped early) until complete, streaming only newly appended deltas.
pub async fn continue_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    existing: &str,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<String> {
    assert_ready(cfg)?;
    let effective_max = resolve_stream_max_tokens(cfg, max_tokens);
    continue_from_prefix(
        messages,
        cfg,
        temperature,
        effective_max,
        existing.to_string(),
        false,
        sink,
    )
    .await
}

fn trim_incomplete_tail(text: &str) -> (&str, Option<&str>) {
    let trimmed = text.trim_end();
    let Some(pos) = trimmed.rfind('\n') else {
        return (trimmed, None);
    };
    let last = trimmed[pos + 1..].trim();
    if (last.starts_with('|') && !last.ends_with('|'))
        || last.matches("**").count() % 2 == 1
        || last.bytes().filter(|&b| b == b'`').count() % 2 == 1
        || last.starts_with('#')
    {
        (&trimmed[..pos], Some(last))
    } else {
        (trimmed, None)
    }
}

fn missing_prd_sections_hint(text: &str) -> String {
    let is_prd = text.contains("\n## 1.") || text.starts_with("## 1.");
    if !is_prd {
        return String::new();
    }
    let missing: Vec<String> = (1..=13)
        .filter(|n| !text.contains(&format!("## {n}.")))
        .map(|n| format!("Section {n}"))
        .collect();
    if missing.is_empty() {
        String::new()
    } else {
        format!(" Ensure remaining sections ({}) are completed thoroughly through Section 13.", missing.join(", "))
    }
}

fn completed_prd_sections_summary(text: &str) -> String {
    let done: Vec<String> = (1..=13)
        .filter(|n| text.contains(&format!("## {n}.")))
        .map(|n| format!("## {n}"))
        .collect();
    if done.is_empty() {
        String::new()
    } else {
        format!("[Sections already started above: {}]\n\n", done.join(", "))
    }
}

async fn continue_from_prefix(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    mut effective_max: u32,
    mut full: String,
    preserve_on_error: bool,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<String> {
    let mut needs_continue = true;
    let mut stalled_once = false;
    let mut appended_any = preserve_on_error;
    if is_thinking_capable_model(&cfg.model) && effective_max < 12288 {
        effective_max = clamp_max_tokens(&cfg.model, 12288);
    }

    for pass in 0..8 {
        if !needs_continue {
            break;
        }
        tracing::info!(
            provider = %cfg.provider,
            model = %cfg.model,
            pass = pass + 1,
            chars = full.len(),
            effective_max,
            "auto-continuing truncated stream"
        );

        let missing_hint = missing_prd_sections_hint(&full);
        let use_line_fallback = stalled_once;
        let (context_source, prompt_instruction) = if use_line_fallback {
            let (clean_prefix, broken_tail) = trim_incomplete_tail(&full);
            let last_complete = clean_prefix
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            let note = match broken_tail {
                Some(tail) => format!(
                    "Sambung / Continue IMMEDIATELY writing the remaining PRD cleanly. Keep internal reasoning minimal and emit Markdown directly. Your previous output stopped mid-line at `{tail}` right after `{last_complete}`. Continue starting from the interrupted item and complete all remaining sections concisely through Section 13 without repeating earlier sections and without ```markdown fences.{missing_hint}"
                ),
                None => format!(
                    "Sambung / Continue IMMEDIATELY writing all remaining PRD sections concisely right after `{last_complete}` through Section 13. Keep internal reasoning minimal and emit Markdown directly without repeating earlier sections and without ```markdown fences.{missing_hint}"
                ),
            };
            (clean_prefix.to_string(), note)
        } else {
            (
                full.clone(),
                format!(
                    "Sambung / Continue IMMEDIATELY from the exact last character of your previous response (even if cut off mid-word or mid-table row) without repeating any prior text, headings, or preamble, and without ```markdown fences. Keep internal reasoning brief and complete all remaining sections concisely through Section 13.{missing_hint}"
                ),
            )
        };

        // Keep assistant prefix window compact (~4,500 chars) so reasoning models
        // don't spend their entire output token budget re-analyzing 25,000+ chars!
        let assistant_context = if context_source.chars().count() > 5000 {
            let tail_start = context_source
                .char_indices()
                .rev()
                .nth(4499)
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            format!(
                "{}[...earlier sections omitted...]\n\n{}",
                completed_prd_sections_summary(&context_source),
                &context_source[tail_start..]
            )
        } else {
            context_source
        };

        let mut cont_messages = messages.to_vec();
        cont_messages.push(Msg::new("assistant", assistant_context));
        cont_messages.push(Msg::new("user", prompt_instruction));

        // Buffer only the first ~220 chars of the continuation to strip any
        // fences or boundary overlap, then stream all subsequent deltas live.
        let mut prefix_buf = String::new();
        let mut flushed_prefix = false;
        let full_snapshot = full.clone();
        let mut live_emitted = String::new();

        let step_result = {
            let mut collector = |delta: &str| {
                if flushed_prefix {
                    live_emitted.push_str(delta);
                    sink(delta);
                } else {
                    prefix_buf.push_str(delta);
                    if prefix_buf.chars().count() >= 220 {
                        let addition = strip_boundary_overlap(&full_snapshot, &prefix_buf);
                        if !addition.is_empty() {
                            live_emitted.push_str(&addition);
                            sink(&addition);
                        }
                        flushed_prefix = true;
                    }
                }
            };
            run_protocol_stream_with_fallback(
                &cont_messages,
                cfg,
                temperature,
                effective_max,
                &mut collector,
            )
            .await
        };

        let (next, used_max) = match step_result {
            Ok(pair) => pair,
            Err(err) => {
                if appended_any || !live_emitted.trim().is_empty() {
                    if !live_emitted.is_empty() {
                        full.push_str(&live_emitted);
                    }
                    tracing::warn!(
                        pass = pass + 1,
                        error = %err,
                        chars = full.len(),
                        "continuation pass failed; preserving generated partial document"
                    );
                    break;
                }
                return Err(err);
            }
        };
        effective_max = used_max;

        if !flushed_prefix && !prefix_buf.is_empty() {
            let addition = strip_boundary_overlap(&full_snapshot, &prefix_buf);
            if !addition.is_empty() {
                live_emitted.push_str(&addition);
                sink(&addition);
            }
        }

        if live_emitted.trim().is_empty() && next.text.trim().is_empty() {
            if !stalled_once {
                stalled_once = true;
                if next.had_reasoning && effective_max < 16384 {
                    effective_max = 16384;
                }
                continue;
            }
            // Final non-streaming fallback if SSE stream stalled twice on a reasoning model.
            if let Ok(fallback_raw) = complete(&cont_messages, cfg, temperature, effective_max.max(8192)).await {
                let fallback_tail = strip_think_blocks(&fallback_raw);
                let addition = strip_boundary_overlap(&full_snapshot, fallback_tail.trim_start_matches(['\r', '\n']));
                if !addition.trim().is_empty() {
                    sink(&addition);
                    full.push_str(&addition);
                    appended_any = true;
                    stalled_once = false;
                    needs_continue = looks_truncated_markdown(&full);
                    continue;
                }
            }
            break;
        }
        stalled_once = false;
        appended_any = true;
        full.push_str(&live_emitted);

        needs_continue = is_length_stop(next.finish_reason.as_deref())
            || looks_truncated_markdown(&full)
            || (!next.completed && !has_clean_markdown_ending(&full));
    }

    Ok(full)
}

/// Lightweight connectivity and credential check for BYOM configuration.
pub async fn test_connection(cfg: &LlmConfig) -> AppResult<Value> {
    assert_ready(cfg)?;
    let started = std::time::Instant::now();
    // Reasoning/thinking models (o3/o4/gpt-5/deepseek-reasoner/glm/gemini-2.5/qwen3)
    // can exhaust a tiny 24-token cap on hidden chain-of-thought and return empty text.
    let budget = if is_thinking_capable_model(&cfg.model) {
        512
    } else {
        64
    };
    let raw = complete(
        &[Msg::new("user", "Reply with exactly: OK")],
        cfg,
        0.0,
        budget,
    )
    .await?;
    let reply = strip_think_blocks(&raw);
    Ok(json!({
        "ok": true,
        "provider": cfg.provider,
        "model": cfg.model,
        "protocol": cfg.protocol.as_str(),
        "latencyMs": started.elapsed().as_millis() as u64,
        "reply": reply.trim().chars().take(80).collect::<String>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_inside_prose_and_fences() {
        let raw = "Here you go:\n```json\n{\"a\": 1}\n```\nThanks!";
        assert_eq!(parse_json(raw).unwrap()["a"], 1);
    }

    #[test]
    fn strips_think_blocks_before_parsing() {
        let raw = "<think>reasoning</think>{\"ok\": true}";
        assert_eq!(parse_json(raw).unwrap()["ok"], true);
    }

    #[test]
    fn repairs_trailing_commas_and_unescaped_newlines() {
        let raw = "{\"text\": \"line1\nline2\", \"items\": [1, 2,],}";
        let parsed = parse_json(raw).unwrap();
        assert_eq!(parsed["items"].as_array().unwrap().len(), 2);
        assert!(parsed["text"].as_str().unwrap().contains("line1"));
    }

    #[test]
    fn extracts_balanced_json_from_surrounding_text() {
        let raw = "prefix {\"a\": {\"b\": 2}} suffix";
        assert_eq!(parse_json(raw).unwrap()["a"]["b"], 2);
    }

    #[test]
    fn rejects_non_json_with_upstream_status() {
        let error = parse_json("totally not json").unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_GATEWAY);
    }

    #[test]
    fn detects_openai_reasoning_models() {
        assert!(is_openai_reasoning_model("o3-mini"));
        assert!(is_openai_reasoning_model("o4"));
        assert!(!is_openai_reasoning_model("gpt-4.1"));
        assert!(!is_openai_reasoning_model("o1x"));
    }

    #[test]
    fn resolves_byom_config_with_prd_model() {
        let byom = Some(ByomConfig {
            use_server_default: false,
            provider: Some("anthropic".into()),
            protocol: None,
            base_url: None,
            api_key: Some("sk-ant".into()),
            model: Some("claude-main".into()),
            prd_model: Some("claude-prd".into()),
            requires_key: None,
        });
        let defaults = LlmDefaults {
            provider: "openai".into(),
            protocol: Protocol::Openai,
            base_url: "https://api.openai.com/v1".into(),
            api_key: String::new(),
            model: "gpt-4.1".into(),
            prd_model: "gpt-4.1".into(),
            configured: false,
        };
        let main = resolve_llm_config(&byom, &defaults, false);
        assert_eq!(main.provider, "anthropic");
        assert_eq!(main.protocol, Protocol::Anthropic);
        assert_eq!(main.base_url, "https://api.anthropic.com/v1");
        assert_eq!(main.model, "claude-main");
        assert!(main.requires_key);

        let prd = resolve_llm_config(&byom, &defaults, true);
        assert_eq!(prd.model, "claude-prd");
    }

    #[test]
    fn requires_api_key_only_when_preset_needs_one() {
        let mut cfg = LlmConfig {
            source: "byom",
            provider: "ollama".into(),
            protocol: Protocol::Openai,
            base_url: "http://localhost:11434/v1".into(),
            api_key: String::new(),
            requires_key: false,
            model: "llama3.2".into(),
        };
        assert!(assert_ready(&cfg).is_ok());
        cfg.requires_key = true;
        assert_eq!(
            assert_ready(&cfg).unwrap_err().status,
            axum::http::StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn strips_boundary_overlap_between_continuations() {
        let existing = "The quick brown fox jumps over the lazy dog and keeps running";
        let addition = "dog and keeps running far away";
        assert_eq!(strip_boundary_overlap(existing, addition), " far away");
    }

    #[test]
    fn keeps_text_without_overlap_intact() {
        assert_eq!(strip_boundary_overlap("abc", "xyz"), "xyz");
    }

    #[test]
    fn detects_truncated_markdown_and_length_reasons() {
        assert!(is_length_stop(Some("length")));
        assert!(is_length_stop(Some("max_tokens")));
        assert!(is_length_stop(Some("MAX_OUTPUT_TOKENS")));
        assert!(!is_length_stop(Some("stop")));

        // Exact mid-table cutoff pattern from truncated PRD streams
        assert!(looks_truncated_markdown(
            "# PRD\n\n## 6. Keperluan\n| **PAY-7** | Batal | **Penting** |\n| **PAY-"
        ));
        // Short 8-char overlap at mid-table boundary
        assert_eq!(
            strip_boundary_overlap("| **PAY-7** | Ok |\n| **PAY-", "| **PAY-8** | Baru |"),
            "8** | Baru |"
        );
        let (clean, broken) = trim_incomplete_tail("## 6. Test\n| **PAY-7** | Ok |\n| **PAY-");
        assert!(clean.ends_with("| **PAY-7** | Ok |"));
        assert_eq!(broken, Some("| **PAY-"));
        // Unclosed mermaid fence
        assert!(looks_truncated_markdown("## 1. Overview\n```mermaid\nflowchart LR\n  A --> B"));
        // Complete PRD ending cleanly
        assert!(!looks_truncated_markdown(
            "# PRD\n\n## 1. Overview\nDone.\n\n## 13. Glossary\n- **Term :** def."
        ));
    }

    #[test]
    fn normalizes_base_urls_keys_and_stream_token_caps() {
        assert_eq!(
            normalize_base_url("https://ai.sumopod.com/v1/chat/completions/", Protocol::Openai),
            "https://ai.sumopod.com/v1"
        );
        assert_eq!(
            normalize_base_url("ai.sumopod.com/v1", Protocol::Openai),
            "https://ai.sumopod.com/v1"
        );
        assert_eq!(
            normalize_base_url("localhost:11434/v1/", Protocol::Openai),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_base_url("https://api.anthropic.com/v1/messages", Protocol::Anthropic),
            "https://api.anthropic.com/v1"
        );
        assert_eq!(normalize_api_key("  Bearer sk-test-123 \n"), "sk-test-123");
        assert!(should_retry_with_v1("https://ai.sumopod.com"));
        assert!(!should_retry_with_v1("https://ai.sumopod.com/v1"));
        assert_eq!(clean_gemini_model_id("models/gemini-2.5-flash"), "gemini-2.5-flash");
        assert!(is_openai_reasoning_model("gpt-5-mini"));

        let custom_cfg = LlmConfig {
            source: "byom",
            provider: "custom".into(),
            protocol: Protocol::Openai,
            base_url: "https://ai.sumopod.com/v1".into(),
            api_key: "sk-test".into(),
            requires_key: false,
            model: "qwen4-max".into(),
        };
        assert_eq!(resolve_stream_max_tokens(&custom_cfg, 8192), 32768);
    }

    #[test]
    fn detects_truncated_json_and_thinking_models() {
        assert!(is_thinking_capable_model("deepseek-flash"));
        assert!(is_thinking_capable_model("deepseek-reasoner"));
        assert!(is_thinking_capable_model("qwen3-235b"));
        assert!(!is_thinking_capable_model("gpt-4o-mini"));

        // Cut off mid-question like the real `deepseek-flash` truncation bug
        assert!(looks_truncated_json(
            "{\"questions\":[{\"id\":\"q1\",\"rationale\":\"Menentukan jadual, hubungan, med"
        ));
        assert!(looks_truncated_json("{\"features\":[{\"name\":\"A\"}"));
        assert!(!looks_truncated_json("{\"questions\":[{\"id\":\"q1\"}]}"));

        // PRD cut off after Section 12 before Section 13 is detected as incomplete
        assert!(looks_truncated_markdown(
            "# PRD\n\n## 1. Overview\nText.\n\n## 12. Open Questions\n- TBD item."
        ));
        // Alternative Section 13 heading formats are recognized as complete
        assert!(!looks_truncated_markdown(
            "# PRD\n\n## 1. Overview\nText.\n\n## 13: Glosarium\n- **API**: Antaramuka."
        ));
    }

    #[test]
    fn think_filter_strips_split_think_tags_and_validates_urls() {
        let mut filter = ThinkFilter::new();
        let mut out = String::new();
        for chunk in ["<thi", "nk>hidden reasoning</th", "ink>\n\n# PRD\nHello"] {
            filter.push(chunk, &mut |clean| out.push_str(clean));
        }
        filter.flush(&mut |clean| out.push_str(clean));
        assert!(filter.saw_think);
        assert_eq!(out, "# PRD\nHello");

        let bad_url = LlmConfig {
            source: "byom",
            provider: "custom".into(),
            protocol: Protocol::Openai,
            base_url: "not a valid url".into(),
            api_key: String::new(),
            requires_key: false,
            model: "test-model".into(),
        };
        assert_eq!(assert_ready(&bad_url).unwrap_err().code, Some("INVALID_BASE_URL"));

        let msgs = [Msg::new("user", "hi")];
        let o3 = LlmConfig {
            source: "byom",
            provider: "openai".into(),
            protocol: Protocol::Openai,
            base_url: "https://api.openai.com/v1".into(),
            api_key: "sk-x".into(),
            requires_key: true,
            model: "o3-mini".into(),
        };
        let p_true = openai_payload_with_mode(&msgs, &o3, 0.2, 512, false, true);
        assert!(p_true.get("max_completion_tokens").is_some());
        assert!(p_true.get("max_tokens").is_none());
        // Flipping to false must emit `max_tokens` even for `o3-mini` (e.g. proxy fallback)
        let p_false = openai_payload_with_mode(&msgs, &o3, 0.2, 512, false, false);
        assert!(p_false.get("max_tokens").is_some());
        assert!(p_false.get("max_completion_tokens").is_none());
    }

    #[test]
    fn handles_prefixed_reasoning_models_adaptive_retries_and_model_caps() {
        assert!(is_openai_reasoning_model("openai/o3-mini"));
        assert!(is_openai_reasoning_model("openai/o4-mini"));
        assert!(is_openai_reasoning_model("openai/gpt-5"));
        assert!(is_thinking_capable_model("grok-3-mini"));
        assert!(is_thinking_capable_model("claude-haiku-4-5"));

        // Adaptive OpenAI mode: drops temperature, switches token key, merges system role
        let initial = OpenAiRequestMode::for_model("gpt-4o");
        assert!(!initial.use_completion_tokens && initial.include_temperature);
        let err_temp = AppError::upstream("LLM error (400): Unsupported value: 'temperature' does not support 0.4");
        let after_temp = adapt_openai_mode(&err_temp, initial).unwrap();
        assert!(!after_temp.include_temperature);
        assert!(!after_temp.use_completion_tokens);

        let err_tokens = AppError::upstream("LLM error (400): Unsupported parameter: 'max_tokens' is not supported, use 'max_completion_tokens'");
        let after_tokens = adapt_openai_mode(&err_tokens, after_temp).unwrap();
        assert!(after_tokens.use_completion_tokens);

        let err_sys = AppError::upstream("LLM error (400): Unsupported value: 'messages[0].role' does not support 'system'");
        let after_sys = adapt_openai_mode(&err_sys, after_tokens).unwrap();
        assert!(after_sys.merge_system_into_user);

        // split_system_messages coalesces consecutive same-role messages
        let (sys, chat) = split_system_messages(&[
            Msg::new("system", "sys"),
            Msg::new("user", "u1"),
            Msg::new("user", "u2"),
            Msg::new("assistant", "   "),
            Msg::new("assistant", "a1"),
        ]);
        assert_eq!(sys, "sys");
        assert_eq!(chat.len(), 2);
        assert_eq!(chat[0].role, "user");
        assert_eq!(chat[0].content, "u1\n\nu2");
        assert_eq!(chat[1].role, "assistant");

        // Model-specific token ceilings
        let mk_cfg = |protocol, model: &str| LlmConfig {
            source: "byom",
            provider: "test".into(),
            protocol,
            base_url: "https://example.com/v1".into(),
            api_key: "sk-test".into(),
            requires_key: true,
            model: model.into(),
        };
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Gemini, "gemini-2.5-pro"), 8192), 32768);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Gemini, "gemini-2.0-flash"), 8192), 8192);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Anthropic, "claude-3-5-haiku-latest"), 8192), 8192);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Anthropic, "claude-sonnet-4-5"), 8192), 32768);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Openai, "gpt-4o"), 8192), 16384);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Openai, "deepseek-chat"), 8192), 8192);
        assert_eq!(resolve_stream_max_tokens(&mk_cfg(Protocol::Openai, "deepseek-reasoner"), 8192), 32768);
        assert_eq!(
            strip_boundary_overlap("| **PAY-7** | Ok |\n| **PAY-", "\n| **PAY-8** | Baru |"),
            "8** | Baru |"
        );

        // extract_text_value skips thinking array parts
        let parts = json!([
            {"type": "thinking", "text": "secret thought"},
            {"type": "text", "text": "visible answer"}
        ]);
        assert_eq!(extract_text_value(&parts), "visible answer");
    }
}
