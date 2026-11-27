use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::model::*;

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Opens (and creates if needed) the SQLite database, then applies migrations.
pub async fn init_pool(data_dir: &Path) -> AppResult<SqlitePool> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| AppError::internal(format!("Cannot create data directory: {e}")))?;
    let db_path = data_dir.join("prd.sqlite");

    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
        .map_err(|e| AppError::internal(format!("Invalid SQLite path: {e}")))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| AppError::internal(format!("Migration failed: {e}")))?;

    // Adopt databases created by the legacy Node server (additive columns only).
    ensure_plan_columns(&pool).await?;
    sqlx::query("DELETE FROM documents WHERE trim(content) = ''")
        .execute(&pool)
        .await?;

    Ok(pool)
}

async fn ensure_plan_columns(pool: &SqlitePool) -> AppResult<()> {
    let rows = sqlx::query("PRAGMA table_info(plans)").fetch_all(pool).await?;
    let existing: Vec<String> = rows
        .iter()
        .filter_map(|r| r.try_get::<String, _>("name").ok())
        .collect();

    for (column, ddl) in [
        ("model_provider", "ALTER TABLE plans ADD COLUMN model_provider TEXT"),
        ("model_name", "ALTER TABLE plans ADD COLUMN model_name TEXT"),
    ] {
        if !existing.iter().any(|c| c == column) {
            sqlx::query(ddl).execute(pool).await?;
        }
    }
    Ok(())
}

/* --------------------------------- plans --------------------------------- */

const SELECT_PLAN_BY_ID: &str = "SELECT id, idea, language, title, step, status, tech_stack, extras, \
     question_answers, experience, budget, plan_type, prd_addon_reserved, paywall_seen, \
     roadmap, model_provider, model_name, created_at, updated_at FROM plans WHERE id = ?";

const SELECT_PLANS: &str = "SELECT id, idea, language, title, step, status, tech_stack, extras, \
     question_answers, experience, budget, plan_type, prd_addon_reserved, paywall_seen, \
     roadmap, model_provider, model_name, created_at, updated_at FROM plans ORDER BY updated_at DESC";

pub async fn create_plan(
    pool: &SqlitePool,
    idea: &str,
    language: &str,
    model_provider: Option<&str>,
    model_name: Option<&str>,
) -> AppResult<Plan> {
    let id = new_id();
    let ts = now_iso();
    let language = if language == "en" { "en" } else { "ms" };
    let idea: String = idea.chars().take(8000).collect();
    let tech = serde_json::to_string(&TechStack::default()).unwrap_or_else(|_| "{}".into());

    sqlx::query(
        "INSERT INTO plans (id, idea, language, step, status, tech_stack, model_provider, model_name, created_at, updated_at)
         VALUES (?, ?, ?, 1, 'draft', ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&idea)
    .bind(language)
    .bind(&tech)
    .bind(model_provider)
    .bind(model_name)
    .bind(&ts)
    .bind(&ts)
    .execute(pool)
    .await?;

    get_plan(pool, &id)
        .await?
        .ok_or_else(|| AppError::internal("Plan disappeared after insert"))
}

pub async fn get_plan(pool: &SqlitePool, id: &str) -> AppResult<Option<Plan>> {
    let row = sqlx::query_as::<_, PlanRow>(SELECT_PLAN_BY_ID)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(PlanRow::into_plan))
}

pub async fn list_plans(pool: &SqlitePool) -> AppResult<Vec<Plan>> {
    let rows = sqlx::query_as::<_, PlanRow>(SELECT_PLANS)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(PlanRow::into_plan).collect())
}

/// Sparse patch, mirroring the legacy `PATCH /api/plan/:id` semantics.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPatch {
    pub idea: Option<String>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub step: Option<i64>,
    pub status: Option<String>,
    pub experience: Option<String>,
    pub budget: Option<String>,
    pub plan_type: Option<String>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub tech_stack: Option<TechStack>,
    pub extras: Option<Vec<String>>,
    pub question_answers: Option<QuestionAnswers>,
    pub roadmap: Option<Roadmap>,
    pub prd_addon_reserved: Option<bool>,
    pub paywall_seen: Option<bool>,
    pub use_addon_prd: Option<bool>,
}

pub async fn update_plan(
    pool: &SqlitePool,
    id: &str,
    patch: PlanPatch,
) -> AppResult<Option<Plan>> {
    if get_plan(pool, id).await?.is_none() {
        return Ok(None);
    }

    let mut patch = patch;
    if patch.use_addon_prd == Some(true) {
        patch.prd_addon_reserved = Some(true);
        patch.plan_type = Some("pro".into());
    }

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("UPDATE plans SET ");
    let mut separated = qb.separated(", ");
    let mut touched = false;

    macro_rules! set_col {
        ($field:expr, $column:literal) => {
            if let Some(value) = $field {
                separated.push(concat!($column, " = ")).push_bind_unseparated(value);
                touched = true;
            }
        };
    }

    if let Some(language) = patch.language {
        let clean = if language == "en" { "en" } else { "ms" };
        separated.push("language = ").push_bind_unseparated(clean);
        touched = true;
    }
    set_col!(patch.idea, "idea");
    set_col!(patch.title, "title");
    set_col!(patch.step, "step");
    set_col!(patch.status, "status");
    set_col!(patch.experience, "experience");
    set_col!(patch.budget, "budget");
    set_col!(patch.plan_type, "plan_type");
    set_col!(patch.model_provider, "model_provider");
    set_col!(patch.model_name, "model_name");

    if let Some(tech) = patch.tech_stack {
        separated
            .push("tech_stack = ")
            .push_bind_unseparated(serde_json::to_string(&tech).unwrap_or_default());
        touched = true;
    }
    if let Some(extras) = patch.extras {
        separated
            .push("extras = ")
            .push_bind_unseparated(serde_json::to_string(&extras).unwrap_or_default());
        touched = true;
    }
    if let Some(qa) = patch.question_answers {
        separated
            .push("question_answers = ")
            .push_bind_unseparated(serde_json::to_string(&qa).unwrap_or_default());
        touched = true;
    }
    if let Some(roadmap) = patch.roadmap {
        separated
            .push("roadmap = ")
            .push_bind_unseparated(serde_json::to_string(&roadmap).unwrap_or_default());
        touched = true;
    }
    if let Some(flag) = patch.prd_addon_reserved {
        separated
            .push("prd_addon_reserved = ")
            .push_bind_unseparated(flag);
        touched = true;
    }
    if let Some(flag) = patch.paywall_seen {
        separated
            .push("paywall_seen = ")
            .push_bind_unseparated(flag);
        touched = true;
    }

    if !touched {
        return get_plan(pool, id).await;
    }

    separated.push("updated_at = ").push_bind_unseparated(now_iso());
    qb.push(" WHERE id = ").push_bind(id);
    qb.build().execute(pool).await?;

    get_plan(pool, id).await
}

pub async fn remove_plan(pool: &SqlitePool, id: &str) -> AppResult<()> {
    for sql in [
        "DELETE FROM rag_chunks_fts WHERE plan_id = ?",
        "DELETE FROM rag_chunks WHERE plan_id = ?",
        "DELETE FROM documents WHERE plan_id = ?",
        "DELETE FROM chat_messages WHERE plan_id = ?",
        "DELETE FROM features WHERE plan_id = ?",
        "DELETE FROM tasks WHERE plan_id = ?",
        "DELETE FROM attachments WHERE plan_id = ?",
    ] {
        sqlx::query(sql).bind(id).execute(pool).await?;
    }
    sqlx::query("DELETE FROM plans WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/* ------------------------------- documents ------------------------------- */

pub async fn list_documents(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<DocumentVersion>> {
    let rows = sqlx::query_as::<_, DocumentRow>(
        "SELECT id, plan_id, content, version, created_at FROM documents
         WHERE plan_id = ? ORDER BY version DESC",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(DocumentVersion::from).collect())
}

pub async fn latest_document(pool: &SqlitePool, plan_id: &str) -> AppResult<Option<DocumentVersion>> {
    Ok(list_documents(pool, plan_id).await?.into_iter().next())
}

pub async fn save_document(
    pool: &SqlitePool,
    plan_id: &str,
    content: &str,
) -> AppResult<Vec<DocumentVersion>> {
    let next_version = latest_document(pool, plan_id)
        .await?
        .map(|d| d.version + 1)
        .unwrap_or(1);

    sqlx::query(
        "INSERT INTO documents (id, plan_id, content, version, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(plan_id)
    .bind(content)
    .bind(next_version)
    .bind(now_iso())
    .execute(pool)
    .await?;

    list_documents(pool, plan_id).await
}

/* ---------------------------------- chat --------------------------------- */

pub async fn list_chat(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<ChatMessage>> {
    let rows = sqlx::query_as::<_, ChatRow>(
        "SELECT id, plan_id, role, content, created_at FROM chat_messages
         WHERE plan_id = ? ORDER BY created_at ASC",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(ChatRow::into_message).collect())
}

pub async fn add_chat(
    pool: &SqlitePool,
    plan_id: &str,
    role: &str,
    text: &str,
) -> AppResult<ChatMessage> {
    let id = new_id();
    let ts = now_iso();
    let parts = vec![ChatPart {
        kind: "text".into(),
        text: text.to_string(),
    }];
    sqlx::query(
        "INSERT INTO chat_messages (id, plan_id, role, content, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(plan_id)
    .bind(role)
    .bind(serde_json::to_string(&parts).unwrap_or_else(|_| "[]".into()))
    .bind(&ts)
    .execute(pool)
    .await?;

    Ok(ChatMessage {
        id,
        plan_id: plan_id.to_string(),
        role: role.to_string(),
        content: parts,
        created_at: ts,
    })
}

/* -------------------------------- features ------------------------------- */

pub async fn list_features(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<GeneratedFeature>> {
    let rows = sqlx::query_as::<_, FeatureRow>(
        "SELECT id, plan_id, parent_id, name, summary FROM features
         WHERE plan_id = ? ORDER BY order_index ASC",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(GeneratedFeature::from).collect())
}

pub async fn replace_features(
    pool: &SqlitePool,
    plan_id: &str,
    list: &[(Option<String>, Option<String>, String, Option<String>)],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM features WHERE plan_id = ?")
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;

    for (index, (id, parent_id, name, summary)) in list.iter().enumerate() {
        sqlx::query(
            "INSERT INTO features (id, plan_id, parent_id, name, summary, order_index)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id.clone().unwrap_or_else(new_id))
        .bind(plan_id)
        .bind(parent_id)
        .bind(name)
        .bind(summary)
        .bind(index as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Rebuilds the persisted feature tree from an approved roadmap while preserving
/// stable IDs for features that already existed (matched by id, then by name).
pub async fn sync_roadmap_features(
    pool: &SqlitePool,
    plan_id: &str,
    roadmap: &Roadmap,
) -> AppResult<Vec<GeneratedFeature>> {
    let existing = list_features(pool, plan_id).await?;
    let mut by_id: HashMap<String, GeneratedFeature> = HashMap::new();
    let mut by_name: HashMap<String, GeneratedFeature> = HashMap::new();
    for f in existing.into_iter().filter(|f| f.parent_id.is_none()) {
        by_name.insert(f.name.trim().to_lowercase(), f.clone());
        by_id.insert(f.id.clone(), f);
    }

    let mut rows: Vec<(Option<String>, Option<String>, String, Option<String>)> = Vec::new();
    let mut parent_id_by_name: HashMap<String, String> = HashMap::new();

    for feature in &roadmap.features {
        let name = feature.name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let matched = feature
            .id
            .as_ref()
            .and_then(|id| by_id.get(id))
            .or_else(|| by_name.get(&name.to_lowercase()));
        let id = feature
            .id
            .clone()
            .or_else(|| matched.map(|m| m.id.clone()))
            .unwrap_or_else(new_id);
        parent_id_by_name.insert(name.clone(), id.clone());
        rows.push((
            Some(id),
            None,
            name,
            feature.summary.trim().to_string().into_option(),
        ));
    }

    for sub in &roadmap.sub_features {
        let name = sub.name.trim().to_string();
        let parent_name = sub.parent_name.trim().to_string();
        if name.is_empty() || parent_name.is_empty() {
            continue;
        }
        let Some(parent_id) = parent_id_by_name.get(&parent_name) else {
            continue;
        };
        rows.push((
            Some(sub.id.clone().unwrap_or_else(new_id)),
            Some(parent_id.clone()),
            name,
            sub.summary.trim().to_string().into_option(),
        ));
    }

    replace_features(pool, plan_id, &rows).await?;
    list_features(pool, plan_id).await
}

trait IntoOption {
    fn into_option(self) -> Option<String>;
}

impl IntoOption for String {
    fn into_option(self) -> Option<String> {
        if self.is_empty() {
            None
        } else {
            Some(self)
        }
    }
}

/* --------------------------------- tasks --------------------------------- */

pub async fn list_tasks(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<GeneratedTask>> {
    let rows = sqlx::query_as::<_, TaskRow>(
        "SELECT id, plan_id, feature_id, title, description, status FROM tasks
         WHERE plan_id = ? ORDER BY order_index ASC",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(GeneratedTask::from).collect())
}

pub struct NewTask {
    pub id: Option<String>,
    pub feature_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub status: Option<String>,
}

pub async fn replace_tasks(
    pool: &SqlitePool,
    plan_id: &str,
    list: &[NewTask],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM tasks WHERE plan_id = ?")
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;

    for (index, task) in list.iter().enumerate() {
        sqlx::query(
            "INSERT INTO tasks (id, plan_id, feature_id, title, description, status, order_index)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(task.id.clone().unwrap_or_else(new_id))
        .bind(plan_id)
        .bind(&task.feature_id)
        .bind(&task.title)
        .bind(&task.description)
        .bind(task.status.clone().unwrap_or_else(|| "todo".into()))
        .bind(index as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn set_task_status(
    pool: &SqlitePool,
    task_id: &str,
    status: &str,
) -> AppResult<Option<GeneratedTask>> {
    let clean = match status {
        "in_progress" | "done" => status,
        _ => "todo",
    };
    sqlx::query("UPDATE tasks SET status = ? WHERE id = ?")
        .bind(clean)
        .bind(task_id)
        .execute(pool)
        .await?;

    let row = sqlx::query_as::<_, TaskRow>(
        "SELECT id, plan_id, feature_id, title, description, status FROM tasks WHERE id = ?",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(GeneratedTask::from))
}

/* ------------------------------ attachments ------------------------------ */

pub async fn list_attachments(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<Attachment>> {
    let rows = sqlx::query_as::<_, AttachmentRow>(
        "SELECT id, plan_id, file_name, mime_type, size_bytes, text, status, error, created_at
         FROM attachments WHERE plan_id = ? ORDER BY created_at ASC",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Attachment::from).collect())
}

pub async fn add_attachment(
    pool: &SqlitePool,
    plan_id: &str,
    file_name: &str,
    mime_type: &str,
    text: &str,
) -> AppResult<Attachment> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO attachments (id, plan_id, file_name, mime_type, size_bytes, text, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'ready', ?)",
    )
    .bind(&id)
    .bind(plan_id)
    .bind(file_name)
    .bind(mime_type)
    .bind(text.len() as i64)
    .bind(text)
    .bind(now_iso())
    .execute(pool)
    .await?;

    list_attachments(pool, plan_id)
        .await?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| AppError::internal("Attachment disappeared after insert"))
}

pub async fn remove_attachment(
    pool: &SqlitePool,
    plan_id: &str,
    attachment_id: &str,
) -> AppResult<()> {
    sqlx::query("DELETE FROM attachments WHERE plan_id = ? AND id = ?")
        .bind(plan_id)
        .bind(attachment_id)
        .execute(pool)
        .await?;
    Ok(())
}

/* -------------------------------- settings ------------------------------- */

pub async fn get_setting(pool: &SqlitePool, key: &str) -> AppResult<Option<serde_json::Value>> {
    let row = sqlx::query("SELECT value FROM app_settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|r| {
        r.try_get::<String, _>("value")
            .ok()
            .and_then(|v| serde_json::from_str(&v).ok())
    }))
}

pub async fn set_setting(
    pool: &SqlitePool,
    key: &str,
    value: &serde_json::Value,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(key)
    .bind(serde_json::to_string(value).unwrap_or_else(|_| "null".into()))
    .bind(now_iso())
    .execute(pool)
    .await?;
    Ok(())
}
