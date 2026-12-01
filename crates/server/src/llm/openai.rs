use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

use super::config::{
    http_client, is_openai_reasoning_model, should_retry_with_v1, split_system_messages,
    v1_fallback_hosts,
};
use super::protocols::{
    extract_json_error, extract_openai_choice_text, is_html_response, is_json_response,
    read_stream_lines, upstream_error,
};
use super::stream::is_length_stop;
use super::{CompletionOutcome, LlmConfig, Msg, StreamOutcome};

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
pub(super) struct OpenAiRequestMode {
    pub(super) use_completion_tokens: bool,
    pub(super) include_temperature: bool,
    pub(super) merge_system_into_user: bool,
}

impl OpenAiRequestMode {
    pub(super) fn for_model(model: &str) -> Self {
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
pub(super) fn openai_payload_with_mode(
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

pub(super) fn adapt_openai_mode(err: &AppError, current: OpenAiRequestMode) -> Option<OpenAiRequestMode> {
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

pub(super) fn choice_has_reasoning(choice: &Value) -> bool {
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

pub(super) fn parse_openai_json_outcome(data: &Value) -> AppResult<CompletionOutcome> {
    if let Some(err) = extract_json_error(data, "LLM error") {
        return Err(err);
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

pub(super) async fn openai_complete(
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
    parse_openai_json_outcome(&data)
}

pub(super) async fn openai_stream(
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
    if is_json_response(&response) {
        let data: Value = response.json().await?;
        let outcome = parse_openai_json_outcome(&data)?;
        if !outcome.text.is_empty() {
            sink(&outcome.text);
        }
        let finish = outcome.finish_reason.unwrap_or_else(|| "stop".to_string());
        return Ok(StreamOutcome {
            completed: !is_length_stop(Some(&finish)),
            text: outcome.text,
            finish_reason: Some(finish),
            had_reasoning: outcome.had_reasoning,
        });
    }

    let mut full = String::new();
    let mut saw_sse_data = false;
    let mut saw_done = false;
    let mut saw_reasoning = false;
    let mut finish_reason: Option<String> = None;
    let mut raw_lines: Vec<String> = Vec::new();
    let mut stream_error: Option<AppError> = None;

    let stream_res = read_stream_lines(response, |line| {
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
    .await;

    if let Err(err) = stream_res {
        if !full.trim().is_empty() {
            tracing::warn!(error = %err, chars = full.len(), "OpenAI stream interrupted mid-response; preserving partial text");
            return Ok(StreamOutcome {
                text: full,
                finish_reason: None,
                completed: false,
                had_reasoning: saw_reasoning,
            });
        }
        return Err(err);
    }

    if let Some(error) = stream_error {
        if !full.trim().is_empty() {
            tracing::warn!(error = %error.message, chars = full.len(), "OpenAI stream emitted mid-response error; preserving partial text");
            return Ok(StreamOutcome {
                text: full,
                finish_reason: None,
                completed: false,
                had_reasoning: saw_reasoning,
            });
        }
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
        Some(r) => {
            let lower = r.trim().to_ascii_lowercase();
            !is_length_stop(Some(r))
                && !matches!(lower.as_str(), "content_filter" | "error" | "abort" | "cancelled")
                && !full.trim().is_empty()
        }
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

