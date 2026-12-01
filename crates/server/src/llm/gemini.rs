use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::util::percent_encode;

use super::config::{http_client, split_system_messages};
use super::protocols::{
    extract_json_error, is_html_response, is_json_response, read_stream_lines, upstream_error,
};
use super::{CompletionOutcome, LlmConfig, Msg, StreamOutcome};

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

pub(super) fn clean_gemini_model_id(model: &str) -> &str {
    model.trim().strip_prefix("models/").unwrap_or(model.trim())
}

fn gemini_request(cfg: &LlmConfig, action: &str, body: &Value) -> reqwest::RequestBuilder {
    let url = format!(
        "{}/models/{}:{action}",
        cfg.base_url,
        percent_encode(clean_gemini_model_id(&cfg.model))
    );
    let mut req = http_client()
        .post(url)
        .header("Content-Type", "application/json");
    if !cfg.api_key.is_empty() {
        req = req.header("x-goog-api-key", &cfg.api_key);
    }
    req.json(body)
}

pub(super) fn check_gemini_safety_block(text: &str, raw_finish: Option<&str>) -> AppResult<()> {
    if text.trim().is_empty()
        && matches!(
            raw_finish,
            Some("SAFETY" | "RECITATION" | "PROHIBITED_CONTENT")
        )
    {
        return Err(AppError::upstream(format!(
            "Gemini stopped generation due to {}.",
            raw_finish.unwrap_or_default()
        )));
    }
    Ok(())
}

fn normalize_gemini_finish_reason(raw_finish: Option<String>) -> Option<String> {
    raw_finish.map(|r| {
        if r == "MAX_TOKENS" {
            "length".to_string()
        } else {
            r
        }
    })
}

fn collect_gemini_json_items(
    data: &Value,
    full: &mut String,
    raw_finish: &mut Option<String>,
    had_reasoning: &mut bool,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<()> {
    let items = match data {
        Value::Array(arr) => arr.as_slice(),
        single => std::slice::from_ref(single),
    };
    for item in items {
        let (text, finish, reasoning) = extract_gemini_json_outcome(item)?;
        if reasoning {
            *had_reasoning = true;
        }
        if finish.is_some() {
            *raw_finish = finish;
        }
        if !text.is_empty() {
            full.push_str(&text);
            sink(&text);
        }
    }
    Ok(())
}

fn finalize_gemini_stream_outcome(
    full: String,
    raw_finish: Option<String>,
    had_reasoning: bool,
    default_completed_if_nonempty: bool,
) -> AppResult<StreamOutcome> {
    check_gemini_safety_block(&full, raw_finish.as_deref())?;
    let completed = raw_finish
        .as_deref()
        .map(|r| r != "MAX_TOKENS")
        .unwrap_or(default_completed_if_nonempty && !full.trim().is_empty());
    Ok(StreamOutcome {
        text: full,
        finish_reason: normalize_gemini_finish_reason(raw_finish),
        completed,
        had_reasoning,
    })
}

pub(super) fn extract_gemini_json_outcome(data: &Value) -> AppResult<(String, Option<String>, bool)> {
    if let Some(err) = extract_json_error(data, "Gemini error") {
        return Err(err);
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

pub(super) async fn gemini_complete(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
) -> AppResult<CompletionOutcome> {
    let body = gemini_body(messages, temperature, max_tokens);
    let response = gemini_request(cfg, "generateContent", &body)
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
    let (text, raw_finish, had_reasoning) = extract_gemini_json_outcome(&data)?;
    check_gemini_safety_block(&text, raw_finish.as_deref())?;
    Ok(CompletionOutcome {
        text,
        finish_reason: normalize_gemini_finish_reason(raw_finish),
        had_reasoning,
    })
}

pub(super) async fn gemini_stream(
    messages: &[Msg],
    cfg: &LlmConfig,
    temperature: f32,
    max_tokens: u32,
    sink: &mut (dyn FnMut(&str) + Send),
) -> AppResult<StreamOutcome> {
    let body = gemini_body(messages, temperature, max_tokens);
    let response = gemini_request(cfg, "streamGenerateContent?alt=sse", &body)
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
    if is_json_response(&response) {
        let data: Value = response.json().await?;
        let mut full = String::new();
        let mut raw_finish: Option<String> = None;
        let mut had_reasoning = false;
        collect_gemini_json_items(&data, &mut full, &mut raw_finish, &mut had_reasoning, sink)?;
        return finalize_gemini_stream_outcome(full, raw_finish, had_reasoning, true);
    }

    let mut full = String::new();
    let mut finish_reason: Option<String> = None;
    let mut saw_reasoning = false;
    let mut saw_sse_data = false;
    let mut raw_lines: Vec<String> = Vec::new();
    let mut stream_error: Option<AppError> = None;

    let stream_res = read_stream_lines(response, |line| {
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
    .await;

    if let Err(err) = stream_res {
        if !full.trim().is_empty() {
            tracing::warn!(error = %err, chars = full.len(), "Gemini stream interrupted mid-response; preserving partial text");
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
            tracing::warn!(error = %error.message, chars = full.len(), "Gemini stream emitted mid-response error; preserving partial text");
            return Ok(StreamOutcome {
                text: full,
                finish_reason: None,
                completed: false,
                had_reasoning: saw_reasoning,
            });
        }
        return Err(error);
    }

    if !saw_sse_data && !raw_lines.is_empty() {
        if let Ok(data) = serde_json::from_str::<Value>(&raw_lines.join("\n")) {
            collect_gemini_json_items(
                &data,
                &mut full,
                &mut finish_reason,
                &mut saw_reasoning,
                sink,
            )?;
        }
    }
    finalize_gemini_stream_outcome(full, finish_reason, saw_reasoning, false)
}
