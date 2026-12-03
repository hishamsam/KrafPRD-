use futures_util::StreamExt;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::providers::Protocol;

use super::{anthropic, gemini, openai, CompletionOutcome, LlmConfig, Msg, StreamOutcome};

pub(super) fn extract_json_error(data: &Value, prefix: &str) -> Option<AppError> {
    let error = data.get("error")?;
    let detail = error
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string());
    Some(AppError::upstream(format!(
        "{prefix}: {}",
        detail.chars().take(400).collect::<String>()
    )))
}

pub(super) fn is_html_response(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_ascii_lowercase().contains("text/html"))
        .unwrap_or(false)
}

pub(super) fn is_json_response(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("application/json"))
        .unwrap_or(false)
}

pub(super) fn extract_text_value(value: &Value) -> String {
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

pub(super) fn extract_openai_choice_text(choice: &Value) -> String {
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

pub(super) async fn read_error_body(response: reqwest::Response) -> String {
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();
    let text = response.text().await.unwrap_or_default();
    // An HTML body means the request never reached the model API (gateway
    // outage or wrong Base URL); dumping its markup into the error is noise.
    if content_type.contains("text/html")
        || text.trim_start()
            .get(..9)
            .is_some_and(|head| head.eq_ignore_ascii_case("<!doctype"))
        || text.trim_start().to_ascii_lowercase().starts_with("<html")
    {
        return "Upstream returned an HTML error page instead of an API response (gateway outage or wrong API Base URL).".to_string();
    }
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

pub(super) async fn upstream_error(prefix: &str, response: reqwest::Response) -> AppError {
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
        502 | 503 | 504 => AppError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            format!("{prefix} ({status}): {detail} — Gangguan gateway sementara. / Temporary gateway failure."),
        )
        .with_code("LLM_TRANSIENT"),
        _ => AppError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            format!("{prefix} ({status}): {detail}"),
        ),
    }
}

/// Reads a byte stream line by line using a cursor so each chunk compacts at most once.
pub(super) async fn read_stream_lines<F>(response: reqwest::Response, mut on_line: F) -> AppResult<()>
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



pub(super) async fn run_protocol_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    match cfg.protocol {
        Protocol::Anthropic => anthropic::anthropic_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Gemini => gemini::gemini_complete(messages, cfg, temperature, max_tokens).await,
        Protocol::Openai => openai::openai_complete(messages, cfg, temperature, max_tokens).await,
    }
}

pub(super) async fn run_protocol_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    match cfg.protocol {
        Protocol::Anthropic => anthropic::anthropic_stream(messages, cfg, temperature, max_tokens, sink).await,
        Protocol::Gemini => gemini::gemini_stream(messages, cfg, temperature, max_tokens, sink).await,
        Protocol::Openai => openai::openai_stream(messages, cfg, temperature, max_tokens, sink).await,
    }
}
