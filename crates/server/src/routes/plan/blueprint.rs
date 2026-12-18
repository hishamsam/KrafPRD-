use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{GuestId, OptionalAuthUser};
use crate::db::{self, NewTask, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm;
use crate::model::{Feature, Plan, QuestionAnswers, Roadmap, SubFeature};
use crate::prompts;
use crate::rag::{self, RagStage};
use crate::routes::AppState;

use super::tasks::{broadcast_tasks, parse_feature_code_index, strip_feature_code};
use super::{
    fallback_title, msg, parse_byom, require_plan_access, sync_plan_model_meta, PLAN_NOT_FOUND,
};

/* --------------------------- discovery / tech ---------------------------- */

fn normalize_question_items(
    raw: Option<&Vec<Value>>,
    existing_ids: &HashSet<String>,
    max_items: usize,
) -> Vec<Value> {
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

pub(super) async fn questions(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let follow_up = body.get("followUp").and_then(Value::as_bool).unwrap_or(false);
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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

pub(super) async fn recommend_tech(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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
        "auth": field("auth"),
        "deployment": field("deployment"),
        "rationale": field("rationale"),
    })))
}

/* ------------------------------- roadmap --------------------------------- */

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

fn apply_subfeatures_backfill(roadmap: &mut Roadmap, backfill: &Value) {
    let mut push_sub = |parent_raw: &str, sub: &Value| {
        let Some(canonical_parent) =
            match_roadmap_feature_name(&roadmap.features, parent_raw).map(str::to_string)
        else {
            return;
        };
        let name = sub
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            return;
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
            parent_name: canonical_parent,
        });
    };

    if let Some(subs) = backfill
        .get("subFeatures")
        .or_else(|| backfill.get("sub_features"))
        .and_then(Value::as_array)
    {
        for sub in subs {
            let raw_parent = sub
                .get("parentName")
                .or_else(|| sub.get("parent_name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            push_sub(raw_parent, sub);
        }
    }

    if let Some(items) = backfill.get("items").and_then(Value::as_array) {
        for entry in items {
            let raw_parent = entry
                .get("parentName")
                .or_else(|| entry.get("parent_name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(subs) = entry
                .get("subFeatures")
                .or_else(|| entry.get("sub_features"))
                .and_then(Value::as_array)
            {
                for sub in subs {
                    push_sub(raw_parent, sub);
                }
            }
        }
    }
}

pub(super) async fn generate_roadmap(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Response> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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
                    apply_subfeatures_backfill(&mut roadmap, &backfill);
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

pub(super) async fn roadmap_status(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(
        &state,
        query.get("planId").map(String::as_str).unwrap_or(""),
        user.as_ref(),
        guest.as_deref(),
    )
    .await?;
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

pub(super) async fn save_roadmap(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(plan_id): Path<String>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan = require_plan_access(&state, &plan_id, user.as_ref(), guest.as_deref()).await?;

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

/* ------------------------------- mermaid --------------------------------- */

fn escape_mermaid_label(input: &str) -> String {
    input
        .replace('"', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

pub(super) fn build_roadmap_mermaid(title: &str, roadmap: &Option<Roadmap>) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[tokio::test]
    async fn roadmap_backfill_parses_and_persists_subfeatures_from_mock_llm() {
        use axum::body::{to_bytes, Body};
        use axum::http::{Request, StatusCode};
        use axum::routing::post;
        use axum::Router;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tower::ServiceExt;

        let calls = Arc::new(AtomicUsize::new(0));
        let mock_calls = calls.clone();
        let mock_app = Router::new().route(
            "/v1/chat/completions",
            post(move || {
                let calls = mock_calls.clone();
                async move {
                    let idx = calls.fetch_add(1, Ordering::SeqCst);
                    let content = if idx == 0 {
                        json!({
                            "title": "Test App",
                            "features": [
                                {
                                    "name": "Ciri Pertama",
                                    "summary": "Ringkasan pertama.",
                                    "subFeatures": [
                                        { "name": "Sub Sedia Ada", "summary": "Ada." }
                                    ]
                                },
                                {
                                    "name": "Ciri Kedua",
                                    "summary": "Ringkasan kedua tanpa sub-ciri."
                                }
                            ]
                        })
                        .to_string()
                    } else {
                        json!({
                            "subFeatures": [
                                {
                                    "name": "Sub Ciri A",
                                    "summary": "Ringkasan A.",
                                    "parentName": "Ciri Kedua"
                                },
                                {
                                    "name": "Sub Ciri B",
                                    "summary": "Ringkasan B.",
                                    "parentName": "Ciri Kedua"
                                }
                            ]
                        })
                        .to_string()
                    };
                    Json(json!({
                        "choices": [{ "message": { "content": content } }]
                    }))
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock_app).await.unwrap();
        });

        let temp_dir = std::env::temp_dir().join(format!("krafprd-backfill-test-{}", db::new_id()));
        let pool = db::init_pool(&temp_dir).await.unwrap();
        let plan = db::create_plan(&pool, "Sistem tempahan klinik", "ms", None, None)
            .await
            .unwrap();
        let state = AppState::new(pool.clone(), crate::config::Config::from_env()).await.unwrap();

        let body = json!({
            "planId": plan.id,
            "byom": {
                "provider": "openai",
                "protocol": "openai",
                "baseUrl": format!("http://{addr}/v1"),
                "apiKey": "test-key",
                "model": "gpt-4o-mini",
                "requiresKey": true
            }
        });
        let resp = super::super::router()
            .with_state(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/plan/roadmap/generate")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let json_resp: Value = serde_json::from_slice(&bytes).unwrap();
        let subs = json_resp["subFeatures"].as_array().unwrap();
        let names: Vec<&str> = subs
            .iter()
            .filter_map(|s| s.get("name").and_then(Value::as_str))
            .collect();
        assert!(names.contains(&"Sub Sedia Ada"), "got {names:?}");
        assert!(names.contains(&"Sub Ciri A"), "got {names:?}");
        assert!(names.contains(&"Sub Ciri B"), "got {names:?}");

        let saved_plan = db::get_plan(&pool, &plan.id).await.unwrap().unwrap();
        let saved_subs = saved_plan.roadmap.unwrap().sub_features;
        assert_eq!(saved_subs.len(), 3);
        assert!(saved_subs
            .iter()
            .any(|s| s.name == "Sub Ciri A" && s.parent_name == "Ciri Kedua"));

        let db_features = db::list_features(&pool, &plan.id).await.unwrap();
        assert!(db_features.iter().any(|f| f.name == "Sub Ciri A" && f.parent_id.is_some()));

        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
