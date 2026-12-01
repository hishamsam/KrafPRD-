use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

use super::config::{http_client, split_system_messages};
use super::protocols::{
    extract_json_error, is_html_response, is_json_response, read_stream_lines, upstream_error,
};
use super::stream::is_length_stop;
use super::{CompletionOutcome, LlmConfig, Msg, StreamOutcome};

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

fn normalize_anthropic_stop_reason(reason: Option<String>) -> Option<String> {
    reason.map(|r| {
        if r == "max_tokens" {
            "length".to_string()
        } else {
            r
        }
    })
}

fn anthropic_request(cfg: &LlmConfig, body: &Value) -> reqwest::RequestBuilder {
    let mut req = http_client()
        .post(format!("{}/messages", cfg.base_url))
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01");
    if !cfg.api_key.is_empty() {
        req = req.header("x-api-key", &cfg.api_key);
    }
    req.json(body)
}

pub(super) fn parse_anthropic_json_outcome(data: &Value) -> AppResult<CompletionOutcome> {
    if let Some(err) = extract_json_error(data, "Anthropic error") {
        return Err(err);
    }
    let stop_reason = normalize_anthropic_stop_reason(
        data.get("stop_reason")
            .and_then(Value::as_str)
            .map(str::to_string),
    );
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

pub(super) async fn anthropic_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    let body = anthropic_body(messages, cfg, temperature, max_tokens, false);
    let response = anthropic_request(cfg, &body).send().await?;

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
    parse_anthropic_json_outcome(&data)
}

pub(super) async fn anthropic_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let body = anthropic_body(messages, cfg, temperature, max_tokens, true);
    let response = anthropic_request(cfg, &body).send().await?;

    if !response.status().is_success() {
        return Err(upstream_error("Anthropic error", response).await);
    }
    if is_html_response(&response) {
        return Err(AppError::upstream(format!(
            "Endpoint {} returned an HTML page instead of an Anthropic SSE stream. Check your API Base URL.",
            cfg.base_url
        )));
    }

    if is_json_response(&response) {
        let data: Value = response.json().await?;
        let outcome = parse_anthropic_json_outcome(&data)?;
        if !outcome.text.is_empty() {
            sink(&outcome.text);
        }
        return Ok(StreamOutcome {
            completed: !is_length_stop(outcome.finish_reason.as_deref()),
            text: outcome.text,
            finish_reason: outcome.finish_reason,
            had_reasoning: outcome.had_reasoning,
        });
    }

    let mut full = String::new();
    let mut stop_reason: Option<String> = None;
    let mut saw_stop = false;
    let mut saw_reasoning = false;
    let mut stream_error: Option<AppError> = None;

    let stream_res = read_stream_lines(response, |line| {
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
    .await;

    if let Err(err) = stream_res {
        if !full.trim().is_empty() {
            tracing::warn!(error = %err, chars = full.len(), "Anthropic stream interrupted mid-response; preserving partial text");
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
            tracing::warn!(error = %error.message, chars = full.len(), "Anthropic stream emitted mid-response error; preserving partial text");
            return Ok(StreamOutcome {
                text: full,
                finish_reason: None,
                completed: false,
                had_reasoning: saw_reasoning,
            });
        }
        return Err(error);
    }

    let completed = !full.trim().is_empty()
        && ((saw_stop && stop_reason.as_deref() != Some("max_tokens"))
            || stop_reason
                .as_deref()
                .map(|r| matches!(r, "end_turn" | "stop_sequence"))
                .unwrap_or(false));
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

