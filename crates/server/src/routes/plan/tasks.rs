use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{GuestId, OptionalAuthUser};
use crate::db::{self, NewTask};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::{GeneratedFeature, GeneratedTask, Plan, Roadmap};
use crate::prompts;
use crate::rag::{self, RagStage};
use crate::routes::{AppState, GenEvent};

use super::{check_plan_access, msg, parse_byom, require_plan_access, sync_plan_model_meta};

/* ------------------------ feature-code resolution ------------------------ */

pub(super) fn strip_feature_code(input: &str) -> &str {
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

pub(super) fn parse_feature_code_index(token: &str) -> Option<usize> {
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

/* -------------------------- feature/task generation ---------------------- */

pub(super) async fn start_generation(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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

pub(super) async fn broadcast_tasks(state: &AppState, plan_id: &str) -> AppResult<()> {
    let tasks = db::list_tasks(&state.pool, plan_id).await?;
    state.broadcast(plan_id, GenEvent::Tasks(json!({ "tasks": tasks })));
    Ok(())
}

pub(super) async fn generation_stream(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Response> {
    let plan_id = query.get("planId").cloned().unwrap_or_default();
    if let Some(plan) = db::get_plan(&state.pool, &plan_id).await? {
        check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    }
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

    Ok(Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("ping"),
        )
        .into_response())
}

pub(super) async fn generation_status(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan_id = query.get("planId").map(String::as_str).unwrap_or("");
    if let Some(plan) = db::get_plan(&state.pool, plan_id).await? {
        check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    }
    Ok(Json(
        state.job(plan_id).unwrap_or_else(|| json!({ "status": "idle" })),
    ))
}

/* ------------------------------- features -------------------------------- */

pub(super) async fn list_features(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan_id = query.get("planId").map(String::as_str).unwrap_or("");
    if let Some(plan) = db::get_plan(&state.pool, plan_id).await? {
        check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    }
    let features = db::list_features(&state.pool, plan_id).await?;
    Ok(Json(json!({ "features": features })))
}

pub(super) async fn generate_features(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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

pub(super) async fn list_tasks(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<Json<Value>> {
    let plan_id = query.get("planId").map(String::as_str).unwrap_or("");
    if let Some(plan) = db::get_plan(&state.pool, plan_id).await? {
        check_plan_access(&plan, user.as_ref(), guest.as_deref())?;
    }
    let tasks = db::list_tasks(&state.pool, plan_id).await?;
    Ok(Json(json!({ "tasks": tasks })))
}

pub(super) async fn generate_tasks(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    let plan = require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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

pub(super) async fn bulk_status(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let plan_id = body.get("planId").and_then(Value::as_str).unwrap_or("");
    require_plan_access(&state, plan_id, user.as_ref(), guest.as_deref()).await?;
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

pub(super) async fn task_status(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    GuestId(guest): GuestId,
    Path(task_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    let status = normalize_task_status(body.get("status").and_then(Value::as_str).unwrap_or("todo"))?;
    let Some(existing) = db::get_task(&state.pool, &task_id).await? else {
        return Err(AppError::not_found(
            "Task not found / Tugas tidak ditemui",
        ));
    };
    // The handoff's board-sync curls run from a coding agent with no session
    // cookie, so a valid handoff token for this plan authorizes the update.
    let token_ok = match query.get("token").map(String::as_str).filter(|t| !t.is_empty()) {
        Some(token) => matches!(
            db::resolve_access_token(&state.pool, token, "handoff").await?,
            Some(owner) if owner == existing.plan_id
        ),
        None => false,
    };
    if !token_ok {
        require_plan_access(&state, &existing.plan_id, user.as_ref(), guest.as_deref()).await?;
    }
    let Some(task) = db::set_task_status(&state.pool, &task_id, status).await? else {
        return Err(AppError::not_found(
            "Task not found / Tugas tidak ditemui",
        ));
    };
    broadcast_tasks(&state, &task.plan_id).await?;
    Ok(Json(json!({ "task": task })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SubFeature;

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
