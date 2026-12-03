use crate::error::{AppError, AppResult};

use super::config::{
    assert_ready, clamp_max_tokens, is_thinking_capable_model, resolve_stream_max_tokens,
};
use super::protocols::run_protocol_stream;
use super::thinking::{strip_think_blocks, ThinkFilter};
use super::{complete, is_max_tokens_rejected, is_transient_upstream, next_step_down_cap, LlmConfig, Msg, StreamOutcome};

pub(super) fn is_length_stop(reason: Option<&str>) -> bool {
    let Some(r) = reason else {
        return false;
    };
    matches!(
        r.trim().to_ascii_lowercase().as_str(),
        "length" | "max_tokens" | "max_output_tokens" | "model_length" | "token_limit"
    )
}

pub(super) fn has_clean_markdown_ending(text: &str) -> bool {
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
        || trimmed.chars().last().is_some_and(|c| c.is_alphanumeric())
    {
        return true;
    }

    // A 13-section PRD (or Phase 2 continuation starting at ## 7.–12.) that didn't reach Section 13 is incomplete.
    let lower = trimmed.to_ascii_lowercase();
    let is_prd = (1..=12).any(|n| {
        let dot = format!("## {n}.");
        let colon = format!("## {n}:");
        lower.starts_with(&dot)
            || lower.contains(&format!("\n{dot}"))
            || lower.starts_with(&colon)
            || lower.contains(&format!("\n{colon}"))
    });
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
pub(super) fn strip_boundary_overlap(existing: &str, addition: &str) -> String {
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
        .nth(1199)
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
    let mut transient_retries = 0u32;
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
                if let Some(cap) = next_step_down_cap(current_max) {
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
            // Nothing emitted yet, so retrying is invisible to the client.
            Err(err) if !emitted && is_transient_upstream(&err) => {
                if transient_retries < 2 {
                    transient_retries += 1;
                    tracing::warn!(
                        model = %cfg.model,
                        attempt = transient_retries,
                        error = %err.message,
                        "transient upstream failure; retrying stream"
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(
                        transient_retries as u64,
                    ))
                    .await;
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

pub(super) fn trim_incomplete_tail(text: &str) -> (&str, Option<&str>) {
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
                if !flushed_prefix && !prefix_buf.is_empty() {
                    let addition = strip_boundary_overlap(&full_snapshot, &prefix_buf);
                    if !addition.is_empty() {
                        live_emitted.push_str(&addition);
                        sink(&addition);
                    }
                }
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

        if live_emitted.trim().is_empty() {
            if !stalled_once {
                stalled_once = true;
                if next.had_reasoning && effective_max < 16384 {
                    effective_max = clamp_max_tokens(&cfg.model, 16384);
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
