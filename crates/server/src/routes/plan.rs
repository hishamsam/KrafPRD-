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
use base64::Engine;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::db::{self, NewTask, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::*;
use crate::prompts;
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
    let mut out = markdown.trim().to_string();

    if let Some(rest) = out.strip_prefix("```") {
        let (tag, body) = rest.split_once('\n').unwrap_or(("", rest));
        let tag = tag.trim().to_ascii_lowercase();
        if tag.is_empty() || tag == "markdown" || tag == "md" {
            let trimmed_body = body.trim_end();
            out = trimmed_body
                .strip_suffix("```")
                .unwrap_or(trimmed_body)
                .trim()
                .to_string();
        }
    }

    remove_html_comments(&out).trim().to_string()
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

async fn questions(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;
    sync_plan_model_meta(&state, &plan.id, &byom, false).await?;

    let attachments = db::list_attachments(&state.pool, &plan.id).await?;
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let data = llm::complete_json(
        &prompts::questions_prompt(&plan, &attachments),
        &cfg,
        0.25,
        2800,
    )
    .await?;

    let allowed: HashSet<&str> = ["users", "workflow", "data", "integrations", "constraints"]
        .into_iter()
        .collect();

    let questions: Vec<Value> = data
        .get("questions")
        .and_then(Value::as_array)
        .map(|items| items.iter().take(7).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(idx, q)| {
            let category = q
                .get("category")
                .and_then(Value::as_str)
                .filter(|c| allowed.contains(c));
            let rationale = q
                .get("rationale")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty());
            let kind = q
                .get("type")
                .and_then(Value::as_str)
                .filter(|t| ["text", "single_choice", "multi_choice"].contains(t))
                .unwrap_or("text");
            let mut obj = json!({
                "id": q.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("q-{}", idx + 1)),
                "question": q.get("question").cloned().unwrap_or(Value::Null),
                "type": kind,
                "required": q.get("required").and_then(Value::as_bool).unwrap_or(false),
            });
            if let Some(category) = category {
                obj["category"] = json!(category);
            }
            if let Some(rationale) = rationale {
                obj["rationale"] = json!(rationale);
            }
            if let Some(options) = q.get("options").filter(|v| v.is_array()) {
                obj["options"] = options.clone();
            }
            obj
        })
        .collect();

    db::update_plan(
        &state.pool,
        &plan.id,
        PlanPatch {
            question_answers: Some(QuestionAnswers {
                questions: serde_json::from_value(Value::Array(questions.clone())).unwrap_or_default(),
                answers: HashMap::new(),
            }),
            ..Default::default()
        },
    )
    .await?;

    Ok(Json(json!({ "questions": questions })))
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
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let data = llm::complete_json(
        &prompts::recommend_tech_prompt(&plan, &attachments),
        &cfg,
        0.25,
        1400,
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
    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, false);
    let fallback = plan
        .title
        .clone()
        .unwrap_or_else(|| fallback_title(&plan.language));

    match llm::complete_json(
        &prompts::roadmap_prompt(&plan, &attachments),
        &cfg,
        0.25,
        4096,
    )
    .await
    {
        Ok(data) => {
            let roadmap = normalize_roadmap_payload(&data, &fallback);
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
            Ok(Json(with_roadmap(&saved)).into_response())
        }
        Err(err) => {
            db::update_plan(
                &state.pool,
                &plan.id,
                PlanPatch {
                    status: Some("error".into()),
                    ..Default::default()
                },
            )
            .await?;
            let status = err.status;
            Ok((
                status,
                Json(json!({
                    "status": "error",
                    "error": err.message,
                    "title": Value::Null,
                    "features": [],
                    "subFeatures": [],
                })),
            )
                .into_response())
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

/* ------------------------------ PRD generate ----------------------------- */

async fn generate_prd(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan(&state, plan_id).await?;
    let byom = parse_byom(&body)?;

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    if cfg.requires_key && cfg.api_key.is_empty() {
        return Err(AppError::unauthorized(msg(
            &plan.language,
            "Kunci API belum ditetapkan. Sila lengkapkan tetapan BYOM terlebih dahulu.",
            "API key is not configured. Please complete your BYOM settings first.",
        )));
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
    let messages = prompts::prd_prompt(&plan, &attachments);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut sink = move |delta: &str| {
            let _ = delta_tx.send(delta.to_string());
        };

        let result = llm::stream(&messages, &task_cfg, 0.5, 8192, true, &mut sink).await;
        drop(sink);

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
                        "\n\n__SPECKRAF_ERROR__:{}",
                        msg(
                            &task_plan.language,
                            "Model mengembalikan dokumen PRD yang kosong. Sila cuba lagi atau semak tetapan model AI anda.",
                            "Model returned an empty PRD document. Please try again or check your AI model settings.",
                        )
                    ));
                    return;
                }

                if let Err(err) = db::save_document(&task_state.pool, &task_plan.id, &full).await {
                    let _ = tx.send(format!("\n\n__SPECKRAF_ERROR__:{}", err.message));
                    return;
                }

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
                let _ = tx.send(format!("\n\n__SPECKRAF_ERROR__:{}", err.message));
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
    if cfg.requires_key && cfg.api_key.is_empty() {
        return Err(AppError::unauthorized(msg(
            &plan.language,
            "Kunci API belum ditetapkan. Sila lengkapkan tetapan BYOM terlebih dahulu.",
            "API key is not configured. Please complete your BYOM settings first.",
        )));
    }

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
    let messages = prompts::prd_prompt(&plan, &attachments);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_cfg = cfg.clone();
    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut sink = move |delta: &str| {
            let _ = delta_tx.send(delta.to_string());
        };

        let result =
            llm::continue_stream(&messages, &task_cfg, 0.5, 8192, &existing, &mut sink).await;
        drop(sink);

        match result {
            Ok(text) => {
                let full = sanitize_prd_markdown(&text);
                if let Err(err) = db::save_document(&task_state.pool, &task_plan.id, &full).await {
                    let _ = tx.send(format!("\n\n__SPECKRAF_ERROR__:{}", err.message));
                    return;
                }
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
                let _ = tx.send(format!("\n\n__SPECKRAF_ERROR__:{}", err.message));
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
    if cfg.requires_key && cfg.api_key.is_empty() {
        return Err(AppError::unauthorized(msg(
            &plan.language,
            "Kunci API belum ditetapkan. Sila lengkapkan tetapan BYOM terlebih dahulu.",
            "API key is not configured. Please complete your BYOM settings first.",
        )));
    }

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
    if let Some(last_user) = last_user {
        let text = value_parts_to_text(last_user.get("content"));
        if !text.is_empty() {
            db::add_chat(&state.pool, &plan.id, "user", &text).await?;
        }
    }

    let history = db::list_chat(&state.pool, &plan.id).await?;
    let messages = prompts::revise_prompt_from_chat(&plan_with_prd, &history);

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let task_state = state.clone();
    let task_plan = plan.clone();
    let task_cfg = cfg.clone();

    tokio::spawn(async move {
        let delta_tx = tx.clone();
        let mut sink = move |delta: &str| {
            let _ = delta_tx.send(format!(
                "data: {}\n\n",
                json!({ "type": "text", "text": delta })
            ));
        };

        match llm::stream(&messages, &task_cfg, 0.5, 8192, true, &mut sink).await {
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

    let cfg = llm::resolve_llm_config(&byom, &state.config.llm, true);
    let text = llm::complete(
        &prompts::revise_prompt(&plan_with_prd, &[("user".into(), instruction)]),
        &cfg,
        0.4,
        4096,
    )
    .await?;

    let full = sanitize_prd_markdown(&text);
    db::save_document(&state.pool, &plan.id, &full).await?;
    Ok(Json(json!({ "prd": full })))
}

/* ------------------------------- documents ------------------------------- */

async fn save_document(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    require_plan(&state, plan_id).await?;
    let documents = db::save_document(
        &state.pool,
        plan_id,
        body.get("content").and_then(Value::as_str).unwrap_or(""),
    )
    .await?;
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

    let cfg = llm::resolve_llm_config(byom, &state.config.llm, false);
    let data = llm::complete_json(
        &prompts::tasks_prompt(&plan_with_prd, &attachments),
        &cfg,
        0.25,
        8192,
    )
    .await?;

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

    let new_tasks: Vec<NewTask> = data
        .get("tasks")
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
                task.get("featureName").and_then(Value::as_str),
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
        })
        .collect();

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
    let data = llm::complete_json(
        &prompts::roadmap_prompt(&plan, &[]),
        &cfg,
        0.25,
        4096,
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

async fn bulk_status(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let status = body.get("status").and_then(Value::as_str).unwrap_or("todo");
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
    let status = body.get("status").and_then(Value::as_str).unwrap_or("todo");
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
    let en = plan.language == "en";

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
        format!("# SpecKraf Agent Execution Handoff — {title}"),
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
    lines.push("REQUIRED — Live Web Board Sync: As you work through each task below, run the `in_progress` curl before starting and the `done` curl immediately after verification so the SpecKraf web page updates automatically.".to_string());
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

/* ----------------------------- attachments ------------------------------- */

async fn add_attachment(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    require_plan(&state, &plan_id).await?;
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
    Ok(Json(json!({ "attachment": attachment })))
}

async fn remove_attachment_by_id(
    State(state): State<AppState>,
    Path((plan_id, attachment_id)): Path<(String, String)>,
) -> AppResult<Json<Value>> {
    db::remove_attachment(&state.pool, &plan_id, &attachment_id).await?;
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
    let token = format!(
        "pt_{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&plan.id)
    );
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
        let raw = "```markdown\n# Tajuk\n\nIsi kandungan";
        let cleaned = sanitize_prd_markdown(raw);
        assert_eq!(cleaned, "# Tajuk\n\nIsi kandungan");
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
}
