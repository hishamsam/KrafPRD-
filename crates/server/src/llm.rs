use std::sync::OnceLock;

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
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(600))
            .connect_timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("failed to build HTTP client")
    })
}

fn trim_trailing_slashes(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}

/* ------------------------------- resolution ------------------------------ */

/// Non-secret model metadata for server-side state/logging.
pub fn sanitize_active_model(byom: &Option<ByomConfig>) -> Option<Value> {
    let byom = byom.as_ref()?;
    if byom.use_server_default {
        return None;
    }
    let preset = get_provider_preset(byom.provider.as_deref().unwrap_or("openai"));
    let protocol = byom
        .protocol
        .clone()
        .unwrap_or_else(|| preset.protocol.as_str().to_string());
    let base_url = trim_trailing_slashes(
        byom.base_url
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(preset.base_url),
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
        "protocol": protocol,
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
            base_url: trim_trailing_slashes(&defaults.base_url),
            api_key: defaults.api_key.clone(),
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
            .unwrap_or_else(|| preset.protocol.as_str()),
    );
    let base_url = trim_trailing_slashes(
        byom.base_url
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(preset.base_url),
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
        api_key: byom.api_key.clone().unwrap_or_default().trim().to_string(),
        requires_key: byom.requires_key.unwrap_or(preset.requires_key),
        model: selected,
    }
}

pub fn assert_ready(cfg: &LlmConfig) -> AppResult<()> {
    if cfg.base_url.is_empty() {
        return Err(AppError::bad_request("Base URL model belum ditetapkan.")
            .with_code("MISSING_BASE_URL"));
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
    Ok(())
}

/* -------------------------------- helpers -------------------------------- */

fn is_openai_reasoning_model(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    ["o1", "o3", "o4"].iter().any(|prefix| {
        lower
            .strip_prefix(prefix)
            .map(|rest| rest.is_empty() || rest.starts_with('-'))
            .unwrap_or(false)
    })
}

fn split_system_messages(messages: &[Msg]) -> (String, Vec<Msg>) {
    let mut system_parts = Vec::new();
    let mut rest = Vec::new();
    for m in messages {
        if m.role == "system" {
            system_parts.push(m.content.clone());
        } else {
            rest.push(Msg {
                role: if m.role == "assistant" {
                    "assistant".into()
                } else {
                    "user".into()
                },
                content: m.content.clone(),
            });
        }
    }
    (system_parts.join("\n\n"), rest)
}

fn extract_text_value(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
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
            .or_else(|| parsed.get("message").and_then(Value::as_str))
        {
            return message.chars().take(400).collect();
        }
    }
    text.chars().take(400).collect()
}

async fn upstream_error(prefix: &str, response: reqwest::Response) -> AppError {
    let status = response.status().as_u16();
    let detail = read_error_body(response).await;
    let app_status = if status == 401 {
        axum::http::StatusCode::UNAUTHORIZED
    } else {
        axum::http::StatusCode::BAD_GATEWAY
    };
    AppError::new(app_status, format!("{prefix} ({status}): {detail}"))
}

/// Reads a byte stream line by line, flushing the trailing unterminated line.
async fn read_stream_lines<F>(response: reqwest::Response, mut on_line: F) -> AppResult<()>
where
    F: FnMut(&str) -> AppResult<()>,
{
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        buffer.extend_from_slice(&chunk);
        while let Some(idx) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=idx).collect();
            let line = String::from_utf8_lossy(&line);
            on_line(line.trim_end_matches(['\r', '\n']))?;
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
            reqwest::header::HeaderValue::from_static("https://github.com/speckraf/speckraf"),
        );
        headers.insert(
            reqwest::header::HeaderName::from_static("x-title"),
            reqwest::header::HeaderValue::from_static("SpecKraf"),
        );
    }
    headers
}

fn openai_payload(messages: &[Msg], cfg: &LlmConfig, temperature: f32, max_tokens: u32, stream: bool) -> Value {
    let mut payload = json!({
        "model": cfg.model,
        "messages": messages.iter().map(|m| json!({"role": m.role, "content": m.content})).collect::<Vec<_>>(),
        "stream": stream,
    });
    if is_openai_reasoning_model(&cfg.model) {
        payload["max_completion_tokens"] = json!(max_tokens);
    } else {
        payload["temperature"] = json!(temperature);
        payload["max_tokens"] = json!(max_tokens);
    }
    payload
}

async fn openai_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<String> {
    let response = http_client()
        .post(format!("{}/chat/completions", cfg.base_url))
        .headers(openai_headers(cfg))
        .json(&openai_payload(messages, cfg, temperature, max_tokens, false))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("LLM error", response).await);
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
    Ok(extract_openai_choice_text(
        data.pointer("/choices/0").unwrap_or(&Value::Null),
    ))
}

async fn openai_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let response = http_client()
        .post(format!("{}/chat/completions", cfg.base_url))
        .headers(openai_headers(cfg))
        .json(&openai_payload(messages, cfg, temperature, max_tokens, true))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("LLM error", response).await);
    }

    // Some [OI]-compatible proxies ignore `stream: true` and answer with one JSON body.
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
        if !text.is_empty() {
            sink(&text);
        }
        let finish = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .unwrap_or("stop")
            .to_string();
        return Ok(StreamOutcome {
            completed: finish != "length",
            text,
            finish_reason: Some(finish),
        });
    }

    let mut full = String::new();
    let mut saw_sse_data = false;
    let mut saw_done = false;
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
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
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
            if !text.is_empty() {
                sink(&text);
                let finish = choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .unwrap_or("stop")
                    .to_string();
                return Ok(StreamOutcome {
                    completed: finish != "length",
                    text,
                    finish_reason: Some(finish),
                });
            }
        }
    }

    let completed = saw_done
        || finish_reason
            .as_deref()
            .map(|r| r != "length")
            .unwrap_or(false);
    Ok(StreamOutcome {
        text: full,
        finish_reason,
        completed,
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
) -> AppResult<String> {
    let response = http_client()
        .post(format!("{}/messages", cfg.base_url))
        .header("Content-Type", "application/json")
        .header("x-api-key", &cfg.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&anthropic_body(messages, cfg, temperature, max_tokens, false))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Anthropic error", response).await);
    }

    let data: Value = response.json().await?;
    Ok(data
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default())
}

async fn anthropic_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let response = http_client()
        .post(format!("{}/messages", cfg.base_url))
        .header("Content-Type", "application/json")
        .header("x-api-key", &cfg.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&anthropic_body(messages, cfg, temperature, max_tokens, true))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Anthropic error", response).await);
    }

    let mut full = String::new();
    let mut stop_reason: Option<String> = None;
    let mut saw_stop = false;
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
            Some("content_block_delta") => {
                if event.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") {
                    if let Some(text) = event.pointer("/delta/text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            full.push_str(text);
                            sink(text);
                        }
                    }
                }
            }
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

async fn gemini_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<String> {
    let url = format!(
        "{}/models/{}:generateContent",
        cfg.base_url,
        urlencoding(&cfg.model)
    );
    let response = http_client()
        .post(url)
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", &cfg.api_key)
        .json(&gemini_body(messages, temperature, max_tokens))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Gemini error", response).await);
    }

    let data: Value = response.json().await?;
    Ok(data
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default())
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
        urlencoding(&cfg.model)
    );
    let response = http_client()
        .post(url)
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", &cfg.api_key)
        .json(&gemini_body(messages, temperature, max_tokens))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(upstream_error("Gemini error", response).await);
    }

    let mut full = String::new();
    let mut finish_reason: Option<String> = None;
    let mut stream_error: Option<AppError> = None;

    read_stream_lines(response, |line| {
        let trimmed = line.trim();
        let Some(payload) = trimmed.strip_prefix("data:") else {
            return Ok(());
        };
        let payload = payload.trim();
        if payload.is_empty() {
            return Ok(());
        }
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            return Ok(());
        };
        if let Some(error) = chunk.get("error") {
            let detail = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Gemini stream error");
            stream_error = Some(AppError::upstream(detail.to_string()));
            return Ok(());
        }
        let candidate = chunk.pointer("/candidates/0").unwrap_or(&Value::Null);
        if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
            finish_reason = Some(reason.to_string());
        }
        let text = candidate
            .pointer("/content/parts")
            .and_then(Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        if !text.is_empty() {
            full.push_str(&text);
            sink(&text);
        }
        Ok(())
    })
    .await?;

    if let Some(error) = stream_error {
        return Err(error);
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

pub async fn complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<String> {
    assert_ready(cfg)?;
    tracing::info!(
        provider = %cfg.provider,
        model = %cfg.model,
        base_url = %cfg.base_url,
        "llm complete"
    );
    match cfg.protocol {
        Protocol::Anthropic => anthropic_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Gemini => gemini_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Openai => openai_complete(messages, cfg, temperature, max_tokens).await,
    }
}

pub async fn complete_json(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<Value> {
    let text = complete(messages, cfg, temperature, max_tokens).await?;
    match parse_json(&text) {
        Ok(value) => Ok(value),
        Err(first_error) => {
            // One deterministic repair pass for malformed JSON from any BYOM provider.
            let repair = vec![
                Msg::new(
                    "system",
                    "You fix malformed JSON. Return ONLY valid, strictly parseable JSON matching the original intent. Escape any inner double quotes inside string values and remove trailing commas. Output nothing except the JSON.",
                ),
                Msg::new(
                    "user",
                    format!(
                        "Fix this invalid JSON (error: {}):\n\n{}",
                        first_error.message,
                        text.chars().take(12000).collect::<String>()
                    ),
                ),
            ];
            match complete(&repair, cfg, 0.0, max_tokens.max(4096)).await {
                Ok(repaired) => parse_json(&repaired).map_err(|_| first_error),
                Err(_) => Err(first_error),
            }
        }
    }
}

fn strip_think_blocks(input: &str) -> String {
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
        return requested;
    }
    if matches!(cfg.protocol, Protocol::Gemini | Protocol::Anthropic) {
        return 16384;
    }
    let model = cfg.model.to_ascii_lowercase();
    let big = ["gpt-4.1", "gpt-4o", "o1", "o3", "o4", "deepseek-reasoner"]
        .iter()
        .any(|prefix| model.starts_with(prefix));
    if big {
        16384
    } else {
        requested
    }
}

fn strip_boundary_overlap(existing: &str, addition: &str) -> String {
    if existing.is_empty() || addition.is_empty() {
        return addition.to_string();
    }
    let tail: String = existing
        .chars()
        .rev()
        .take(200)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    let max_check = tail.chars().count().min(addition.chars().count());
    let addition_chars: Vec<char> = addition.chars().collect();
    let tail_chars: Vec<char> = tail.chars().collect();

    let mut len = max_check;
    while len >= 12 {
        let head: String = addition_chars.iter().take(len).collect();
        let tail_suffix: String = tail_chars
            .iter()
            .skip(tail_chars.len().saturating_sub(len))
            .collect();
        if tail_suffix == head {
            return addition_chars.iter().skip(len).collect();
        }
        len -= 1;
    }
    addition.to_string()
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

/// Streaming completion across any supported BYOM protocol.
///
/// Falls back to a non-streaming completion when the stream yields no text, and
/// optionally continues automatically when the model is cut off by a token limit.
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

    let effective_max = resolve_stream_max_tokens(cfg, max_tokens);
    let first =
        run_protocol_stream(messages, cfg, temperature, effective_max, sink).await?;

    let mut full = first.text;
    if full.trim().is_empty() {
        let fallback = complete(messages, cfg, temperature, effective_max).await?;
        if !fallback.trim().is_empty() {
            sink(&fallback);
            return Ok(fallback);
        }
        return Err(AppError::upstream(
            "Model mengembalikan respons kosong. Sila cuba lagi atau semak tetapan model AI anda.",
        )
        .with_code("EMPTY_RESPONSE"));
    }

    let mut needs_continue = auto_continue && (first.finish_reason.as_deref() == Some("length") || !first.completed);

    for _ in 0..3 {
        if !needs_continue {
            break;
        }

        let assistant_context = if full.chars().count() > 20000 {
            let tail: String = full
                .chars()
                .rev()
                .take(16000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            format!("[...earlier sections omitted...]\n\n{tail}")
        } else {
            full.clone()
        };

        let mut cont_messages = messages.to_vec();
        cont_messages.push(Msg::new("assistant", assistant_context));
        cont_messages.push(Msg::new(
            "user",
            "Sambung / Continue IMMEDIATELY from the exact last character of your previous response without repeating any prior text, headings, or preamble, and without ```markdown fences. Complete all remaining sections cleanly.",
        ));

        let mut collected = String::new();
        let next = {
            let mut collector = |delta: &str| {
                collected.push_str(delta);
            };
            run_protocol_stream(
                &cont_messages,
                cfg,
                temperature,
                effective_max,
                &mut collector,
            )
            .await?
        };

        let addition = strip_boundary_overlap(&full, &next.text);
        if !addition.is_empty() {
            full.push_str(&addition);
            sink(&addition);
        }

        if next.text.trim().is_empty() {
            break;
        }
        needs_continue = next.finish_reason.as_deref() == Some("length") || !next.completed;
    }

    Ok(full)
}

/// Lightweight connectivity and credential check for BYOM configuration.
pub async fn test_connection(cfg: &LlmConfig) -> AppResult<Value> {
    assert_ready(cfg)?;
    let started = std::time::Instant::now();
    let reply = complete(
        &[Msg::new("user", "Reply with exactly: OK")],
        cfg,
        0.0,
        24,
    )
    .await?;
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
}
