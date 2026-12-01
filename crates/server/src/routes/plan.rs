use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::db::{self, NewTask, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::*;
use crate::prompts;
use crate::rag::{self, RagStage};
use crate::routes::{AppState, GenEvent};

pub fn router() -> Router<AppState> {
    // axum matches `{param}` routes greedily, so static paths must be
    // registered before `/plan/{id}` to avoid shadowing.
    Router::new()
        .route("/plan/create", post(create_plan))
        .route("/plan/list", get(list_plans))
        .route("/plan/questions", post(questions))
        .route("/plan/chat", post(chat_revise))
        .route("/plan/revise", post(revise))
        .route("/plan/save-document", post(save_document))
        .route("/plan/documents", get(list_documents))
        .route("/plan/generate", post(generate_prd))
        .route("/plan/prd/continue", post(continue_prd))
        .route("/plan/tech/recommend", post(recommend_tech))
        .route("/plan/roadmap/generate", post(generate_roadmap))
        .route("/plan/roadmap/status", get(roadmap_status))
        .route("/plan/generation/start", post(start_generation))
        .route("/plan/generation/stream", get(generation_stream))
        .route("/plan/generation/status", get(generation_status))
        .route("/plan/features/list", get(list_features))
        .route("/plan/features/generate", post(generate_features))
        .route("/plan/tasks/list", get(list_tasks))
        .route("/plan/tasks/generate", post(generate_tasks))
        .route("/plan/tasks/bulk-status", patch(bulk_status))
        .route("/plan/tasks/{task_id}/status", patch(task_status))
        .route("/plan/{id}/agent-handoff", get(agent_handoff))
        .route("/plan/{id}/agent-token", post(agent_token))
        .route("/plan/{id}/workspace", post(workspace))
        .route("/plan/{id}/rag", get(plan_rag_status))
        .route("/plan/{id}/web-rag", post(refresh_plan_web_rag))
        .route("/plan/{id}/attachments", post(add_attachment))
        .route(
            "/plan/{id}/attachments/{attachment_id}",
            delete(remove_attachment_by_id),
        )
        .route("/plan/{id}/roadmap", put(save_roadmap))
        .route(
            "/plan/{id}",
            get(get_plan).patch(patch_plan).delete(delete_plan),
        )
}

/* -------------------------------- helpers -------------------------------- */

const PLAN_NOT_FOUND: &str = "Plan not found / Pelan tidak ditemui";

fn msg(language: &str, ms: &str, en: &str) -> String {
    if language == "en" { en.into() } else { ms.into() }
}

fn fallback_title(language: &str) -> String {
    msg(language, "Produk Baharu", "New Product")
}

async fn require_plan(state: &AppState, plan_id: &str) -> AppResult<Plan> {
    db::get_plan(&state.pool, plan_id)
        .await?
        .ok_or_else(|| AppError::not_found(PLAN_NOT_FOUND))
}

fn with_roadmap(plan: &Plan) -> Value {
    let roadmap = plan.roadmap.clone().unwrap_or_default();
    json!({
        "status": if plan.status == "generating" { "running" } else { "ready" },
        "title": plan.title,
        "features": roadmap.features,
        "subFeatures": roadmap.sub_features,
        "error": Value::Null,
    })
}

async fn full_plan(state: &AppState, plan_id: &str) -> AppResult<Option<PlanPayload>> {
    let Some(plan) = db::get_plan(&state.pool, plan_id).await? else {
        return Ok(None);
    };

    let documents: Vec<DocumentVersion> = db::list_documents(&state.pool, plan_id)
        .await?
        .into_iter()
        .filter(|d| !d.content.trim().is_empty())
        .collect();

    let mut plan = plan;
    plan.generated_prd = documents.first().map(|d| d.content.clone());
    plan.versions = Some(documents.clone());

    Ok(Some(PlanPayload {
        plan,
        documents,
        chat_messages: db::list_chat(&state.pool, plan_id).await?,
        features: db::list_features(&state.pool, plan_id).await?,
        tasks: db::list_tasks(&state.pool, plan_id).await?,
        attachments: db::list_attachments(&state.pool, plan_id).await?,
    }))
}

async fn sync_plan_model_meta(
    state: &AppState,
    plan_id: &str,
    byom: &Option<ByomConfig>,
    use_prd_model: bool,
) -> AppResult<()> {
    let resolved = llm::resolve_llm_config(byom, &state.config.llm, use_prd_model);
    if !resolved.model.is_empty() {
        db::update_plan(
            &state.pool,
            plan_id,
            PlanPatch {
                model_provider: Some(resolved.provider.clone()),
                model_name: Some(resolved.model.clone()),
                ..Default::default()
            },
        )
        .await?;
    }
    if let Some(meta) = llm::sanitize_active_model(byom) {
        db::set_setting(&state.pool, "active_llm", &meta).await?;
    }
    Ok(())
}

fn match_roadmap_feature_name<'a>(features: &'a [Feature], candidate: &str) -> Option<&'a str> {
    let clean = candidate.trim();
    if clean.is_empty() {
        return None;
    }
    if let Some(f) = features.iter().find(|f| f.name.trim() == clean) {
        return Some(f.name.as_str());
    }
    let lower = clean.to_lowercase();
    if let Some(f) = features.iter().find(|f| f.name.trim().to_lowercase() == lower) {
        return Some(f.name.as_str());
    }
    let stripped_lower = strip_feature_code(clean).to_lowercase();
    if !stripped_lower.is_empty() {
        if let Some(f) = features
            .iter()
            .find(|f| strip_feature_code(&f.name).to_lowercase() == stripped_lower)
        {
            return Some(f.name.as_str());
        }
    }
    if let Some(idx) = parse_feature_code_index(clean).or_else(|| {
        let first = clean.split([':', '-', '—', '.', ' ']).next().unwrap_or("");
        parse_feature_code_index(first)
    }) {
        if let Some(f) = features.get(idx) {
            return Some(f.name.as_str());
        }
    }
    if stripped_lower.chars().count() >= 5 {
        if let Some(f) = features.iter().find(|f| {
            let fl = strip_feature_code(&f.name).to_lowercase();
            fl.contains(&stripped_lower) || stripped_lower.contains(&fl)
        }) {
            return Some(f.name.as_str());
        }
    }
    None
}

fn normalize_roadmap_payload(input: &Value, fallback: &str) -> Roadmap {
    let raw_features = input
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let raw_subs = input
        .get("subFeatures")
        .or_else(|| input.get("sub_features"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut features = Vec::new();
    let mut valid_names: HashSet<String> = HashSet::new();
    let mut nested_subs: Vec<Value> = Vec::new();
    for feature in raw_features {
        let name = feature
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || valid_names.contains(&name) {
            continue;
        }
        valid_names.insert(name.clone());
        if let Some(subs) = feature
            .get("subFeatures")
            .or_else(|| feature.get("sub_features"))
            .and_then(Value::as_array)
        {
            for s in subs {
                let mut obj = s.clone();
                if let Some(map) = obj.as_object_mut() {
                    map.entry("parentName").or_insert_with(|| json!(name));
                }
                nested_subs.push(obj);
            }
        }
        features.push(Feature {
            id: Some(
                feature
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(db::new_id),
            ),
            name,
            summary: feature
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }

    let mut sub_features = Vec::new();
    for sub in raw_subs.into_iter().chain(nested_subs) {
        let name = sub
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let raw_parent = sub
            .get("parentName")
            .or_else(|| sub.get("parent_name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(canonical_parent) = match_roadmap_feature_name(&features, raw_parent) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        sub_features.push(SubFeature {
            id: Some(
                sub.get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(db::new_id),
            ),
            name,
            summary: sub
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            parent_name: canonical_parent.to_string(),
        });
    }

    Roadmap {
        title: input
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
            .into_non_empty()
            .unwrap_or_else(|| fallback.to_string()),
        features,
        sub_features,
    }
}

trait NonEmpty {
    fn into_non_empty(self) -> Option<String>;
}

impl NonEmpty for String {
    fn into_non_empty(self) -> Option<String> {
        if self.trim().is_empty() {
            None
        } else {
            Some(self)
        }
    }
}

fn strip_feature_code(input: &str) -> &str {
    let trimmed = input.trim();
    let rest = if let Some(after_f) = trimmed.strip_prefix('F').or_else(|| trimmed.strip_prefix('f')) {
        let digits = after_f.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            let tail = &after_f[digits..];
            tail.trim_start_matches([':', '-', '—', '.', ' '])
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    rest.trim()
}

fn parse_feature_code_index(token: &str) -> Option<usize> {
    let clean = token.trim().trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let after_f = clean.strip_prefix('F').or_else(|| clean.strip_prefix('f'))?;
    if after_f.is_empty() || !after_f.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    after_f.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
}

fn find_feature_code_in_text(text: &str) -> Option<usize> {
    for raw in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if let Some(idx) = parse_feature_code_index(raw) {
            return Some(idx);
        }
    }
    None
}

fn match_feature_by_label(top_features: &[GeneratedFeature], candidate: &str) -> Option<String> {
    let clean = candidate.trim();
    if clean.is_empty() {
        return None;
    }
    if let Some(found) = top_features.iter().find(|f| f.name.trim() == clean) {
        return Some(found.id.clone());
    }
    let lower = clean.to_lowercase();
    if let Some(found) = top_features.iter().find(|f| f.name.trim().to_lowercase() == lower) {
        return Some(found.id.clone());
    }
    let stripped_lower = strip_feature_code(clean).to_lowercase();
    if !stripped_lower.is_empty() {
        if let Some(found) = top_features
            .iter()
            .find(|f| strip_feature_code(&f.name).to_lowercase() == stripped_lower)
        {
            return Some(found.id.clone());
        }
    }
    if let Some(idx) = parse_feature_code_index(clean) {
        if let Some(found) = top_features.get(idx) {
            return Some(found.id.clone());
        }
    }
    let first_token = clean.split([':', '-', '—', '.', ' ']).next().unwrap_or("");
    if let Some(idx) = parse_feature_code_index(first_token) {
        if let Some(found) = top_features.get(idx) {
            return Some(found.id.clone());
        }
    }
    if stripped_lower.chars().count() >= 5 {
        if let Some(found) = top_features.iter().find(|f| {
            let fl = strip_feature_code(&f.name).to_lowercase();
            fl.contains(&stripped_lower) || stripped_lower.contains(&fl)
        }) {
            return Some(found.id.clone());
        }
    }
    None
}

fn resolve_task_feature_id(
    top_features: &[GeneratedFeature],
    roadmap: Option<&Roadmap>,
    feature_name: Option<&str>,
    sub_feature_name: Option<&str>,
    description: Option<&str>,
) -> Option<String> {
    if top_features.is_empty() {
        return None;
    }
    if let Some(name) = feature_name {
        if let Some(id) = match_feature_by_label(top_features, name) {
            return Some(id);
        }
    }
    let bracket_sub = description.and_then(|d| {
        let rest = d.trim_start().strip_prefix('[')?;
        let end = rest.find(']')?;
        let inside = rest[..end].trim();
        (!inside.is_empty()).then_some(inside)
    });
    for sub_candidate in [sub_feature_name, bracket_sub].into_iter().flatten() {
        let sub_lower = sub_candidate.trim().to_lowercase();
        if sub_lower.is_empty() {
            continue;
        }
        if let Some(rm) = roadmap {
            if let Some(sub) = rm.sub_features.iter().find(|s| {
                let sn = s.name.trim().to_lowercase();
                sn == sub_lower || sn.contains(&sub_lower) || sub_lower.contains(&sn)
            }) {
                if let Some(id) = match_feature_by_label(top_features, &sub.parent_name) {
                    return Some(id);
                }
            }
        }
    }
    if let Some(desc) = description {
        if let Some(idx) = find_feature_code_in_text(desc) {
            if let Some(found) = top_features.get(idx) {
                return Some(found.id.clone());
            }
        }
    }
    None
}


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

fn escape_mermaid_label(input: &str) -> String {
    input
        .replace('"', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

fn build_roadmap_mermaid(title: &str, roadmap: &Option<Roadmap>) -> String {
    let Some(roadmap) = roadmap else {
        return String::new();
    };
    if roadmap.features.is_empty() {
        return String::new();
    }

    let mut lines = vec![
        "flowchart LR".to_string(),
        format!(
            "  ROOT[\"{}\"]",
            escape_mermaid_label(if title.is_empty() { "Product" } else { title })
        ),
    ];

    for (idx, feature) in roadmap.features.iter().enumerate() {
        let f_id = format!("F{}", idx + 1);
        lines.push(format!(
            "  {f_id}[\"F{}: {}\"]",
            idx + 1,
            escape_mermaid_label(&feature.name)
        ));
        lines.push(format!("  ROOT --> {f_id}"));
        for (s_idx, sub) in roadmap
            .sub_features
            .iter()
            .filter(|s| s.parent_name == feature.name)
            .enumerate()
        {
            let s_id = format!("{f_id}_{}", s_idx + 1);
            lines.push(format!(
                "  {s_id}[\"{}\"]",
                escape_mermaid_label(&sub.name)
            ));
            lines.push(format!("  {f_id} --> {s_id}"));
        }
    }
    lines.join("\n")
}

/* -------------------------------- create --------------------------------- */

async fn create_plan(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let byom: Option<ByomConfig> = body
        .get("byom")
        .filter(|v| !v.is_null())
        .cloned()
        .map(serde_json::from_value)
        .transpose()?;

    let resolved = llm::resolve_llm_config(&byom, &state.config.llm, false);
    if let Some(meta) = llm::sanitize_active_model(&byom) {
        db::set_setting(&state.pool, "active_llm", &meta).await?;
    }

    let plan = db::create_plan(
        &state.pool,
        body.get("idea").and_then(Value::as_str).unwrap_or(""),
        body.get("language").and_then(Value::as_str).unwrap_or("ms"),
        Some(&resolved.provider),
        Some(&resolved.model),
    )
    .await?;

    if body.get("templateSlug").and_then(Value::as_str).is_some() {
        db::update_plan(
            &state.pool,
            &plan.id,
            PlanPatch {
                status: Some("draft".into()),
                ..Default::default()
            },
        )
        .await?;
    }

    Ok(Json(json!({ "planId": plan.id })))
}

async fn list_plans(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let plans = db::list_plans(&state.pool).await?;
    let summaries: Vec<PlanSummary> = plans
        .into_iter()
        .map(|p| PlanSummary {
            title: p.title.clone().unwrap_or_else(|| {
                p.idea.chars().take(72).collect()
            }),
            idea: p.idea.chars().take(140).collect(),
            id: p.id,
            status: p.status,
            step: p.step,
            language: p.language,
            model_provider: p.model_provider,
            model_name: p.model_name,
            created_at: p.created_at,
            updated_at: p.updated_at,
        })
        .collect();
    Ok(Json(json!({ "plans": summaries })))
}

/* --------------------------- questions / tech ---------------------------- */

fn normalize_question_items(raw: Option<&Vec<Value>>, existing_ids: &HashSet<String>, max_items: usize) -> Vec<Value> {
    let allowed: HashSet<&str> = ["users", "workflow", "data", "integrations", "constraints"]
        .into_iter()
        .collect();
    let mut seen_ids = existing_ids.clone();
    let mut out = Vec::new();

    for (idx, q) in raw.into_iter().flatten().enumerate() {
        if out.len() >= max_items {
            break;
        }
        let Some(question_text) = q
            .get("question")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.chars().count() >= 6)
        else {
            continue;
        };

        let mut id = q
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("q-{}", idx + 1));
        if seen_ids.contains(&id) {
            id = format!("{id}-{}", existing_ids.len() + idx + 1);
        }
        seen_ids.insert(id.clone());

        let category = q
            .get("category")
            .and_then(Value::as_str)
            .filter(|c| allowed.contains(c));
        let rationale = q
            .get("rationale")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty());

        let cleaned_options: Vec<Value> = q
            .get("options")
            .and_then(Value::as_array)
            .map(|opts| {
                opts.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|opt| {
                        !opt.is_empty()
                            && !opt.eq_ignore_ascii_case("other")
                            && !opt.eq_ignore_ascii_case("+ other")
                            && !opt.eq_ignore_ascii_case("lain-lain")
                            && !opt.eq_ignore_ascii_case("+ lain-lain")
                    })
                    .map(|opt| Value::String(opt.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let requested_kind = q
            .get("type")
            .and_then(Value::as_str)
            .filter(|t| ["text", "single_choice", "multi_choice"].contains(t))
            .unwrap_or("text");
        // Never emit a choice question without at least 2 concrete options.
        let kind = if (requested_kind == "single_choice" || requested_kind == "multi_choice")
            && cleaned_options.len() < 2
        {
            "text"
        } else {
            requested_kind
        };

        let mut obj = json!({
            "id": id,
            "question": question_text,
            "type": kind,
            "required": q.get("required").and_then(Value::as_bool).unwrap_or(false),
        });
        if let Some(category) = category {
            obj["category"] = json!(category);
        }
        if let Some(rationale) = rationale {
            obj["rationale"] = json!(rationale);
        }
        if kind != "text" && !cleaned_options.is_empty() {
            obj["options"] = Value::Array(cleaned_options);
        }
        out.push(obj);
    }

    out
}

async fn questions(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let follow_up = body.get("followUp").and_then(Value::as_bool).unwrap_or(false);
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    llm::assert_ready(&cfg)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack = rag::retrieve_for_stage(
        &state.pool,
        &plan,
        &attachments,
        if follow_up {
            RagStage::FollowUpQuestions
        } else {
            RagStage::Questions
        },
        None,
    )
    .await?;

    let prompt = if follow_up && !plan.question_answers.questions.is_empty() {
        prompts::followup_questions_prompt(&plan, &rag_pack)
    } else {
        prompts::questions_prompt(&plan, &rag_pack)
    };
    let data = llm::complete_json(&prompt, &cfg, 0.25, 6144).await?;

    let (merged_questions, preserved_answers) = if follow_up && !plan.question_answers.questions.is_empty() {
        let existing_ids: HashSet<String> = plan
            .question_answers
            .questions
            .iter()
            .map(|q| q.id.clone())
            .collect();
        let added = normalize_question_items(data.get("questions").and_then(Value::as_array), &existing_ids, 4);
        let mut list: Vec<Value> = plan
            .question_answers
            .questions
            .iter()
            .filter_map(|q| serde_json::to_value(q).ok())
            .collect();
        list.extend(added);
        (list, plan.question_answers.answers.clone())
    } else {
        let fresh = normalize_question_items(
            data.get("questions").and_then(Value::as_array),
            &HashSet::new(),
            9,
        );
        (fresh, HashMap::new())
    };

    db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            question_answers: Some(QuestionAnswers {
                questions: serde_json::from_value(Value::Array(merged_questions.clone())).unwrap_or_default(),
                answers: preserved_answers,
            }),
            ..Default::default()
        },
    )
    .await?;

    Ok(Json(json!({
        "questions": merged_questions,
        "ragMeta": {
            "retrievedChunks": rag_pack.total_retrieved(),
            "indexedChunks": rag_pack.total_indexed_chunks,
            "detectedDomains": rag_pack.detected_domains,
            "webSources": rag_pack.web_sources,
        }
    })))
}

async fn recommend_tech(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack =
        rag::retrieve_for_stage(&state.pool, &plan, &attachments, RagStage::Tech, None).await?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let data = llm::complete_json(
        &prompts::recommend_tech_prompt(&plan, &rag_pack),
        &cfg,
        0.25,
        4096,
    )
    .await?;

    let field = |key: &str| {
        let raw = data
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if raw.eq_ignore_ascii_case("null") || raw.eq_ignore_ascii_case("undefined") {
            String::new()
        } else {
            raw.to_string()
        }
    };
    Ok(Json(json!({
        "frontend": field("frontend"),
        "backend": field("backend"),
        "database": field("database"),
        "deployment": field("deployment"),
        "rationale": field("rationale"),
    })))
}

/* ------------------------------- roadmap --------------------------------- */

async fn generate_roadmap(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    llm::assert_ready(&cfg)?;

    db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            status: Some("generating".into()),
            ..Default::default()
        },
    )
    .await?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack =
        rag::retrieve_for_stage(&state.pool, &plan, &attachments, RagStage::Roadmap, None).await?;
    let fallback = plan
        .title
        .clone()
        .unwrap_or_else(|| fallback_title(&plan.language));

    match llm::complete_json(
        &prompts::roadmap_prompt(&plan, &rag_pack),
        &cfg,
        0.25,
        8192,
    )
    .await
    {
        Ok(data) => {
            let mut roadmap = normalize_roadmap_payload(&data, &fallback);
            if roadmap.features.is_empty() {
                let err_msg = msg(
                    &plan.language,
                    "Model tidak mengembalikan sebarang ciri utama untuk peta ciri. Sila klik Jana Semula atau semak model AI anda.",
                    "Model returned no core features for the blueprint. Please click Regenerate or check your AI model.",
                );
                let _ = db::update_plan(
                    &state.pool,
                    &plan.id,
                    PlanPatch {
                        status: Some(if plan.roadmap.is_some() { "ready" } else { "error" }.into()),
                        ..Default::default()
                    },
                )
                .await;
                return Err(AppError::upstream(err_msg).with_code("EMPTY_ROADMAP"));
            }

            // Guarantee every core feature has concrete sub-features even if an
            // upstream model omitted nested subFeatures on later features.
            let missing: Vec<Feature> = roadmap
                .features
                .iter()
                .filter(|f| {
                    !roadmap
                        .sub_features
                        .iter()
                        .any(|s| s.parent_name == f.name)
                })
                .cloned()
                .collect();
            if !missing.is_empty() {
                if let Ok(backfill) = llm::complete_json(
                    &prompts::roadmap_subfeatures_backfill_prompt(&plan, &missing),
                    &cfg,
                    0.25,
                    6144,
                )
                .await
                {
                    if let Some(items) = backfill.get("items").and_then(Value::as_array) {
                        for entry in items {
                            let raw_parent = entry
                                .get("parentName")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let Some(canonical_parent) =
                                match_roadmap_feature_name(&roadmap.features, raw_parent)
                                    .map(str::to_string)
                            else {
                                continue;
                            };
                            if let Some(subs) = entry.get("subFeatures").and_then(Value::as_array) {
                                for sub in subs {
                                    let name = sub
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .trim()
                                        .to_string();
                                    if name.is_empty() {
                                        continue;
                                    }
                                    roadmap.sub_features.push(SubFeature {
                                        id: Some(db::new_id()),
                                        name,
                                        summary: sub
                                            .get("summary")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .trim()
                                            .to_string(),
                                        parent_name: canonical_parent.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }

            let saved = db::update_plan(
                &state.pool,
                &plan.id,
                PlanPatch {
                    roadmap: Some(roadmap.clone()),
                    status: Some("ready".into()),
                    title: Some(roadmap.title.clone()),
                    ..Default::default()
                },
            )
            .await?
            .ok_or_else(|| AppError::not_found(PLAN_NOT_FOUND))?;
            db::sync_roadmap_features(&state.pool, &plan.id, &roadmap).await?;
            let _ = rag::sync_plan_index(&state.pool, &saved, &attachments, None).await;
            Ok(Json(with_roadmap(&saved)).into_response())
        }
        Err(err) => {
            db::update_plan(
                &state.pool,
                &plan.id,
                PlanPatch {
                    status: Some(if plan.roadmap.is_some() { "ready" } else { "error" }.into()),
                    ..Default::default()
                },
            )
            .await?;
            let status = err.status;
            let mut payload = json!({
                "status": "error",
                "error": err.message,
                "title": Value::Null,
                "features": [],
                "subFeatures": [],
            });
            if let Some(code) = err.code {
                payload["code"] = json!(code);
            }
            Ok((status, Json(payload)).into_response())
        }
    }
}

async fn roadmap_status(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, query.get("planId").map(String::as_str).unwrap_or("")).await?;
    if plan.roadmap.is_none() {
        return Ok(Json(json!({
            "status": "idle",
            "title": Value::Null,
            "features": [],
            "subFeatures": [],
        })));
    }
    Ok(Json(with_roadmap(&plan)))
}

async fn save_roadmap(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;

    let prev_features = db::list_features(&state.pool, &plan.id)
        .await?
        .into_iter()
        .filter(|f| f.parent_id.is_none())
        .collect::<Vec<_>>();
    let prev_name_by_id: HashMap<String, String> = prev_features
        .into_iter()
        .map(|f| (f.id, f.name))
        .collect();

    let fallback = plan
        .title
        .clone()
        .unwrap_or_else(|| fallback_title(&plan.language));
    let roadmap = normalize_roadmap_payload(&body, &fallback);

    let saved = db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            roadmap: Some(roadmap.clone()),
            title: Some(roadmap.title.clone()),
            ..Default::default()
        },
    )
    .await?
    .ok_or_else(|| AppError::not_found(PLAN_NOT_FOUND))?;

    let synced = db::sync_roadmap_features(&state.pool, &plan.id, &roadmap).await?;

    // Preserve task -> feature linkage across feature edits/renames.
    let existing_tasks = db::list_tasks(&state.pool, &plan.id).await?;
    if !existing_tasks.is_empty() {
        let new_top: Vec<_> = synced
            .iter()
            .filter(|f| f.parent_id.is_none())
            .cloned()
            .collect();
        let new_by_id: HashSet<String> = new_top.iter().map(|f| f.id.clone()).collect();
        let new_by_name: HashMap<String, String> = new_top
            .iter()
            .map(|f| (f.name.trim().to_lowercase(), f.id.clone()))
            .collect();

        let remapped: Vec<NewTask> = existing_tasks
            .into_iter()
            .map(|t| {
                let mut next_feature = t
                    .feature_id
                    .clone()
                    .filter(|id| new_by_id.contains(id));
                if next_feature.is_none() {
                    if let Some(old_id) = t.feature_id.as_deref() {
                        if let Some(old_name) = prev_name_by_id.get(old_id) {
                            next_feature = new_by_name.get(&old_name.trim().to_lowercase()).cloned();
                        }
                    }
                }
                NewTask {
                    id: Some(t.id),
                    feature_id: next_feature,
                    title: t.title,
                    description: t.description,
                    status: Some(t.status),
                }
            })
            .collect();

        db::replace_tasks(&state.pool, &plan.id, &remapped).await?;
        broadcast_tasks(&state, &plan.id).await?;
    }

    let tasks = db::list_tasks(&state.pool, &plan.id).await?;
    Ok(Json(json!({
        "roadmap": saved.roadmap,
        "title": saved.title,
        "features": synced,
        "tasks": tasks,
    })))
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

async fn generate_prd(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    llm::assert_ready(&cfg)?;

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
    let rag_pack =
        rag::retrieve_for_stage(&state.pool, &plan, &attachments, RagStage::Prd, None).await?;
    let base_messages = prompts::prd_prompt(&plan, &attachments, &rag_pack);
    let phase1_messages = prompts::prd_prompt_phase1(&plan, &attachments, &rag_pack);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_attachments = attachments.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut p1_sink = move |delta: &str| {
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
                    let mut p2_sink = move |delta: &str| {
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
            Err(err) => Err(err),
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

    let stream = async_stream::stream! {
        while let Some(chunk) = rx.recv().await {
            yield Ok::<Bytes, Infallible>(Bytes::from(chunk));
        }
    };

    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-transform"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

async fn continue_prd(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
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
    let rag_pack =
        rag::retrieve_for_stage(&state.pool, &plan, &attachments, RagStage::Prd, None).await?;
    let messages = prompts::prd_prompt(&plan, &attachments, &rag_pack);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_attachments = attachments.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut sink = move |delta: &str| {
            let _ = delta_tx.send(delta.to_string());
        };

        let result =
            llm::continue_stream(&messages, &task_cfg, 0.4, 8192, &existing, &mut sink).await;
        drop(sink);

        match result {
            Ok(text) => {
                let full = sanitize_prd_markdown(&text);
                if full.trim().len() <= existing.trim().len() + 8 {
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

    let stream = async_stream::stream! {
        while let Some(chunk) = rx.recv().await {
            yield Ok::<Bytes, Infallible>(Bytes::from(chunk));
        }
    };

    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-transform"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

/* ------------------------------ chat revise ------------------------------ */

async fn chat_revise(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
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
        while let Some(chunk) = rx.recv().await {
            yield Ok::<Bytes, Infallible>(Bytes::from(chunk));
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

async fn revise(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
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

async fn save_document(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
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

async fn list_documents(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let documents =
        db::list_documents(&state.pool, query.get("planId").map(String::as_str).unwrap_or(""))
            .await?;
    Ok(Json(json!({ "documents": documents })))
}

/* -------------------------- feature/task generation ---------------------- */

async fn start_generation(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    llm::assert_ready(&cfg)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let total = plan
        .roadmap
        .as_ref()
        .map(|r| r.features.len() as i64)
        .unwrap_or(0);

    let job = json!({
        "id": db::new_id(),
        "planId": plan.id,
        "status": "running",
        "doneFeatures": 0,
        "totalFeatures": total,
        "error": Value::Null,
        "steps": [
            { "label": msg(&plan.language, "Menyusun PRD", "Drafting PRD"), "state": "done" },
            { "label": msg(&plan.language, "Menyusun ciri & sub-ciri", "Structuring features & sub-features"), "state": "done" },
            { "label": msg(&plan.language, "Menjana senarai tugas pelaksanaan", "Generating implementation tasks"), "state": "running" },
        ],
    });

    state.set_job(&plan.id, job.clone());
    let job_id = job
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let task_state = state.clone();
    let task_plan = plan.clone();
    tokio::spawn(async move {
        let result = generate_tasks_inner(&task_state, &task_plan, &byom).await;
        let mut job = task_state
            .job(&task_plan.id)
            .unwrap_or_else(|| json!({ "planId": task_plan.id }));

        match result {
            Ok(_) => {
                job["status"] = json!("done");
                job["doneFeatures"] = json!(job.get("totalFeatures").and_then(Value::as_i64).unwrap_or(0));
                if let Some(steps) = job.get_mut("steps").and_then(Value::as_array_mut) {
                    if let Some(step) = steps.get_mut(2) {
                        step["state"] = json!("done");
                    }
                }
            }
            Err(err) => {
                job["status"] = json!("error");
                job["error"] = json!(err.message);
                if let Some(steps) = job.get_mut("steps").and_then(Value::as_array_mut) {
                    if let Some(step) = steps.get_mut(2) {
                        step["state"] = json!("error");
                    }
                }
            }
        }

        task_state.set_job(&task_plan.id, job.clone());
        task_state.broadcast(&task_plan.id, GenEvent::Job(job));
        let _ = broadcast_tasks(&task_state, &task_plan.id).await;
    });

    Ok(Json(json!({ "jobId": job_id, "status": "running" })))
}

async fn generate_tasks_inner(
    state: &AppState,
    plan: &Plan,
    byom: &Option<ByomConfig>,
) -> AppResult<Vec<GeneratedTask>> {
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Tasks,
        None,
    )
    .await?;

    let cfg = llm::resolve_llm_config(byom, &state.config.llm, false);

    let mut top_features: Vec<GeneratedFeature> = db::list_features(&state.pool, &plan.id)
        .await?
        .into_iter()
        .filter(|f| f.parent_id.is_none())
        .collect();
    if top_features.is_empty() {
        if let Some(roadmap) = plan.roadmap.as_ref() {
            if !roadmap.features.is_empty() {
                top_features = db::sync_roadmap_features(&state.pool, &plan.id, roadmap)
                    .await?
                    .into_iter()
                    .filter(|f| f.parent_id.is_none())
                    .collect();
            }
        }
    }

    // One model call per roadmap feature: the blocking call is no longer a
    // single 30s black box, and every finished feature bumps the job so the
    // client can show real progress. Falls back to one whole-plan call when the
    // roadmap is empty.
    let feature_names: Vec<String> = plan
        .roadmap
        .as_ref()
        .map(|r| r.features.iter().map(|f| f.name.clone()).collect())
        .unwrap_or_default();

    let mut new_tasks: Vec<NewTask> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for (index, only) in feature_names.iter().enumerate() {
        let data = match llm::complete_json(
            &prompts::tasks_prompt_for(&plan_with_prd, &rag_pack, Some(only)),
            &cfg,
            0.25,
            8192,
        )
        .await
        {
            Ok(data) => data,
            Err(err) => {
                failures.push(format!("{only}: {}", err.message));
                continue;
            }
        };

        new_tasks.extend(
            data.get("tasks")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|task| {
                    let title = task.get("title").and_then(Value::as_str)?.trim().to_string();
                    if title.is_empty() {
                        return None;
                    }
                    let sub_name = task.get("subFeatureName").and_then(Value::as_str);
                    let description = task
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(|desc| match sub_name {
                            Some(sub) if !sub.trim().is_empty() => {
                                format!("[{}] {}", sub.trim(), desc).trim().to_string()
                            }
                            _ => desc.to_string(),
                        });
                    let feature_id = resolve_task_feature_id(
                        &top_features,
                        plan.roadmap.as_ref(),
                        task
                            .get("featureName")
                            .and_then(Value::as_str)
                            .or(Some(only.as_str())),
                        sub_name,
                        description.as_deref(),
                    );
                    Some(NewTask {
                        id: None,
                        feature_id,
                        title,
                        description,
                        status: None,
                    })
                }),
        );

        if let Some(mut job) = state.job(&plan.id) {
            job["doneFeatures"] = json!(index as i64 + 1);
            state.set_job(&plan.id, job.clone());
            state.broadcast(&plan.id, GenEvent::Job(job));
        }
    }

    if !feature_names.is_empty()
        && new_tasks.is_empty()
        && !failures.is_empty()
    {
        return Err(AppError::upstream(failures.join(" | ")).with_code("EMPTY_TASKS"));
    }

    if new_tasks.is_empty() {
        return Err(AppError::upstream(msg(
            &plan.language,
            "Model tidak mengembalikan sebarang tugas pelaksanaan. Tugas sedia ada dikekalkan — sila cuba jana semula atau semak tetapan model AI.",
            "Model returned no implementation tasks. Existing tasks were preserved — please retry or check your AI model settings.",
        ))
        .with_code("EMPTY_TASKS"));
    }

    db::replace_tasks(&state.pool, &plan.id, &new_tasks).await?;
    db::list_tasks(&state.pool, &plan.id).await
}

async fn broadcast_tasks(state: &AppState, plan_id: &str) -> AppResult<()> {
    let tasks = db::list_tasks(&state.pool, plan_id).await?;
    state.broadcast(plan_id, GenEvent::Tasks(json!({ "tasks": tasks })));
    Ok(())
}

async fn generation_stream(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let plan_id = query.get("planId").cloned().unwrap_or_default();
    let sender = state.sender_for(&plan_id);
    // Subscribe before snapshotting `current` so no transition is missed between them.
    let mut receiver = sender.subscribe();
    let current = state.job(&plan_id);
    let initial_tasks = if current
        .as_ref()
        .and_then(|j| j.get("status").and_then(Value::as_str))
        == Some("done")
    {
        db::list_tasks(&state.pool, &plan_id).await.ok()
    } else {
        None
    };

    let stream = async_stream::stream! {
        if let Some(job) = current {
            yield Ok::<_, Infallible>(Event::default().event("job").data(job.to_string()));
        }
        if let Some(tasks) = initial_tasks {
            yield Ok(Event::default().event("tasks").data(json!({ "tasks": tasks }).to_string()));
        }
        loop {
            match receiver.recv().await {
                Ok(GenEvent::Job(job)) => {
                    yield Ok(Event::default().event("job").data(job.to_string()));
                }
                Ok(GenEvent::Tasks(tasks)) => {
                    yield Ok(Event::default().event("tasks").data(tasks.to_string()));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    };

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}

async fn generation_status(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    let plan_id = query.get("planId").map(String::as_str).unwrap_or("");
    Json(state.job(plan_id).unwrap_or_else(|| json!({ "status": "idle" })))
}

/* ------------------------------- features -------------------------------- */

async fn list_features(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let features =
        db::list_features(&state.pool, query.get("planId").map(String::as_str).unwrap_or(""))
            .await?;
    Ok(Json(json!({ "features": features })))
}

async fn generate_features(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let rag_pack =
        rag::retrieve_for_stage(&state.pool, &plan, &attachments, RagStage::Roadmap, None).await?;
    let data = llm::complete_json(
        &prompts::roadmap_prompt(&plan, &rag_pack),
        &cfg,
        0.25,
        8192,
    )
    .await?;

    let rows: Vec<(Option<String>, Option<String>, String, Option<String>)> = data
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| {
            let name = f.get("name").and_then(Value::as_str)?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some((
                None,
                None,
                name,
                f.get("summary")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            ))
        })
        .collect();

    db::replace_features(&state.pool, &plan.id, &rows).await?;
    let features = db::list_features(&state.pool, &plan.id).await?;
    Ok(Json(json!({ "features": features })))
}

/* --------------------------------- tasks --------------------------------- */

async fn list_tasks(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let tasks = db::list_tasks(&state.pool, query.get("planId").map(String::as_str).unwrap_or(""))
        .await?;
    Ok(Json(json!({ "tasks": tasks })))
}

async fn generate_tasks(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let tasks = generate_tasks_inner(&state, &plan, &byom).await?;
    broadcast_tasks(&state, &plan.id).await?;
    Ok(Json(json!({ "tasks": tasks })))
}

fn normalize_task_status(raw: &str) -> AppResult<&'static str> {
    match raw.trim() {
        "todo" => Ok("todo"),
        "in_progress" => Ok("in_progress"),
        "done" => Ok("done"),
        other => Err(AppError::bad_request(format!(
            "Invalid task status: \"{other}\" (expected todo, in_progress, or done)"
        ))),
    }
}

async fn bulk_status(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let status = normalize_task_status(body.get("status").and_then(Value::as_str).unwrap_or("todo"))?;
    let ids: Option<HashSet<String>> = body.get("ids").and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    });

    for task in db::list_tasks(&state.pool, plan_id).await? {
        if ids.as_ref().map(|set| set.contains(&task.id)).unwrap_or(true) {
            db::set_task_status(&state.pool, &task.id, status).await?;
        }
    }

    broadcast_tasks(&state, plan_id).await?;
    let tasks = db::list_tasks(&state.pool, plan_id).await?;
    Ok(Json(json!({ "tasks": tasks })))
}

async fn task_status(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let status = normalize_task_status(body.get("status").and_then(Value::as_str).unwrap_or("todo"))?;
    let Some(task) = db::set_task_status(&state.pool, &task_id, status).await? else {
        return Err(AppError::not_found(
            "Task not found / Tugas tidak ditemui",
        ));
    };
    broadcast_tasks(&state, &task.plan_id).await?;
    Ok(Json(json!({ "task": task })))
}

/* ----------------------------- agent handoff ----------------------------- */

async fn agent_handoff(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let plan = require_plan(&state, &plan_id).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let features = db::list_features(&state.pool, &plan.id).await?;
    let feature_map: HashMap<String, String> =
        features.into_iter().map(|f| (f.id, f.name)).collect();
    let tasks = db::list_tasks(&state.pool, &plan.id).await?;
    let include_context7 = query.get("context7").map(|v| v != "0").unwrap_or(true);

    // Paid access: either a valid token from a purchase, or a recorded entitlement.
    let paid = match query.get("token").map(String::as_str).filter(|t| !t.is_empty()) {
        Some(token) => matches!(
            db::resolve_access_token(&state.pool, token, "handoff").await?,
            Some(owner) if owner == plan.id
        ),
        None => db::has_entitlement(&state.pool, &plan.id, "handoff").await?
            || db::has_entitlement(&state.pool, &plan.id, "both").await?,
    };
    let en = plan.language == "en";
    if !paid {
        return Ok(([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], handoff_preview(&plan, &tasks, en)).into_response());
    }
    let _ = include_context7;

    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8787");
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let origin = format!("{scheme}://{host}");

    let stack_items: Vec<String> = [
        ("frontend", &plan.tech_stack.frontend),
        ("backend", &plan.tech_stack.backend),
        ("database", &plan.tech_stack.database),
        ("deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();

    let title = plan.title.clone().unwrap_or_else(|| "Project".into());
    let blueprint = build_roadmap_mermaid(&title, &plan.roadmap);

    let context7_lines: Vec<String> = if include_context7 {
        let mut lines = vec![
            if en {
                "## Context7 Documentation Skill (Auto-Enabled)".to_string()
            } else {
                "## Kemahiran Dokumentasi Context7 (Aktif Automatik)".to_string()
            },
            if en {
                "Before implementing any library/framework API, ALWAYS invoke the `context7` MCP tool (`resolve-library-id` -> `query-docs`) to fetch up-to-date official documentation and examples for the stack above.".to_string()
            } else {
                "Sebelum melaksanakan sebarang kod atau API rangka kerja, SENTIASA gunakan alat MCP `context7` (`resolve-library-id` -> `query-docs`) untuk mendapatkan dokumentasi rasmi dan contoh terkini bagi timbunan teknologi di atas.".to_string()
            },
            "use context7".to_string(),
            String::new(),
            if en {
                "### Context7 Check & Auto-Setup (If Not Yet Installed in Agent)".to_string()
            } else {
                "### Semakan & Pemasangan Automatik Context7 (Jika Belum Terpasang di Ejen)".to_string()
            },
            if en {
                "First check whether `context7` MCP tools (`resolve-library-id`, `query-docs`) are available in your active agent environment. If NOT installed yet, run the official Context7 auto-setup command for your client (`--antigravity`, `--claude`, `--cursor`, `--vscode`, `--codex`, `--opencode`, `--gemini`, `--copilot`, `--devin`, requires Node.js 22.13+):".to_string()
            } else {
                "Semak dahulu sama ada alat MCP `context7` (`resolve-library-id`, `query-docs`) sudah tersedia dalam persekitaran ejen anda. Jika BELUM terpasang, jalankan arahan pemasangan automatik rasmi Context7 mengikut klien anda (`--antigravity`, `--claude`, `--cursor`, `--vscode`, `--codex`, `--opencode`, `--gemini`, `--copilot`, `--devin`, memerlukan Node.js 22.13+):".to_string()
            },
            "- Recommended (`ctx7` OAuth + Skill, replace `<client>` with your client flag): `npx ctx7@latest setup --<client> --mcp --oauth --yes`".to_string(),
            "- Streamable HTTP MCP URL (`mcp.json` / `mcp_config.json`):".to_string(),
            "```json".to_string(),
            "{".to_string(),
            "  \"mcpServers\": {".to_string(),
            "    \"context7\": {".to_string(),
            "      \"serverUrl\": \"https://mcp.context7.com/mcp/oauth\"".to_string(),
            "    }".to_string(),
            "  }".to_string(),
            "}".to_string(),
            "```".to_string(),
            "- Local stdio fallback (`@upstash/context7-mcp`, if OAuth HTTP MCP is unsupported): `npx -y @upstash/context7-mcp`".to_string(),
            String::new(),
        ];
        lines.shrink_to_fit();
        lines
    } else {
        Vec::new()
    };

    let mut lines: Vec<String> = vec![
        format!("# KrafPRD Agent Execution Handoff — {title}"),
        String::new(),
        "## Context & Tech Stack".to_string(),
        if stack_items.is_empty() {
            "- Tech stack: as specified in PRD".to_string()
        } else {
            stack_items.join("\n")
        },
        String::new(),
    ];

    if !blueprint.is_empty() {
        lines.push(if en {
            "## Feature Blueprint (Mermaid)".to_string()
        } else {
            "## Pelan Ciri (Mermaid)".to_string()
        });
        lines.push("```mermaid".to_string());
        lines.push(blueprint);
        lines.push("```".to_string());
        lines.push(String::new());
    }

    lines.extend(context7_lines);
    lines.push("## Implementation Tasks".to_string());
    lines.push("REQUIRED — Live Web Board Sync: As you work through each task below, run the `in_progress` curl before starting and the `done` curl immediately after verification so the KrafPRD web page updates automatically.".to_string());
    lines.push(String::new());

    for (idx, task) in tasks.iter().enumerate() {
        let feature = task
            .feature_id
            .as_ref()
            .and_then(|id| feature_map.get(id))
            .map(|name| format!(" ({name})"))
            .unwrap_or_default();
        let mut block = format!(
            "{}. [{}] **{}**{} — `taskId: {}`",
            idx + 1,
            task.status,
            task.title,
            feature,
            task.id
        );
        if let Some(description) = task.description.as_deref().filter(|d| !d.is_empty()) {
            block.push_str(&format!("\n   - Details: {description}"));
        }
        block.push_str(&format!(
            "\n   - Start (in_progress): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"in_progress\"}}'`",
            task.id
        ));
        block.push_str(&format!(
            "\n   - Complete (done): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"done\"}}'`",
            task.id
        ));
        lines.push(block);
    }

    lines.push(String::new());
    lines.push("## PRD Reference".to_string());
    lines.push(
        latest
            .map(|d| d.content)
            .unwrap_or_else(|| "(No PRD generated yet)".into()),
    );

    Ok((
        [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
        lines.join("\n"),
    )
        .into_response())
}

/// Free tier of the handoff: enough to judge the plan, not enough to hand to
/// an agent. Deliberately labelled as limited rather than silently truncated.
fn handoff_preview(plan: &Plan, tasks: &[GeneratedTask], en: bool) -> String {
    let title = plan.title.clone().unwrap_or_else(|| "Project".into());
    let stack: Vec<String> = [
        ("frontend", &plan.tech_stack.frontend),
        ("backend", &plan.tech_stack.backend),
        ("database", &plan.tech_stack.database),
        ("deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();

    let mut lines = vec![
        format!("# KrafPRD Handoff (Preview) — {title}"),
        String::new(),
        if en {
            "**This is the free preview.** The agent-ready prompt, Context7 setup, PRD reference and full task details unlock with a one-time purchase."
        } else {
            "**Ini pratonton percuma.** Prompt sedia ejen, persediaan Context7, rujukan PRD dan butiran penuh tugas dibuka dengan pembelian sekali sahaja."
        }
        .to_string(),
        String::new(),
        if en { "## Tech Stack" } else { "## Timbunan Teknologi" }.to_string(),
    ];
    if stack.is_empty() {
        lines.push(if en { "- As specified in PRD" } else { "- Seperti dalam PRD" }.into());
    } else {
        lines.extend(stack);
    }
    lines.push(String::new());

    let blueprint = build_roadmap_mermaid(&title, &plan.roadmap);
    if !blueprint.is_empty() {
        lines.push(if en { "## Feature Blueprint (Mermaid)" } else { "## Pelan Ciri (Mermaid)" }.into());
        lines.push("```mermaid".into());
        lines.push(blueprint);
        lines.push("```".into());
        lines.push(String::new());
    }

    lines.push(if en { "## Tasks" } else { "## Tugas" }.into());
    if tasks.is_empty() {
        lines.push(if en { "_No tasks generated yet._" } else { "_Tiada tugas dijana lagi._" }.into());
    } else {
        for (idx, task) in tasks.iter().take(3).enumerate() {
            lines.push(format!("{}. **{}**", idx + 1, task.title));
        }
        if tasks.len() > 3 {
            lines.push(format!(
                "*{} {}*",
                tasks.len() - 3,
                if en { "more tasks hidden in the full handoff." } else { "tugas lagi disembunyikan dalam handoff penuh." }
            ));
        }
    }
    lines.push(String::new());
    lines.push(
        if en {
            "## Unlock the Full Handoff\nOne-time purchase. No subscription, no account. Your model keys stay yours."
        } else {
            "## Buka Handoff Penuh\nBayar sekali sahaja. Tiada langganan, tiada akaun. Kunci model anda kekal milik anda."
        }
        .to_string(),
    );
    lines.push(format!(
        "`POST /api/plan/{}/purchase-link` {{\"feature\":\"handoff\"}}",
        plan.id
    ));
    lines.join("\n")
}

/* ----------------------------- attachments & RAG ------------------------- */

async fn plan_rag_status(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Prd,
        None,
    )
    .await?;
    Ok(Json(json!({
        "indexedChunks": pack.total_indexed_chunks,
        "retrievedChunks": pack.total_retrieved(),
        "detectedDomains": pack.detected_domains,
        "webSources": pack.web_sources,
        "unresolvedCount": pack.unresolved_gaps.len(),
        "attachmentCount": attachments.len(),
    })))
}

async fn refresh_plan_web_rag(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    let web_sources = rag::ensure_web_rag_for_idea(&state.pool, &plan, true).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let mut plan_with_prd = plan.clone();
    plan_with_prd.generated_prd = latest.map(|d| d.content);
    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let pack = rag::retrieve_for_stage(
        &state.pool,
        &plan_with_prd,
        &attachments,
        RagStage::Questions,
        None,
    )
    .await?;
    Ok(Json(json!({
        "indexedChunks": pack.total_indexed_chunks,
        "retrievedChunks": pack.total_retrieved(),
        "detectedDomains": pack.detected_domains,
        "webSources": web_sources,
        "unresolvedCount": pack.unresolved_gaps.len(),
        "attachmentCount": attachments.len(),
    })))
}

async fn add_attachment(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    let Some(file_name) = body
        .get("fileName")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
    else {
        return Err(AppError::bad_request("fileName required"));
    };
    let mime = body
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("text/plain");
    let text = body.get("text").and_then(Value::as_str).unwrap_or("");

    let attachment = db::add_attachment(&state.pool, &plan_id, file_name, mime, text).await?;
    if let Ok(all_att) = db::list_attachments(&state.pool, &plan_id).await {
        let latest = db::latest_document(&state.pool, &plan_id).await.ok().flatten();
        let _ = rag::sync_plan_index(
            &state.pool,
            &plan,
            &all_att,
            latest.as_ref().map(|d| d.content.as_str()),
        )
        .await;
    }
    Ok(Json(json!({ "attachment": attachment })))
}

async fn remove_attachment_by_id(
    State(state): State<AppState>,
    Path((plan_id, attachment_id)): Path<(String, String)>,
) -> AppResult<Json<Value>> {
    db::remove_attachment(&state.pool, &plan_id, &attachment_id).await?;
    if let Ok(Some(plan)) = db::get_plan(&state.pool, &plan_id).await {
        if let Ok(all_att) = db::list_attachments(&state.pool, &plan_id).await {
            let latest = db::latest_document(&state.pool, &plan_id).await.ok().flatten();
            let _ = rag::sync_plan_index(
                &state.pool,
                &plan,
                &all_att,
                latest.as_ref().map(|d| d.content.as_str()),
            )
            .await;
        }
    }
    Ok(Json(json!({ "ok": true })))
}

/* ------------------------------ plan by id ------------------------------- */

async fn get_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let Some(payload) = full_plan(&state, &plan_id).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    Ok(Json(serde_json::to_value(payload)?))
}

async fn patch_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let patch: PlanPatch = serde_json::from_value(body)?;
    let Some(plan) = db::update_plan(&state.pool, &plan_id, patch).await? else {
        return Err(AppError::not_found(PLAN_NOT_FOUND));
    };
    Ok(Json(serde_json::to_value(plan)?))
}

async fn agent_token(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    let paid = db::has_entitlement(&state.pool, &plan.id, "handoff").await?
        || db::has_entitlement(&state.pool, &plan.id, "both").await?;
    if !paid {
        return Err(AppError::new(
            axum::http::StatusCode::PAYMENT_REQUIRED,
            "Handoff belum dibeli / Handoff not purchased",
        )
        .with_code("PAYMENT_REQUIRED"));
    }
    let token = db::ensure_access_token(&state.pool, &plan.id, "handoff").await?;
    Ok(Json(json!({ "token": token, "workspaceId": plan.id })))
}

async fn workspace(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    let plan = require_plan(&state, &plan_id).await?;
    Ok(Json(json!({ "workspaceId": plan.id, "workspaceName": plan.title })))
}

async fn delete_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> AppResult<Json<Value>> {
    db::remove_plan(&state.pool, &plan_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/* --------------------------------- utils --------------------------------- */

fn parse_byom(body: &Value) -> AppResult<Option<ByomConfig>> {
    body.get("byom")
        .filter(|v| !v.is_null())
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(AppError::from)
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
    fn resolves_task_feature_across_codes_prefixes_and_subfeatures() {
        let features = vec![
            GeneratedFeature {
                id: "f1-id".into(),
                plan_id: "p1".into(),
                parent_id: None,
                name: "Pengurusan Akaun Perniagaan".into(),
                summary: None,
            },
            GeneratedFeature {
                id: "f2-id".into(),
                plan_id: "p1".into(),
                parent_id: None,
                name: "Pengiraan SST dan Diskaun".into(),
                summary: None,
            },
        ];
        let roadmap = Roadmap {
            title: "InvoisPKS".into(),
            features: vec![],
            sub_features: vec![SubFeature {
                id: None,
                name: "Enjin SST".into(),
                summary: String::new(),
                parent_name: "Pengiraan SST dan Diskaun".into(),
            }],
        };

        assert_eq!(
            resolve_task_feature_id(&features, Some(&roadmap), Some("F1: Pengurusan Akaun Perniagaan"), None, None),
            Some("f1-id".into())
        );
        assert_eq!(
            resolve_task_feature_id(&features, Some(&roadmap), Some("F2"), None, None),
            Some("f2-id".into())
        );
        assert_eq!(
            resolve_task_feature_id(&features, Some(&roadmap), None, Some("Enjin SST"), None),
            Some("f2-id".into())
        );
        assert_eq!(
            resolve_task_feature_id(
                &features,
                Some(&roadmap),
                None,
                None,
                Some("[Skema Penyewa] Rujukan F1. Cipta jadual.")
            ),
            Some("f1-id".into())
        );
    }

    #[test]
    fn normalizes_questions_and_downgrades_optionless_choice_types() {
        let raw = vec![
            json!({
                "id": "broken-choice",
                "category": "data",
                "question": "Antara kandungan berikut, yang manakah perlu diurus?",
                "type": "multi_choice",
                "options": ["Lain-lain"]
            }),
            json!({
                "id": "valid-choice",
                "category": "users",
                "question": "Siapa yang boleh menerbitkan kandungan laman?",
                "rationale": "Menentukan Bab 3 & Bab 6.",
                "type": "single_choice",
                "options": ["Pemilik sahaja", "Pemilik & Editor", "+ Lain-lain"]
            }),
        ];
        let normalized = normalize_question_items(Some(&raw), &HashSet::new(), 9);
        assert_eq!(normalized.len(), 2);
        assert_eq!(normalized[0]["type"], "text");
        assert!(normalized[0].get("options").is_none());
        assert_eq!(normalized[1]["type"], "single_choice");
        assert_eq!(normalized[1]["options"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn normalizes_nested_roadmap_features_and_subfeatures() {
        let payload = json!({
            "title": "Portfolio Peribadi",
            "features": [
                {
                    "name": "Profil & Pautan Linktree",
                    "summary": "Urus profil dan pautan.",
                    "subFeatures": [
                        { "name": "Susunan Blok", "summary": "Seret dan lepas urutan." },
                        { "name": "Jadual Pautan", "summary": "Tarikh mula dan tamat." }
                    ]
                }
            ]
        });
        let roadmap = normalize_roadmap_payload(&payload, "Fallback");
        assert_eq!(roadmap.features.len(), 1);
        assert_eq!(roadmap.sub_features.len(), 2);
        assert_eq!(roadmap.sub_features[0].parent_name, "Profil & Pautan Linktree");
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
}
