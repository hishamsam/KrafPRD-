pub mod anthropic;
pub mod config;
pub mod gemini;
pub mod json;
pub mod openai;
pub mod protocols;
pub mod stream;
pub mod thinking;

use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::providers::Protocol;

use config::{clamp_max_tokens, is_thinking_capable_model};
pub use config::{assert_ready, resolve_llm_config, sanitize_active_model};
pub use json::{looks_truncated_json, parse_json};
use protocols::run_protocol_complete;
use stream::{is_length_stop, strip_boundary_overlap};
pub use stream::{continue_stream, looks_truncated_markdown, stream};
pub use thinking::strip_think_blocks;

pub(crate) const MAX_TOKEN_STEP_DOWN: [u32; 3] = [16384, 8192, 4096];

pub(crate) fn next_step_down_cap(current_max: u32) -> Option<u32> {
    MAX_TOKEN_STEP_DOWN
        .into_iter()
        .find(|&cap| cap < current_max)
}

/// Gateway-level failures (502/503/504) are usually momentary; a bounded
/// retry succeeds without the caller ever seeing the outage.
pub(crate) fn is_transient_upstream(err: &AppError) -> bool {
    err.code == Some("LLM_TRANSIENT")
}

pub(crate) fn is_max_tokens_rejected(err: &AppError) -> bool {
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
                if let Some(cap) = next_step_down_cap(current_max) {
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
    use crate::config::LlmDefaults;
    use crate::providers::Protocol;
    use config::{
        is_openai_reasoning_model, is_thinking_capable_model, normalize_api_key,
        normalize_base_url, resolve_stream_max_tokens, should_retry_with_v1, split_system_messages,
    };
    use gemini::clean_gemini_model_id;
    use openai::{adapt_openai_mode, openai_payload_with_mode, OpenAiRequestMode};
    use protocols::extract_text_value;
    use stream::{is_length_stop, strip_boundary_overlap, trim_incomplete_tail};
    use thinking::ThinkFilter;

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

    #[test]
    fn steps_down_max_tokens_and_parses_protocol_outcomes() {
        assert_eq!(next_step_down_cap(32768), Some(16384));
        assert_eq!(next_step_down_cap(16384), Some(8192));
        assert_eq!(next_step_down_cap(8192), Some(4096));
        assert_eq!(next_step_down_cap(4096), None);

        let openai_ok = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": { "content": "Hello", "reasoning_content": "thought" }
            }]
        });
        let oa = openai::parse_openai_json_outcome(&openai_ok).unwrap();
        assert_eq!(oa.text, "Hello");
        assert_eq!(oa.finish_reason.as_deref(), Some("stop"));
        assert!(oa.had_reasoning);

        let openai_err = json!({ "error": { "message": "bad key" } });
        assert!(openai::parse_openai_json_outcome(&openai_err)
            .unwrap_err()
            .message
            .contains("bad key"));

        let anthropic_ok = json!({
            "stop_reason": "max_tokens",
            "content": [
                { "type": "thinking", "thinking": "hmm" },
                { "type": "text", "text": "Part 1" }
            ]
        });
        let ant = anthropic::parse_anthropic_json_outcome(&anthropic_ok).unwrap();
        assert_eq!(ant.text, "Part 1");
        assert_eq!(ant.finish_reason.as_deref(), Some("length"));
        assert!(ant.had_reasoning);

        let gemini_ok = json!({
            "candidates": [{
                "finishReason": "STOP",
                "content": {
                    "parts": [
                        { "thought": true, "text": "hidden" },
                        { "text": "Answer" }
                    ]
                }
            }]
        });
        let (gem_text, gem_finish, gem_reasoning) =
            gemini::extract_gemini_json_outcome(&gemini_ok).unwrap();
        assert_eq!(gem_text, "Answer");
        assert_eq!(gem_finish.as_deref(), Some("STOP"));
        assert!(gem_reasoning);

        let gemini_blocked = json!({ "promptFeedback": { "blockReason": "SAFETY" } });
        assert!(gemini::extract_gemini_json_outcome(&gemini_blocked)
            .unwrap_err()
            .message
            .contains("SAFETY"));
        assert!(gemini::check_gemini_safety_block("", Some("SAFETY")).is_err());
    }

    #[test]
    fn phase2_missing_section13_midword_cutoff_and_long_overlap_detected() {
        assert!(looks_truncated_markdown("## 7. Aliran Pengguna\n\nSelesai."));
        assert!(looks_truncated_markdown("## 13. Glosarium\n\n- **Plan**: endpoin"));
        assert!(!looks_truncated_markdown("## 13. Glosarium\n\n- **Plan**: rekod utama."));

        let repeated = "A".repeat(320);
        let existing = format!("Awalan.\n{repeated}");
        let addition = format!("{repeated}\nSambungan baharu.");
        assert_eq!(
            stream::strip_boundary_overlap(&existing, &addition),
            "\nSambungan baharu."
        );
    }
}
