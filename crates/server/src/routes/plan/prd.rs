use std::collections::HashMap;
use std::convert::Infallible;

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::auth::OptionalAuthUser;
use crate::db::{self, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm;
use crate::model::{ChatMessage, ChatPart};
use crate::prompts;
use crate::rag::{self, RagStage};
use crate::routes::AppState;

use super::{
    check_plan_access, msg, parse_byom, require_plan, require_plan_access, sync_plan_model_meta,
};

/* ----------------------------- sanitization ------------------------------ */

fn remove_html_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(start_rel) = input[cursor..].find("<!--") {
        let start = cursor + start_rel;
        out.push_str(&input[cursor..start]);
        match input[start..].find("-->") {
            Some(end_rel) => cursor = start + end_rel + 3,
            None => return out,
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn sanitize_prd_markdown(markdown: &str) -> String {
    let mut out = llm::strip_think_blocks(markdown).trim().to_string();

    if let Some(rest) = out.strip_prefix("```") {
        let (tag, body) = rest.split_once('\n').unwrap_or(("", rest));
        let tag = tag.trim_start().to_ascii_lowercase();
        if tag.is_empty() || tag == "markdown" || tag == "md" {
            let trimmed_body = body.trim_end();
            // Only strip a trailing ``` if the body has an odd number of fence lines,
            // otherwise that final ``` closes a balanced inner block (e.g. Mermaid).
            let fence_lines = trimmed_body
                .lines()
                .filter(|line| line.trim_start().starts_with("```"))
                .count();
            out = if fence_lines % 2 == 1 {
                trimmed_body
                    .strip_suffix("```")
                    .unwrap_or(trimmed_body)
                    .trim()
                    .to_string()
            } else {
                trimmed_body.trim().to_string()
            };
        }
    }

    let out = remove_html_comments(&out).trim().to_string();
    let out = normalize_code_fences(&out);
    let out = drop_merged_mermaid_blocks(&out);
    dedupe_prd_sections(&out)
}

/// Repair fences broken by an interrupted stream.
///
/// A model can stop mid-diagram and a later continuation can start a fresh
/// ```mermaid block. The markdown parser would then pair those two *opening*
/// fences, swallowing the whole document into one invalid diagram. Any fenced
/// line that carries a language tag is an opening fence: close the previous
/// unclosed block first, and close a trailing open block at EOF.
fn normalize_code_fences(markdown: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        let is_fence = trimmed.starts_with("```");
        let has_tag = is_fence && !trimmed.trim_start_matches('`').trim().is_empty();
        if is_fence {
            if has_tag && in_fence {
                out.push("```".to_string());
                in_fence = false;
            }
            in_fence = !in_fence;
        }
        out.push(line.to_string());
    }
    if in_fence {
        out.push("```".to_string());
    }
    out.join("\n")
}

/// Remove a Mermaid block that swallowed document prose (a heading inside a
/// diagram is always a sign of a merged/truncated fence, never valid syntax).
/// Keeping it would show one huge broken diagram and hide the real PRD sections.
fn drop_merged_mermaid_blocks(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("```") {
            let is_mermaid = trimmed.trim_start_matches('`').trim().eq_ignore_ascii_case("mermaid");
            let start = i;
            i += 1;
            let body_start = i;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                i += 1;
            }
            let body_end = i;
            let closed = i < lines.len();
            if closed {
                i += 1;
            }
            let body = &lines[body_start..body_end];
            if is_mermaid
                && body.iter().any(|line| {
                    line.trim_start().starts_with("# ") || line.trim_start().starts_with("## ")
                })
            {
                continue;
            }
            for line in &lines[start..i] {
                out.push(*line);
            }
            continue;
        }
        out.push(lines[i]);
        i += 1;
    }
    out.join("\n")
}

/// Keeps only the first copy of each `## <n>.` section.
///
/// Phase 2 is asked to continue from the last section written, but models
/// often restart and echo sections that phase 1 already produced. That used to
/// land in the saved document — and was visible live, because the stream sent
/// the echo as-well-as the original. Content before the first numbered section
/// (title, metadata) is kept; fences are tracked so a `## n.` inside a Mermaid
/// diagram is not mistaken for a heading.
fn dedupe_prd_sections(markdown: &str) -> String {
    let mut seen: Vec<usize> = Vec::new();
    let mut out: Vec<&str> = Vec::new();
    let mut in_fence = false;
    let mut skipping = false;
    let mut seen_title = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        let section = if in_fence { None } else { prd_section_number(line) };
        // A second `# ` title means the model restarted the whole document.
        // Skip everything after it (metadata, repeated sections) until a
        // genuinely new numbered section resumes the document.
        if !in_fence && line.trim_start().starts_with("# ") {
            if seen_title {
                skipping = true;
            } else {
                seen_title = true;
            }
        }
        match section {
            Some(number) => {
                skipping = seen.contains(&number);
                if !skipping {
                    seen.push(number);
                }
            }
            // Blank lines between a skipped block and the next real section are
            // dropped with it so no run of empty lines is left behind.
            None if skipping && line.trim().is_empty() => continue,
            None => {}
        }
        if !skipping {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

fn prd_section_number(line: &str) -> Option<usize> {
    let rest = line.trim_start().strip_prefix("## ")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let number = digits.parse::<usize>().ok()?;
    let after = rest[digits.len()..].chars().next();
    matches!(after, Some('.') | Some(' ') | Some(':') | Some(')')).then_some(number)
}

fn extract_title(markdown: &str) -> Option<String> {
    let cleaned = sanitize_prd_markdown(markdown);
    for line in cleaned.lines() {
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        let raw = rest.trim();
        let raw = raw
            .strip_prefix("PRD:")
            .or_else(|| raw.strip_prefix("PRD -"))
            .or_else(|| raw.strip_prefix("PRD —"))
            .unwrap_or(raw)
            .trim();
        let lower = raw.to_ascii_lowercase();
        if lower == "product requirements document"
            || lower == "product requirements document (prd)"
        {
            continue;
        }
        if !raw.is_empty() {
            return Some(raw.chars().take(120).collect());
        }
    }
    None
}

fn first_missing_prd_section(markdown: &str) -> usize {
    let lower = markdown.to_ascii_lowercase();
    for n in 1..=13 {
        let has_section = lower.contains(&format!("## {n}."))
            || lower.contains(&format!("## {n} "))
            || lower.contains(&format!("## {n}:"))
            || lower.contains(&format!("## bab {n}"))
            || lower.contains(&format!("## section {n}"));
        if !has_section {
            return n;
        }
    }
    14
}

fn strip_leading_markdown_fence(chunk: &str) -> &str {
    let trimmed = chunk.trim_start_matches(['\r', '\n']);
    for tag in ["```markdown\n", "```markdown\r\n", "```md\n", "```md\r\n", "```\n", "```\r\n"] {
        if let Some(rest) = trimmed.strip_prefix(tag) {
            return rest;
        }
    }
    chunk
}

/* ------------------------------ PRD generate ----------------------------- */

const KEEPALIVE_MARKER: &str = "<!-- krafprd:keepalive -->\n";

fn stream_with_keepalive(mut rx: mpsc::UnboundedReceiver<String>) -> Body {
    let stream = async_stream::stream! {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        loop {
            tokio::select! {
                chunk = rx.recv() => match chunk {
                    Some(text) => yield Ok::<Bytes, Infallible>(Bytes::from(text)),
                    None => break,
                },
                _ = interval.tick() => {
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(KEEPALIVE_MARKER.as_bytes()));
                }
            }
        }
    };
    Body::from_stream(stream)
}

pub(super) async fn generate_prd(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    check_plan_access(&plan, user.as_ref())?;
    let byom = parse_byom(&body)?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    llm::assert_ready(&cfg)?;

    if let Some(ref u) = user {
        if !u.is_premium() {
            let limit = db::get_free_prd_limit(&state.pool).await?;
            if u.prd_generations_used >= limit {
                return Err(AppError::new(
                    axum::http::StatusCode::PAYMENT_REQUIRED,
                    format!(
                        "Had penjanaan PRD Percuma anda telah habis ({used}/{limit}). Langgan RM 12/bulan untuk penjanaan tanpa had dan menyokong kos pengehosan VPS. / Your Free Tier PRD generation quota is exhausted ({used}/{limit}). Subscribe for RM 12/month for unlimited PRDs and to support VPS hosting.",
                        used = u.prd_generations_used,
                        limit = limit,
                    ),
                )
                .with_code("QUOTA_EXCEEDED"));
            }
        }
        db::increment_prd_generations_used(&state.pool, &u.id).await?;
    }

    db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            status: Some("generating".into()),
            ..Default::default()
        },
    )
    .await?;
    sync_plan_model_meta(&state, &plan.id, &byom, true).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let (tx, rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_attachments = attachments.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let rag_pack = match rag::retrieve_for_stage(
            &task_state.pool,
            &task_plan,
            &task_attachments,
            RagStage::Prd,
            None,
        )
        .await
        {
            Ok(pack) => pack,
            Err(err) => {
                let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
                return;
            }
        };
        let base_messages = prompts::prd_prompt(&task_plan, &task_attachments, &rag_pack);
        let phase1_messages = prompts::prd_prompt_phase1(&task_plan, &task_attachments, &rag_pack);

        let mut p1_streamed = String::new();
        let delta_tx = tx.clone();
        let mut p1_sink = |delta: &str| {
            p1_streamed.push_str(delta);
            let _ = delta_tx.send(delta.to_string());
        };

        let phase1_result =
            llm::stream(&phase1_messages, &task_cfg, 0.4, 8192, false, &mut p1_sink).await;
        drop(p1_sink);

        let result: AppResult<String> = match phase1_result {
            Ok(p1_raw) => {
                let p1_clean = sanitize_prd_markdown(&p1_raw);
                let next_sec = first_missing_prd_section(&p1_clean);
                if next_sec > 13 && !llm::looks_truncated_markdown(&p1_clean) {
                    Ok(p1_clean)
                } else {
                    let en = task_plan.language == "en";
                    let phase2_messages =
                        prompts::prd_prompt_phase2(&base_messages, &p1_clean, next_sec.min(13), en);
                    let separator = if p1_raw.ends_with("\n\n") {
                        ""
                    } else if p1_raw.ends_with('\n') {
                        "\n"
                    } else {
                        "\n\n"
                    };
                    if !separator.is_empty() {
                        let _ = tx.send(separator.to_string());
                    }

                    let mut prefix_buf = String::new();
                    let mut flushed_prefix = false;
                    let p2_tx = tx.clone();
                    let mut p2_sink = |delta: &str| {
                        if flushed_prefix {
                            let _ = p2_tx.send(delta.to_string());
                        } else {
                            prefix_buf.push_str(delta);
                            if prefix_buf.chars().count() >= 16 {
                                let clean = strip_leading_markdown_fence(&prefix_buf);
                                if !clean.is_empty() {
                                    let _ = p2_tx.send(clean.to_string());
                                }
                                flushed_prefix = true;
                            }
                        }
                    };
                    let p2_res =
                        llm::stream(&phase2_messages, &task_cfg, 0.4, 8192, true, &mut p2_sink).await;
                    drop(p2_sink);
                    if !flushed_prefix && !prefix_buf.is_empty() {
                        let clean = strip_leading_markdown_fence(&prefix_buf);
                        if !clean.is_empty() {
                            let _ = tx.send(clean.to_string());
                        }
                    }
                    match p2_res {
                        Ok(p2_raw) => {
                            let p2_clean = strip_leading_markdown_fence(&p2_raw);
                            Ok(format!("{p1_clean}\n\n{p2_clean}"))
                        }
                        Err(err) if !p1_clean.trim().is_empty() => {
                            tracing::warn!(error = %err, "PRD phase 2 failed; preserving phase 1 output");
                            Ok(p1_clean)
                        }
                        Err(err) => Err(err),
                    }
                }
            }
            Err(err) => {
                let partial = sanitize_prd_markdown(&p1_streamed);
                if partial.trim().len() >= 120 {
                    let _ = db::save_document(&task_state.pool, &task_plan.id, &partial).await;
                }
                Err(err)
            }
        };

        match result {
            Ok(text) => {
                let full = sanitize_prd_markdown(&text);
                if full.trim().is_empty() {
                    let _ = db::update_plan(
                        &task_state.pool,
                        &task_plan.id,
                        PlanPatch {
                            status: Some(if task_plan.roadmap.is_some() { "ready" } else { "draft" }.into()),
                            ..Default::default()
                        },
                    )
                    .await;
                    let _ = tx.send(format!(
                        "\n\n__KRAFPRD_ERROR__:{}",
                        msg(
                            &task_plan.language,
                            "Model mengembalikan dokumen PRD yang kosong. Sila cuba lagi atau semak tetapan model AI anda.",
                            "Model returned an empty PRD document. Please try again or check your AI model settings.",
                        )
                    ));
                    return;
                }

                if let Err(err) = db::save_document(&task_state.pool, &task_plan.id, &full).await {
                    let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
                    return;
                }
                let _ = rag::sync_plan_index(&task_state.pool, &task_plan, &task_attachments, Some(&full)).await;

                let title = extract_title(&full).or_else(|| task_plan.title.clone());
                let _ = db::update_plan(
                    &task_state.pool,
                    &task_plan.id,
                    PlanPatch {
                        status: Some("completed".into()),
                        step: Some(task_plan.step.max(5)),
                        title,
                        roadmap: task_plan.roadmap.clone(),
                        ..Default::default()
                    },
                )
                .await;

                let note = if llm::looks_truncated_markdown(&full) {
                    msg(
                        &task_plan.language,
                        "Penjanaan PRD terhenti lebih awal daripada model. Taip \"Sambung PRD hingga lengkap\" di sini untuk menyambung baki bahagian yang tertinggal.",
                        "PRD generation stopped early by the model. Type \"Continue PRD until complete\" here to finish the remaining sections.",
                    )
                } else {
                    msg(
                        &task_plan.language,
                        "PRD awal selesai disusun. Minta sebarang semakan atau penambahbaikan di sini.",
                        "Initial PRD is ready. Request any revisions or refinements here.",
                    )
                };
                let _ = db::add_chat(&task_state.pool, &task_plan.id, "assistant", &note).await;
            }
            Err(err) => {
                let has_valid_doc = db::list_documents(&task_state.pool, &task_plan.id)
                    .await
                    .map(|docs| docs.iter().any(|d| !d.content.trim().is_empty()))
                    .unwrap_or(false);
                let status = if has_valid_doc {
                    "completed"
                } else if task_plan.roadmap.is_some() {
                    "ready"
                } else {
                    "draft"
                };
                let _ = db::update_plan(
                    &task_state.pool,
                    &task_plan.id,
                    PlanPatch {
                        status: Some(status.into()),
                        ..Default::default()
                    },
                )
                .await;
                let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
            }
        }
    });

    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-transform"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        stream_with_keepalive(rx),
    )
        .into_response())
}

pub(super) async fn continue_prd(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    check_plan_access(&plan, user.as_ref())?;
    let byom = parse_byom(&body)?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    llm::assert_ready(&cfg)?;

    let existing = body
        .get("content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .or(db::latest_document(&state.pool, &plan.id)
            .await?
            .map(|d| d.content))
        .unwrap_or_default();

    if existing.trim().is_empty() {
        return Err(AppError::bad_request("No existing PRD content to continue"));
    }

    db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            status: Some("generating".into()),
            ..Default::default()
        },
    )
    .await?;
    sync_plan_model_meta(&state, &plan.id, &byom, true).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let (tx, rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_attachments = attachments.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let rag_pack = match rag::retrieve_for_stage(
            &task_state.pool,
            &task_plan,
            &task_attachments,
            RagStage::Prd,
            None,
        )
        .await
        {
            Ok(pack) => pack,
            Err(err) => {
                let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
                return;
            }
        };
        let messages = prompts::prd_prompt(&task_plan, &task_attachments, &rag_pack);
        let mut streamed_addition = String::new();
        let delta_tx = tx.clone();
        let mut sink = |delta: &str| {
            streamed_addition.push_str(delta);
            let _ = delta_tx.send(delta.to_string());
        };

        let result =
            llm::continue_stream(&messages, &task_cfg, 0.4, 8192, &existing, &mut sink).await;
        drop(sink);

        match result {
            Ok(text) => {
                let full = sanitize_prd_markdown(&text);
                let base_clean = sanitize_prd_markdown(&existing);
                if full.trim().len() <= base_clean.trim().len() + 8 {
                    let _ = db::update_plan(
                        &task_state.pool,
                        &task_plan.id,
                        PlanPatch {
                            status: Some("completed".into()),
                            ..Default::default()
                        },
                    )
                    .await;
                    let _ = tx.send(format!(
                        "\n\n__KRAFPRD_ERROR__:{}",
                        msg(
                            &task_plan.language,
                            "Model tidak menghasilkan teks sambungan baharu (kemungkinan had token pemikiran). Sila klik Sambung PRD sekali lagi atau pilih model penulis PRD yang bukan penaakulan berat.",
                            "Model did not emit new continuation text (likely thinking token exhaustion). Please click Continue PRD again or select a faster non-reasoning PRD writer model.",
                        )
                    ));
                    return;
                }
                if let Err(err) = db::save_document(&task_state.pool, &task_plan.id, &full).await {
                    let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
                    return;
                }
                let _ = rag::sync_plan_index(&task_state.pool, &task_plan, &task_attachments, Some(&full)).await;
                let title = extract_title(&full).or_else(|| task_plan.title.clone());
                let _ = db::update_plan(
                    &task_state.pool,
                    &task_plan.id,
                    PlanPatch {
                        status: Some("completed".into()),
                        step: Some(task_plan.step.max(5)),
                        title,
                        ..Default::default()
                    },
                )
                .await;
            }
            Err(err) => {
                if streamed_addition.trim().len() >= 40 {
                    let combined = sanitize_prd_markdown(&format!("{existing}{streamed_addition}"));
                    if !combined.trim().is_empty() {
                        let _ = db::save_document(&task_state.pool, &task_plan.id, &combined).await;
                    }
                }
                let _ = db::update_plan(
                    &task_state.pool,
                    &task_plan.id,
                    PlanPatch {
                        status: Some("completed".into()),
                        ..Default::default()
                    },
                )
                .await;
                let _ = tx.send(format!("\n\n__KRAFPRD_ERROR__:{}", err.message));
            }
        }
    });

    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-transform"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        stream_with_keepalive(rx),
    )
        .into_response())
}

/* ------------------------------ chat revise ------------------------------ */

fn value_parts_to_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|p| p.get("text").and_then(Value::as_str).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

pub(super) async fn chat_revise(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref()).await?;
    let byom = parse_byom(&body)?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    llm::assert_ready(&cfg)?;

    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    sync_plan_model_meta(&state, &plan.id, &byom, true).await?;

    let messages: Vec<Value> = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let last_user = messages.iter().rev().find(|m| {
        m.get("role").and_then(Value::as_str) == Some("user")
    });
    let latest_user_text = last_user
        .map(|u| value_parts_to_text(u.get("content")).trim().to_string())
        .unwrap_or_default();
    if latest_user_text.is_empty() {
        return Err(AppError::bad_request(msg(
            &plan.language,
            "Sila nyatakan perubahan yang diperlukan.",
            "Please describe the revision needed.",
        )));
    }

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Revise,
        Some(&latest_user_text),
    )
    .await?;
    let mut history = db::list_chat(&state.pool, &plan.id).await?;
    if !latest_user_text.is_empty() {
        history.push(ChatMessage {
            id: "pending-user".into(),
            plan_id: plan.id.clone(),
            role: "user".into(),
            content: vec![ChatPart {
                kind: "text".into(),
                text: latest_user_text.clone(),
            }],
            created_at: String::new(),
        });
    }
    let messages = prompts::revise_prompt_from_chat(&plan_with_prd, &history, Some(&rag_pack));

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_attachments = attachments.clone();
    let task_cfg = cfg.clone();

    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut sink = move |delta: &str| {
            let _ = delta_tx.send(format!(
                "data: {}\n\n",
                json!({ "type": "text", "text": delta })
            ));
        };

        match llm::stream(&messages, &task_cfg, 0.4, 8192, true, &mut sink).await {
            Ok(text) => {
                let cleaned = sanitize_prd_markdown(&text);
                if cleaned.trim().is_empty() {
                    let _ = tx.send(format!(
                        "data: {}\n\n",
                        json!({
                            "type": "error",
                            "error": msg(&task_plan.language, "Model mengembalikan respons kosong.", "Model returned an empty response.")
                        })
                    ));
                } else {
                    let _ = db::save_document(&task_state.pool, &task_plan.id, &cleaned).await;
                    let _ = rag::sync_plan_index(&task_state.pool, &task_plan, &task_attachments, Some(&cleaned)).await;
                    if !latest_user_text.is_empty() {
                        let _ = db::add_chat(&task_state.pool, &task_plan.id, "user", &latest_user_text).await;
                    }
                    let _ = db::add_chat(
                        &task_state.pool,
                        &task_plan.id,
                        "assistant",
                        &msg(
                            &task_plan.language,
                            "PRD telah dikemas kini mengikut permintaan anda.",
                            "PRD updated based on your request.",
                        ),
                    )
                    .await;
                    let _ = tx.send(format!(
                        "data: {}\n\n",
                        json!({ "type": "finish", "prd": cleaned })
                    ));
                }
                let _ = tx.send("data: [DONE]\n\n".to_string());
            }
            Err(err) => {
                let _ = tx.send(format!(
                    "data: {}\n\n",
                    json!({ "type": "error", "error": err.message })
                ));
                let _ = tx.send("data: [DONE]\n\n".to_string());
            }
        }
    });

    let stream = async_stream::stream! {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        loop {
            tokio::select! {
                chunk = rx.recv() => match chunk {
                    Some(text) => yield Ok::<Bytes, Infallible>(Bytes::from(text)),
                    None => break,
                },
                _ = interval.tick() => {
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(b": keepalive\n\n"));
                }
            }
        }
    };

    Ok((
        [
            (header::CONTENT_TYPE, "text/event-stream; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-transform"),
            (header::CONNECTION, "keep-alive"),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

pub(super) async fn revise(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref()).await?;
    let byom = parse_byom(&body)?;
    sync_plan_model_meta(&state, &plan.id, &byom, true).await?;

    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);

    let instruction = body
        .get("instruction")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            msg(&plan.language, "Kemas kini PRD.", "Refine PRD.")
        });

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Revise,
        Some(&instruction),
    )
    .await?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    let text = llm::complete(
        &prompts::revise_prompt(
            &plan_with_prd,
            &[("user".into(), instruction)],
            Some(&rag_pack),
        ),
        &cfg,
        0.35,
        8192,
    )
    .await?;

    let full = sanitize_prd_markdown(&text);
    db::save_document(&state.pool, &plan.id, &full).await?;
    let _ = rag::sync_plan_index(&state.pool, &plan, &attachments, Some(&full)).await;
    Ok(Json(json!({ "prd": full })))
}

/* ------------------------------- documents ------------------------------- */

pub(super) async fn save_document(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref()).await?;
    let content = body.get("content").and_then(Value::as_str).unwrap_or("");
    let documents = db::save_document(&state.pool, plan_id, content).await?;
    if let Ok(attachments) = db::list_attachments(&state.pool, plan_id).await {
        let _ = rag::sync_plan_index(&state.pool, &plan, &attachments, Some(content)).await;
    }
    db::update_plan(
        &state.pool,
        plan_id,
        PlanPatch {
            status: Some("completed".into()),
            ..Default::default()
        },
    )
    .await?;
    Ok(Json(json!({ "documents": documents })))
}

pub(super) async fn list_documents(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan_id = query.get("planId").map(String::as_str).unwrap_or("");
    if let Some(plan) = db::get_plan(&state.pool, plan_id).await? {
        check_plan_access(&plan, user.as_ref())?;
    }
    let documents = db::list_documents(&state.pool, plan_id).await?;
    Ok(Json(json!({ "documents": documents })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_prd_preserves_trailing_mermaid_fence() {
        let raw = "```markdown\n# Tajuk\n\n```mermaid\nflowchart LR\n  A --> B\n```\n```";
        let cleaned = sanitize_prd_markdown(raw);
        assert!(cleaned.starts_with("# Tajuk"));
        assert!(cleaned.ends_with("```"));
        assert!(cleaned.contains("```mermaid\nflowchart LR\n  A --> B\n```"));
    }

    #[test]
    fn sanitize_prd_strips_unclosed_outer_markdown_fence() {
        let raw = "<think>drafting</think>\n```markdown\n# Tajuk\n\nIsi kandungan";
        let cleaned = sanitize_prd_markdown(raw);
        assert_eq!(cleaned, "# Tajuk\n\nIsi kandungan");

        // Unclosed outer ```markdown ending with a balanced inner ```mermaid block
        // must NOT eat the closing ``` of the Mermaid diagram.
        let unclosed_with_mermaid = "```markdown\n# Tajuk\n\n```mermaid\nflowchart LR\n  A --> B\n```";
        let cleaned_mermaid = sanitize_prd_markdown(unclosed_with_mermaid);
        assert!(cleaned_mermaid.starts_with("# Tajuk"));
        assert!(cleaned_mermaid.ends_with("```"));
    }

    #[test]
    fn an_interrupted_mermaid_fence_does_not_swallow_the_document() {
        let raw = concat!(
            "# PRD\n\n## 1. Overview\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\n",
            "## 7. Flows\n\n```mermaid\nsequenceDiagram\n  P->>S: hi\n\n",
            "# PRD\n\n## 1. Overview\n\n```mermaid\nerDiagram\n  A ||--o{ B : has\n```\n\n",
            "## 9. NFR\n- Fast\n",
        );
        let cleaned = sanitize_prd_markdown(raw);
        // The restart is gone, the later section survives, and every fence is
        // balanced so no diagram contains document prose.
        assert_eq!(cleaned.matches("## 1.").count(), 1);
        assert!(cleaned.contains("## 9. NFR"));
        assert!(!cleaned.contains("# PRD\n\n## 1. Overview\n\n```mermaid\nsequenceDiagram"));
        assert_eq!(cleaned.matches("```").count() % 2, 0);
        assert_eq!(cleaned.matches("```mermaid").count(), 2);
    }

    #[test]
    fn a_restarting_model_does_not_duplicate_the_document_title() {
        let raw = concat!(
            "# Tempahan Klinik\n\n**STATUS: DRAF**\n\n## 1. Overview\nFirst.\n\n",
            "# Tempahan Klinik\n\n**STATUS: DRAF**\n\n## 1. Overview\nSecond.\n\n",
            "## 9. NFR\n- Fast\n",
        );
        let cleaned = sanitize_prd_markdown(raw);
        assert_eq!(cleaned.matches("# Tempahan Klinik").count(), 1);
        assert_eq!(cleaned.matches("**STATUS: DRAF**").count(), 1);
        assert!(cleaned.contains("First."));
        assert!(!cleaned.contains("Second."));
        assert!(cleaned.contains("## 9. NFR"));
    }

    #[test]
    fn repeated_sections_from_a_restarting_model_are_kept_once() {
        let raw = "# PRD\n\n## 1. Overview\nFirst copy.\n\n## 2. Goals\nGoals.\n\n## 1. Overview\nSecond copy.\n\n## 2. Goals\nAgain.\n\n## 3. Users\n- Staff\n";
        let cleaned = sanitize_prd_markdown(raw);
        assert_eq!(cleaned.matches("## 1.").count(), 1);
        assert_eq!(cleaned.matches("## 2.").count(), 1);
        assert!(cleaned.contains("First copy."));
        assert!(!cleaned.contains("Second copy."));
        assert!(cleaned.contains("## 3. Users"));
        // A heading-looking line inside a fence is left untouched.
        let fenced = "## 1. Overview\n```mermaid\nflowchart LR\n  A --> B\n```\n## 2. Goals\n```mermaid\nflowchart LR\n  X --> Y\n```";
        let cleaned = sanitize_prd_markdown(fenced);
        assert!(cleaned.contains("X --> Y"));
        assert_eq!(cleaned.matches("## 2.").count(), 1);
    }

    #[tokio::test]
    async fn free_tier_prd_quota_enforced_and_continue_does_not_increment() {
        use axum::body::{to_bytes, Body};
        use axum::http::header::{COOKIE, SET_COOKIE};
        use axum::http::{Request, StatusCode};
        use axum::routing::post as axum_post;
        use tower::ServiceExt;

        // Tiny local mock OpenAI SSE endpoint so generate_prd / continue_prd succeed end-to-end.
        let mock_app = axum::Router::new().route(
            "/chat/completions",
            axum_post(|| async {
                let sse = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"# Mock PRD\\n\\n## 1. Ringkasan\\nHello\\n\\n## 13. Glosarium\\n- KrafPRD\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                );
                (
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock_app).await;
        });

        let dir = std::env::temp_dir().join(format!("krafprd-quota-route-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool, crate::config::Config::from_env());
        let app = axum::Router::new()
            .nest(
                "/api",
                crate::routes::auth::router().merge(crate::routes::plan::router()),
            )
            .with_state(state.clone());

        // Register a Free Tier user.
        let reg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"email":"quota-user@example.com","password":"password123"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_res.status(), StatusCode::CREATED);
        let cookie = reg_res
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // Create an owned plan.
        let plan_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/create")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"idea":"Cafe POS","language":"en"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(plan_res.status(), StatusCode::OK);
        let plan_json: Value =
            serde_json::from_slice(&to_bytes(plan_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        let plan_id = plan_json["planId"].as_str().unwrap().to_string();

        let byom = json!({
            "useServerDefault": false,
            "provider": "custom",
            "protocol": "openai",
            "baseUrl": format!("http://{addr}"),
            "apiKey": "sk-test",
            "model": "gpt-test",
            "prdModel": "gpt-test"
        });

        // 1st PRD generation -> succeeds and increments prd_generations_used to 1.
        let g1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/generate")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"planId": plan_id, "byom": byom}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(g1.status(), StatusCode::OK);
        let _ = to_bytes(g1.into_body(), 1024 * 256).await.unwrap();

        let u1 = db::find_user_by_email(&state.pool, "quota-user@example.com")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(u1.prd_generations_used, 1);

        // continue_prd -> succeeds and does NOT increment prd_generations_used.
        let c1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/prd/continue")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(
                        json!({"planId": plan_id, "content": "# Mock PRD", "byom": byom}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(c1.status(), StatusCode::OK);
        let _ = to_bytes(c1.into_body(), 1024 * 256).await.unwrap();

        let u_after_cont = db::find_user_by_email(&state.pool, "quota-user@example.com")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(u_after_cont.prd_generations_used, 1);

        // 2nd PRD generation -> succeeds and increments prd_generations_used to 2 (default limit).
        let g2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/generate")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"planId": plan_id, "byom": byom}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(g2.status(), StatusCode::OK);
        let _ = to_bytes(g2.into_body(), 1024 * 256).await.unwrap();

        // 3rd PRD generation -> blocked with 402 + QUOTA_EXCEEDED.
        let g3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/generate")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"planId": plan_id, "byom": byom}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(g3.status(), StatusCode::PAYMENT_REQUIRED);
        let g3_json: Value =
            serde_json::from_slice(&to_bytes(g3.into_body(), 1024 * 64).await.unwrap()).unwrap();
        assert_eq!(g3_json["code"], "QUOTA_EXCEEDED");

        // Existing PRD remains readable and manually editable.
        let save_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/save-document")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(
                        json!({"planId": plan_id, "content": "# Edited PRD"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_res.status(), StatusCode::OK);

        // Upgrading user to active subscription unlocks PRD generation again.
        db::update_user_subscription(&state.pool, &u1.id, Some("cus_sub1"), "active", None)
            .await
            .unwrap();
        let g4 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/generate")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"planId": plan_id, "byom": byom}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(g4.status(), StatusCode::OK);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn chat_revise_rejects_empty_message_and_streams_revision_update() {
        use axum::body::{to_bytes, Body};
        use axum::http::header::{COOKIE, SET_COOKIE};
        use axum::http::{Request, StatusCode};
        use axum::routing::post as axum_post;
        use tower::ServiceExt;

        let mock_app = axum::Router::new().route(
            "/chat/completions",
            axum_post(|| async {
                let sse = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"# Revised PRD\\n\\n## 1. Gambaran Keseluruhan\\nUpdated with security.\\n\\n## 13. Glosarium\\n- KrafPRD\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                );
                ([(header::CONTENT_TYPE, "text/event-stream")], sse)
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock_app).await;
        });

        let dir = std::env::temp_dir().join(format!("krafprd-chat-test-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool, crate::config::Config::from_env());
        let app = axum::Router::new()
            .nest(
                "/api",
                crate::routes::auth::router().merge(crate::routes::plan::router()),
            )
            .with_state(state.clone());

        let reg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"email":"chat-user@example.com","password":"password123"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_res.status(), StatusCode::CREATED);
        let cookie = reg_res
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        let created = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/create")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(json!({"idea": "VPSDeck", "language": "ms"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::OK);
        let created_json: Value =
            serde_json::from_slice(&to_bytes(created.into_body(), 1024 * 64).await.unwrap()).unwrap();
        let plan_id = created_json["planId"].as_str().unwrap().to_string();
        db::save_document(&state.pool, &plan_id, "# Initial PRD").await.unwrap();

        let byom = json!({
            "useServerDefault": false,
            "provider": "custom",
            "protocol": "openai",
            "baseUrl": format!("http://{addr}"),
            "apiKey": "test-key",
            "model": "gpt-4o-mini"
        });

        // Empty user message is rejected with 400 Bad Request.
        let empty_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/chat")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(
                        json!({"planId": plan_id, "byom": byom, "messages": [{"role": "user", "content": "   "}]}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(empty_res.status(), StatusCode::BAD_REQUEST);

        // Valid chat revision streams finish event and persists messages + v2 doc.
        let ok_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/plan/chat")
                    .header("content-type", "application/json")
                    .header(COOKIE, &cookie)
                    .body(Body::from(
                        json!({
                            "planId": plan_id,
                            "byom": byom,
                            "messages": [{"role": "user", "content": "Tambah keselamatan"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_res.status(), StatusCode::OK);
        let sse_bytes = to_bytes(ok_res.into_body(), 1024 * 256).await.unwrap();
        let sse_text = String::from_utf8_lossy(&sse_bytes);
        assert!(sse_text.contains("\"type\":\"finish\""), "expected finish SSE event in: {sse_text}");
        assert!(sse_text.contains("data: [DONE]"), "expected [DONE] marker");

        let chat = db::list_chat(&state.pool, &plan_id).await.unwrap();
        assert_eq!(chat.len(), 2);
        assert_eq!(chat[0].role, "user");
        assert_eq!(chat[1].role, "assistant");

        let docs = db::list_documents(&state.pool, &plan_id).await.unwrap();
        assert_eq!(docs.len(), 2);

        state.pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
