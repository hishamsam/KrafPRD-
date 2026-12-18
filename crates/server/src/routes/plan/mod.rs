mod attachments;
mod blueprint;
mod crud;
mod handoff;
mod prd;
mod tasks;

use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use serde_json::Value;

use crate::db::{self, PlanPatch};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ByomConfig};
use crate::model::{DocumentVersion, Plan, PlanPayload};
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    // axum matches `{param}` routes greedily, so static paths must be
    // registered before `/plan/{id}` to avoid shadowing.
    Router::new()
        .route("/plan/create", post(crud::create_plan))
        .route("/plan/list", get(crud::list_plans))
        .route("/plan/questions", post(blueprint::questions))
        .route("/plan/chat", post(prd::chat_revise))
        .route("/plan/revise", post(prd::revise))
        .route("/plan/save-document", post(prd::save_document))
        .route("/plan/documents", get(prd::list_documents))
        .route("/plan/generate", post(prd::generate_prd))
        .route("/plan/prd/continue", post(prd::continue_prd))
        .route("/plan/tech/recommend", post(blueprint::recommend_tech))
        .route("/plan/roadmap/generate", post(blueprint::generate_roadmap))
        .route("/plan/roadmap/status", get(blueprint::roadmap_status))
        .route("/plan/generation/start", post(tasks::start_generation))
        .route("/plan/generation/stream", get(tasks::generation_stream))
        .route("/plan/generation/status", get(tasks::generation_status))
        .route("/plan/features/list", get(tasks::list_features))
        .route("/plan/features/generate", post(tasks::generate_features))
        .route("/plan/tasks/list", get(tasks::list_tasks))
        .route("/plan/tasks/generate", post(tasks::generate_tasks))
        .route("/plan/tasks/bulk-status", patch(tasks::bulk_status))
        .route("/plan/tasks/{task_id}/status", patch(tasks::task_status))
        .route("/plan/{id}/agent-handoff", get(handoff::agent_handoff))
        .route("/plan/{id}/agent-token", post(crud::agent_token))
        .route("/plan/{id}/workspace", post(crud::workspace))
        .route("/plan/{id}/claim", post(crud::claim_plan))
        .route("/plan/{id}/rag", get(attachments::plan_rag_status))
        .route("/plan/{id}/web-rag", post(attachments::refresh_plan_web_rag))
        .route("/plan/{id}/attachments", post(attachments::add_attachment))
        .route(
            "/plan/{id}/attachments/{attachment_id}",
            delete(attachments::remove_attachment_by_id),
        )
        .route("/plan/{id}/roadmap", put(blueprint::save_roadmap))
        .route(
            "/plan/{id}",
            get(crud::get_plan)
                .patch(crud::patch_plan)
                .delete(crud::delete_plan),
        )
}

pub(super) const PLAN_NOT_FOUND: &str = "Plan not found / Pelan tidak ditemui";

pub(super) fn msg(language: &str, ms: &str, en: &str) -> String {
    if language == "en" { en.into() } else { ms.into() }
}

pub(super) fn fallback_title(language: &str) -> String {
    msg(language, "Produk Baharu", "New Product")
}

pub(super) async fn require_plan(state: &AppState, plan_id: &str) -> AppResult<Plan> {
    db::get_plan(&state.pool, plan_id)
        .await?
        .ok_or_else(|| AppError::not_found(PLAN_NOT_FOUND))
}

pub(crate) async fn require_plan_access(
    state: &AppState,
    plan_id: &str,
    user: Option<&crate::model::UserRow>,
    guest_id: Option<&str>,
) -> AppResult<Plan> {
    let plan = require_plan(state, plan_id).await?;
    check_plan_access(&plan, user, guest_id)?;
    Ok(plan)
}

pub(super) fn check_plan_access(
    plan: &Plan,
    user: Option<&crate::model::UserRow>,
    guest_id: Option<&str>,
) -> AppResult<()> {
    if let Some(owner_id) = plan.user_id.as_deref() {
        return match user {
            Some(u) if u.id == owner_id => Ok(()),
            Some(_) => Err(AppError::new(
                axum::http::StatusCode::FORBIDDEN,
                "Anda tidak mempunyai akses kepada pelan ini. / You do not have access to this plan.",
            )),
            None => Err(AppError::unauthorized(
                "Sila log masuk untuk mengakses pelan ini. / Please sign in to access this plan.",
            )),
        };
    }

    if let Some(owner_guest) = plan.guest_id.as_deref() {
        if user.is_some() {
            return Err(AppError::new(
                axum::http::StatusCode::FORBIDDEN,
                "Anda tidak mempunyai akses kepada pelan ini. / You do not have access to this plan.",
            ));
        }
        return match guest_id {
            Some(g) if g == owner_guest => Ok(()),
            Some(_) => Err(AppError::new(
                axum::http::StatusCode::FORBIDDEN,
                "Anda tidak mempunyai akses kepada pelan ini. / You do not have access to this plan.",
            )),
            None => Err(AppError::unauthorized(
                "Sila log masuk untuk mengakses pelan ini. / Please sign in to access this plan.",
            )),
        };
    }

    // Legacy plan with no owner at all: keep direct-link access for anonymous
    // callers (ADR 0001), but never expose it to signed-in accounts or lists.
    if user.is_none() {
        Ok(())
    } else {
        Err(AppError::new(
            axum::http::StatusCode::FORBIDDEN,
            "Anda tidak mempunyai akses kepada pelan ini. / You do not have access to this plan.",
        ))
    }
}

pub(super) async fn full_plan(state: &AppState, plan_id: &str) -> AppResult<Option<PlanPayload>> {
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

pub(super) async fn sync_plan_model_meta(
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

pub(super) fn parse_byom(body: &Value) -> AppResult<Option<ByomConfig>> {
    body.get("byom")
        .filter(|v| !v.is_null())
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(AppError::from)
}
