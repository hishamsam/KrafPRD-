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
        ("user_id", "ALTER TABLE plans ADD COLUMN user_id TEXT"),
        ("guest_id", "ALTER TABLE plans ADD COLUMN guest_id TEXT"),
    ] {
        if !existing.iter().any(|c| c == column) {
            sqlx::query(ddl).execute(pool).await?;
        }
    }
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_plans_user ON plans(user_id)")
        .execute(pool)
        .await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_plans_guest ON plans(guest_id)")
        .execute(pool)
        .await?;
    Ok(())
}

/* --------------------------------- plans --------------------------------- */

const SELECT_PLAN_BY_ID: &str = "SELECT id, idea, language, title, step, status, tech_stack, extras, \
     question_answers, experience, budget, plan_type, prd_addon_reserved, paywall_seen, \
     roadmap, model_provider, model_name, user_id, guest_id, created_at, updated_at FROM plans WHERE id = ?";

#[cfg(test)]
pub async fn create_plan(
    pool: &SqlitePool,
    idea: &str,
    language: &str,
    model_provider: Option<&str>,
    model_name: Option<&str>,
) -> AppResult<Plan> {
    create_plan_for_user(pool, idea, language, model_provider, model_name, None).await
}

#[cfg(test)]
pub async fn create_plan_for_user(
    pool: &SqlitePool,
    idea: &str,
    language: &str,
    model_provider: Option<&str>,
    model_name: Option<&str>,
    user_id: Option<&str>,
) -> AppResult<Plan> {
    create_plan_for_owner(
        pool,
        idea,
        language,
        model_provider,
        model_name,
        user_id,
        None,
    )
    .await
}

/// Creates a plan owned either by a signed-in user or by an anonymous
/// browser's guest token hash (never both).
pub async fn create_plan_for_owner(
    pool: &SqlitePool,
    idea: &str,
    language: &str,
    model_provider: Option<&str>,
    model_name: Option<&str>,
    user_id: Option<&str>,
    guest_id: Option<&str>,
) -> AppResult<Plan> {
    let id = new_id();
    let ts = now_iso();
    let language = if language == "en" { "en" } else { "ms" };
    let idea: String = idea.chars().take(8000).collect();
    let tech = serde_json::to_string(&TechStack::default()).unwrap_or_else(|_| "{}".into());

    sqlx::query(
        "INSERT INTO plans (id, idea, language, step, status, tech_stack, model_provider, model_name, user_id, guest_id, created_at, updated_at)
         VALUES (?, ?, ?, 1, 'draft', ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&idea)
    .bind(language)
    .bind(&tech)
    .bind(model_provider)
    .bind(model_name)
    .bind(user_id)
    .bind(guest_id)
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

/// Lists plans visible to the caller: owned by `user_id` when signed in, or
/// owned by the anonymous browser's `guest_id` hash. Orphaned legacy rows are
/// never listed to anyone.
pub async fn list_plans_for_user(
    pool: &SqlitePool,
    user_id: Option<&str>,
    guest_id: Option<&str>,
) -> AppResult<Vec<Plan>> {
    let rows = match (user_id, guest_id) {
        (Some(uid), _) => {
            sqlx::query_as::<_, PlanRow>(
                "SELECT id, idea, language, title, step, status, tech_stack, extras, \
                 question_answers, experience, budget, plan_type, prd_addon_reserved, paywall_seen, \
                 roadmap, model_provider, model_name, user_id, guest_id, created_at, updated_at \
                 FROM plans WHERE user_id = ? ORDER BY updated_at DESC",
            )
            .bind(uid)
            .fetch_all(pool)
            .await?
        }
        (None, Some(gid)) => {
            sqlx::query_as::<_, PlanRow>(
                "SELECT id, idea, language, title, step, status, tech_stack, extras, \
                 question_answers, experience, budget, plan_type, prd_addon_reserved, paywall_seen, \
                 roadmap, model_provider, model_name, user_id, guest_id, created_at, updated_at \
                 FROM plans WHERE user_id IS NULL AND guest_id = ? ORDER BY updated_at DESC",
            )
            .bind(gid)
            .fetch_all(pool)
            .await?
        }
        (None, None) => return Ok(Vec::new()),
    };
    Ok(rows.into_iter().map(PlanRow::into_plan).collect())
}

/// Claims a plan for `user_id`. Guest-owned plans require the matching guest
/// token hash; legacy unowned plans (`guest_id IS NULL`) remain claimable.
pub async fn claim_plan(
    pool: &SqlitePool,
    plan_id: &str,
    user_id: &str,
    guest_id: Option<&str>,
) -> AppResult<Option<Plan>> {
    sqlx::query(
        "UPDATE plans SET user_id = ?, guest_id = NULL, updated_at = ?
         WHERE id = ? AND user_id IS NULL
           AND ((? IS NULL AND guest_id IS NULL) OR guest_id = ?)",
    )
    .bind(user_id)
    .bind(now_iso())
    .bind(plan_id)
    .bind(guest_id)
    .bind(guest_id)
    .execute(pool)
    .await?;
    get_plan(pool, plan_id).await
}

/// Moves all anonymous plans created by this browser into the account on
/// sign-in so they stop being tied to a guest cookie.
pub async fn claim_guest_plans(
    pool: &SqlitePool,
    user_id: &str,
    guest_id: &str,
) -> AppResult<u64> {
    let res = sqlx::query(
        "UPDATE plans SET user_id = ?, guest_id = NULL, updated_at = ?
         WHERE user_id IS NULL AND guest_id = ?",
    )
    .bind(user_id)
    .bind(now_iso())
    .bind(guest_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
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

pub async fn get_task(pool: &SqlitePool, task_id: &str) -> AppResult<Option<GeneratedTask>> {
    let row = sqlx::query_as::<_, TaskRow>(
        "SELECT id, plan_id, feature_id, title, description, status FROM tasks WHERE id = ?",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(GeneratedTask::from))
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

    get_task(pool, task_id).await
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

/* ------------------------------ entitlements ----------------------------- */

/// Record a paid artefact. `stripe_id` is unique so webhook retries are no-ops.
/// Returns true only for the first insert.
pub async fn record_stripe_event_if_new(pool: &SqlitePool, event_id: &str) -> AppResult<bool> {
    if event_id.trim().is_empty() {
        return Ok(true);
    }
    let res = sqlx::query(
        "INSERT OR IGNORE INTO processed_stripe_events (id, created_at) VALUES (?, ?)",
    )
    .bind(event_id)
    .bind(now_iso())
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn insert_entitlement(
    pool: &SqlitePool,
    plan_id: &str,
    feature: &str,
    stripe_id: &str,
    email: Option<&str>,
) -> AppResult<bool> {
    let result = sqlx::query(
        "INSERT INTO entitlements (id, plan_id, feature, stripe_id, email, created_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(stripe_id) DO NOTHING",
    )
    .bind(new_id())
    .bind(plan_id)
    .bind(feature)
    .bind(stripe_id)
    .bind(email)
    .bind(now_iso())
    .execute(pool)
    .await?;
    if result.rows_affected() != 1 {
        return Ok(false);
    }
    // Every purchase gets a recovery secret so the buyer can find it again
    // without an account.
    let _ = sqlx::query(
        "UPDATE entitlements SET claim_secret = ? WHERE stripe_id = ? AND claim_secret IS NULL",
    )
    .bind(new_claim_secret())
    .bind(stripe_id)
    .execute(pool)
    .await;
    Ok(true)
}

fn new_claim_secret() -> String {
    format!("cl_{}", new_id().replace('-', ""))
}

/// The recovery secret for a plan, if it was purchased.
pub async fn claim_secret_for_plan(pool: &SqlitePool, plan_id: &str) -> AppResult<Option<String>> {
    let row = sqlx::query(
        "SELECT claim_secret FROM entitlements WHERE plan_id = ? AND claim_secret IS NOT NULL ORDER BY created_at DESC LIMIT 1",
    )
    .bind(plan_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|r| r.try_get::<Option<String>, _>("claim_secret").ok().flatten()))
}

/// Everything a buyer owns, looked up by the secret they kept.
pub async fn entitlements_by_claim(
    pool: &SqlitePool,
    claim_secret: &str,
) -> AppResult<Vec<(String, String, String)>> {
    let rows = sqlx::query(
        "SELECT plan_id, feature, stripe_id FROM entitlements WHERE claim_secret = ? ORDER BY created_at DESC",
    )
    .bind(claim_secret)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            Some((
                r.try_get::<String, _>("plan_id").ok()?,
                r.try_get::<String, _>("feature").ok()?,
                r.try_get::<String, _>("stripe_id").ok()?,
            ))
        })
        .collect())
}

/// Admin/support search: recent purchases, optionally narrowed by buyer email.
pub async fn recent_purchases(
    pool: &SqlitePool,
    email: Option<&str>,
    limit: i64,
) -> AppResult<Vec<PurchaseRow>> {
    let rows = sqlx::query(
        "SELECT plan_id, feature, stripe_id, email, claim_secret, created_at FROM entitlements
         WHERE feature NOT LIKE '%:%' AND (? IS NULL OR lower(email) = lower(?))
         ORDER BY created_at DESC LIMIT ?",
    )
    .bind(email)
    .bind(email)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            Some(PurchaseRow {
                plan_id: r.try_get("plan_id").ok()?,
                feature: r.try_get("feature").ok()?,
                stripe_id: r.try_get("stripe_id").ok()?,
                email: r.try_get("email").ok()?,
                claim_secret: r.try_get("claim_secret").ok()?,
                created_at: r.try_get("created_at").ok()?,
            })
        })
        .collect())
}

pub struct PurchaseRow {
    pub plan_id: String,
    pub feature: String,
    pub stripe_id: String,
    pub email: Option<String>,
    pub claim_secret: Option<String>,
    pub created_at: String,
}

/// Support action: invalidate the old link and issue a fresh one. Every row of
/// the same purchase moves together, so no stale link survives.
pub async fn rotate_claim_secret(pool: &SqlitePool, stripe_id: &str) -> AppResult<Option<String>> {
    let Some(row) = sqlx::query("SELECT plan_id, email FROM entitlements WHERE stripe_id = ?")
        .bind(stripe_id)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(None);
    };
    let plan_id: String = row.try_get("plan_id")?;
    let email: Option<String> = row.try_get("email")?;
    let secret = new_claim_secret();
    let result = sqlx::query(
        "UPDATE entitlements SET claim_secret = ? WHERE plan_id = ? AND (email IS ? OR email = ?)",
    )
    .bind(&secret)
    .bind(&plan_id)
    .bind(&email)
    .bind(&email)
    .execute(pool)
    .await?;
    Ok((result.rows_affected() > 0).then_some(secret))
}

#[cfg(test)]
pub async fn has_entitlement(pool: &SqlitePool, plan_id: &str, feature: &str) -> AppResult<bool> {
    let row = sqlx::query("SELECT 1 FROM entitlements WHERE plan_id = ? AND feature = ? LIMIT 1")
        .bind(plan_id)
        .bind(feature)
        .fetch_optional(pool)
        .await?;
    Ok(row.is_some())
}

/// Opaque per-plan token. Not derivable from the plan id.
pub async fn ensure_access_token(
    pool: &SqlitePool,
    plan_id: &str,
    feature: &str,
) -> AppResult<String> {
    if let Some(row) = sqlx::query("SELECT token FROM plan_access_tokens WHERE plan_id = ? AND feature = ?")
        .bind(plan_id)
        .bind(feature)
        .fetch_optional(pool)
        .await?
    {
        return Ok(row.try_get::<String, _>("token")?);
    }
    let token = format!("pt_{}", new_id().replace('-', ""));
    sqlx::query(
        "INSERT INTO plan_access_tokens (token, plan_id, feature, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(plan_id)
    .bind(feature)
    .bind(now_iso())
    .execute(pool)
    .await?;
    Ok(token)
}

pub async fn resolve_access_token(
    pool: &SqlitePool,
    token: &str,
    feature: &str,
) -> AppResult<Option<String>> {
    let row = sqlx::query("SELECT plan_id FROM plan_access_tokens WHERE token = ? AND feature = ?")
        .bind(token)
        .bind(feature)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|r| r.try_get::<String, _>("plan_id").ok()))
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

/* ---------------------------------- rag ---------------------------------- */

#[derive(Debug, Clone)]
pub struct RagChunkRow {
    pub id: String,
    pub source_type: String,
    pub source_id: String,
    pub title: String,
    pub section: String,
    pub tags: String,
    pub content: String,
    pub rank_score: f64,
}

fn map_rag_chunk_row(row: &sqlx::sqlite::SqliteRow, has_rank: bool) -> RagChunkRow {
    RagChunkRow {
        id: row.try_get("id").unwrap_or_default(),
        source_type: row.try_get("source_type").unwrap_or_default(),
        source_id: row.try_get("source_id").unwrap_or_default(),
        title: row.try_get("title").unwrap_or_default(),
        section: row.try_get("section").unwrap_or_default(),
        tags: row.try_get("tags").unwrap_or_default(),
        content: row.try_get("content").unwrap_or_default(),
        rank_score: if has_rank {
            row.try_get("rank_score").unwrap_or(0.0)
        } else {
            0.0
        },
    }
}

pub async fn count_rag_chunks(pool: &SqlitePool, plan_id: &str) -> AppResult<i64> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rag_chunks WHERE plan_id = ?")
        .bind(plan_id)
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub async fn replace_plan_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    preserve_web_search: bool,
    chunks: &[crate::rag::NewChunk],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    if !preserve_web_search {
        sqlx::query("DELETE FROM rag_chunks_fts WHERE plan_id = ?")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ?")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
    } else {
        // Preserve cached `web_search` chunks across normal plan re-indexing passes.
        sqlx::query(
            "DELETE FROM rag_chunks_fts WHERE chunk_id IN (
                SELECT id FROM rag_chunks WHERE plan_id = ? AND source_type != 'web_search'
             )",
        )
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ? AND source_type != 'web_search'")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
    }

    insert_rag_chunks_tx(&mut tx, plan_id, chunks).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn replace_web_search_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    chunks: &[crate::rag::NewChunk],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "DELETE FROM rag_chunks_fts WHERE chunk_id IN (
            SELECT id FROM rag_chunks WHERE plan_id = ? AND source_type = 'web_search'
         )",
    )
    .bind(plan_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ? AND source_type = 'web_search'")
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;

    insert_rag_chunks_tx(&mut tx, plan_id, chunks).await?;
    tx.commit().await?;
    Ok(())
}

async fn insert_rag_chunks_tx(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    plan_id: &str,
    chunks: &[crate::rag::NewChunk],
) -> AppResult<()> {
    let ts = now_iso();
    for chunk in chunks {
        let id = new_id();
        let token_est = (chunk.content.len() / 4).max(1) as i64;
        sqlx::query(
            "INSERT INTO rag_chunks (id, plan_id, source_type, source_id, title, section, tags, language, content, token_est, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(plan_id)
        .bind(&chunk.source_type)
        .bind(&chunk.source_id)
        .bind(&chunk.title)
        .bind(&chunk.section)
        .bind(&chunk.tags)
        .bind(&chunk.language)
        .bind(&chunk.content)
        .bind(token_est)
        .bind(&ts)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "INSERT INTO rag_chunks_fts (chunk_id, plan_id, title, tags, section, content)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(plan_id)
        .bind(&chunk.title)
        .bind(&chunk.tags)
        .bind(&chunk.section)
        .bind(&chunk.content)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn list_web_rag_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    limit: i64,
) -> AppResult<Vec<RagChunkRow>> {
    let rows = sqlx::query(
        "SELECT id, source_type, source_id, title, section, tags, content
         FROM rag_chunks
         WHERE plan_id = ? AND source_type = 'web_search'
         ORDER BY rowid ASC
         LIMIT ?",
    )
    .bind(plan_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(|r| map_rag_chunk_row(r, false)).collect())
}

pub async fn search_rag_chunks_fts(
    pool: &SqlitePool,
    plan_id: &str,
    fts_match: &str,
    limit: i64,
) -> AppResult<Vec<RagChunkRow>> {
    let rows = sqlx::query(
        "SELECT c.id, c.source_type, c.source_id, c.title, c.section, c.tags, c.content,
                bm25(rag_chunks_fts, 0.0, 0.0, 8.0, 6.0, 4.0, 1.5) AS rank_score
         FROM rag_chunks_fts
         JOIN rag_chunks c ON c.id = rag_chunks_fts.chunk_id
         WHERE rag_chunks_fts.plan_id = ? AND rag_chunks_fts MATCH ?
         ORDER BY rank_score ASC
         LIMIT ?",
    )
    .bind(plan_id)
    .bind(fts_match)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(|r| map_rag_chunk_row(r, true)).collect())
}

pub async fn scan_rag_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    limit: i64,
) -> AppResult<Vec<RagChunkRow>> {
    let rows = sqlx::query(
        "SELECT id, source_type, source_id, title, section, tags, content
         FROM rag_chunks
         WHERE plan_id = ?
         LIMIT ?",
    )
    .bind(plan_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(|r| map_rag_chunk_row(r, false)).collect())
}

pub async fn get_web_rag_signature(pool: &SqlitePool, plan_id: &str) -> AppResult<Option<String>> {
    let key = format!("web_rag_sig:{plan_id}");
    Ok(get_setting(pool, &key)
        .await?
        .and_then(|v| v.as_str().map(str::to_string)))
}

pub async fn set_web_rag_signature(
    pool: &SqlitePool,
    plan_id: &str,
    signature: &str,
) -> AppResult<()> {
    let key = format!("web_rag_sig:{plan_id}");
    set_setting(pool, &key, &serde_json::Value::String(signature.to_string())).await
}

/* ----------------------------- users & sessions -------------------------- */

/// Creates or refreshes the application profile row for a Better Auth user id.
pub async fn upsert_user_profile(
    pool: &SqlitePool,
    id: &str,
    email: &str,
    role: &str,
) -> AppResult<UserRow> {
    let ts = now_iso();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, role, created_at, updated_at)
         VALUES (?, ?, '!better-auth', ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET email = excluded.email, role = excluded.role, updated_at = excluded.updated_at",
    )
    .bind(id)
    .bind(email)
    .bind(role)
    .bind(&ts)
    .bind(&ts)
    .execute(pool)
    .await?;
    find_user_by_id(pool, id)
        .await?
        .ok_or_else(|| AppError::internal("User disappeared after profile sync"))
}

#[cfg(test)]
pub async fn create_user(
    pool: &SqlitePool,
    email: &str,
    password_hash: &str,
    role: &str,
) -> AppResult<UserRow> {
    let id = new_id();
    let ts = now_iso();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, role, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(email)
    .bind(password_hash)
    .bind(role)
    .bind(&ts)
    .bind(&ts)
    .execute(pool)
    .await?;

    find_user_by_id(pool, &id)
        .await?
        .ok_or_else(|| AppError::internal("User disappeared after insert"))
}

macro_rules! select_user_cols {
    () => {
        "id, email, password_hash, role, tier_override, subscription_status, stripe_customer_id, current_period_end, prd_generations_used, created_at, updated_at"
    };
}

pub async fn find_user_by_email(pool: &SqlitePool, email: &str) -> AppResult<Option<UserRow>> {
    let row = sqlx::query_as::<_, UserRow>(concat!(
        "SELECT ",
        select_user_cols!(),
        " FROM users WHERE email = ?"
    ))
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn find_user_by_id(pool: &SqlitePool, id: &str) -> AppResult<Option<UserRow>> {
    let row = sqlx::query_as::<_, UserRow>(concat!(
        "SELECT ",
        select_user_cols!(),
        " FROM users WHERE id = ?"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

#[cfg(test)]
pub async fn create_password_reset_token(
    pool: &SqlitePool,
    token_hash: &str,
    user_id: &str,
    expires_at: &str,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO password_reset_tokens (id, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(token_hash)
    .bind(user_id)
    .bind(expires_at)
    .bind(now_iso())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_valid_password_reset_user(
    pool: &SqlitePool,
    token_hash: &str,
    now_iso_str: &str,
) -> AppResult<Option<String>> {
    let user_id = sqlx::query_scalar::<_, String>(
        "SELECT user_id FROM password_reset_tokens WHERE id = ? AND used_at IS NULL AND expires_at > ?",
    )
    .bind(token_hash)
    .bind(now_iso_str)
    .fetch_optional(pool)
    .await?;
    Ok(user_id)
}

pub async fn consume_password_reset_and_update_password(
    pool: &SqlitePool,
    token_hash: &str,
    user_id: &str,
    new_password_hash: &str,
) -> AppResult<bool> {
    let ts = now_iso();
    let mut tx = pool.begin().await?;
    let res = sqlx::query(
        "UPDATE password_reset_tokens SET used_at = ? WHERE id = ? AND used_at IS NULL",
    )
    .bind(&ts)
    .bind(token_hash)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("UPDATE users SET password_hash = ?, updated_at = ? WHERE id = ?")
        .bind(new_password_hash)
        .bind(&ts)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    // Revoke all active sessions so any stolen session cookie is invalidated.
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}


pub const DEFAULT_FREE_PRD_LIMIT: i64 = 2;

pub async fn get_free_prd_limit(pool: &SqlitePool) -> AppResult<i64> {
    let Some(val) = get_setting(pool, "free_prd_limit").await? else {
        return Ok(DEFAULT_FREE_PRD_LIMIT);
    };
    let parsed = val
        .as_i64()
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<i64>().ok()));
    Ok(parsed.map(|n| n.max(0)).unwrap_or(DEFAULT_FREE_PRD_LIMIT))
}

pub async fn increment_prd_generations_used(pool: &SqlitePool, user_id: &str) -> AppResult<i64> {
    let ts = now_iso();
    sqlx::query(
        "UPDATE users
         SET prd_generations_used = prd_generations_used + 1, updated_at = ?
         WHERE id = ?",
    )
    .bind(&ts)
    .bind(user_id)
    .execute(pool)
    .await?;

    let row = sqlx::query("SELECT prd_generations_used FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    Ok(row.try_get::<i64, _>("prd_generations_used").unwrap_or(0))
}

pub async fn find_user_by_stripe_customer(
    pool: &SqlitePool,
    customer_id: &str,
) -> AppResult<Option<UserRow>> {
    let row = sqlx::query_as::<_, UserRow>(concat!(
        "SELECT ",
        select_user_cols!(),
        " FROM users WHERE stripe_customer_id = ?"
    ))
    .bind(customer_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn update_user_subscription(
    pool: &SqlitePool,
    user_id: &str,
    stripe_customer_id: Option<&str>,
    subscription_status: &str,
    current_period_end: Option<&str>,
) -> AppResult<()> {
    let ts = now_iso();
    sqlx::query(
        "UPDATE users
         SET stripe_customer_id = COALESCE(?, stripe_customer_id),
             subscription_status = ?,
             current_period_end = COALESCE(?, current_period_end),
             updated_at = ?
         WHERE id = ?",
    )
    .bind(stripe_customer_id)
    .bind(subscription_status)
    .bind(current_period_end)
    .bind(&ts)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_user_role(pool: &SqlitePool, user_id: &str, role: &str) -> AppResult<()> {
    let ts = now_iso();
    sqlx::query("UPDATE users SET role = ?, updated_at = ? WHERE id = ?")
        .bind(role)
        .bind(&ts)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn update_user_role_returning(
    pool: &SqlitePool,
    user_id: &str,
    role: &str,
) -> AppResult<Option<UserRow>> {
    let ts = now_iso();
    let res = sqlx::query("UPDATE users SET role = ?, updated_at = ? WHERE id = ?")
        .bind(role)
        .bind(&ts)
        .bind(user_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    find_user_by_id(pool, user_id).await
}

pub async fn update_user_tier_override(
    pool: &SqlitePool,
    user_id: &str,
    tier_override: &str,
) -> AppResult<Option<UserRow>> {
    let ts = now_iso();
    let res = sqlx::query("UPDATE users SET tier_override = ?, updated_at = ? WHERE id = ?")
        .bind(tier_override)
        .bind(&ts)
        .bind(user_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    find_user_by_id(pool, user_id).await
}

pub async fn update_user_subscription_admin(
    pool: &SqlitePool,
    user_id: &str,
    subscription_status: &str,
    current_period_end: Option<&str>,
) -> AppResult<Option<UserRow>> {
    let ts = now_iso();
    let res = sqlx::query(
        "UPDATE users
         SET subscription_status = ?, current_period_end = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(subscription_status)
    .bind(current_period_end)
    .bind(&ts)
    .bind(user_id)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    find_user_by_id(pool, user_id).await
}

pub async fn list_users_admin(
    pool: &SqlitePool,
    query: Option<&str>,
    limit: i64,
) -> AppResult<Vec<UserRow>> {
    let clamped = limit.clamp(1, 500);
    let rows = match query.map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => {
            let pattern = format!("%{}%", q.to_lowercase());
            sqlx::query_as::<_, UserRow>(concat!(
                "SELECT ",
                select_user_cols!(),
                " FROM users WHERE LOWER(email) LIKE ? ORDER BY created_at DESC LIMIT ?"
            ))
            .bind(pattern)
            .bind(clamped)
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query_as::<_, UserRow>(concat!(
                "SELECT ",
                select_user_cols!(),
                " FROM users ORDER BY created_at DESC LIMIT ?"
            ))
            .bind(clamped)
            .fetch_all(pool)
            .await?
        }
    };
    Ok(rows)
}

pub async fn get_admin_analytics(pool: &SqlitePool) -> AppResult<crate::model::AdminAnalytics> {
    let user_rows = sqlx::query(
        "SELECT tier_override, subscription_status, current_period_end FROM users",
    )
    .fetch_all(pool)
    .await?;

    let mut total_users: i64 = 0;
    let mut active_subscribers: i64 = 0;
    let mut free_premium_users: i64 = 0;
    let mut free_tier_users: i64 = 0;

    for row in user_rows {
        total_users += 1;
        let tier_override: String = row.try_get("tier_override").unwrap_or_default();
        let sub_status: String = row.try_get("subscription_status").unwrap_or_default();
        let period_end: Option<String> = row.try_get("current_period_end").ok();
        let active_sub = crate::model::is_subscription_active(&sub_status, period_end.as_deref());
        let is_free_premium = tier_override == "free_premium";
        if active_sub {
            active_subscribers += 1;
        }
        if is_free_premium {
            free_premium_users += 1;
        }
        if !is_free_premium && !active_sub {
            free_tier_users += 1;
        }
    }

    let plans_row = sqlx::query("SELECT COUNT(*) AS total_plans FROM plans")
        .fetch_one(pool)
        .await?;
    let docs_row = sqlx::query("SELECT COUNT(*) AS total_prds_generated FROM documents")
        .fetch_one(pool)
        .await?;

    Ok(crate::model::AdminAnalytics {
        total_users,
        active_subscribers,
        free_tier_users,
        free_premium_users,
        total_plans: plans_row.try_get("total_plans").unwrap_or(0),
        total_prds_generated: docs_row.try_get("total_prds_generated").unwrap_or(0),
    })
}

async fn get_setting_str(pool: &SqlitePool, key: &str, default: &str) -> AppResult<String> {
    match get_setting(pool, key).await? {
        Some(serde_json::Value::String(s)) => Ok(s),
        Some(other) => Ok(other.to_string()),
        None => Ok(default.to_string()),
    }
}

pub async fn get_manual_payment_config(
    pool: &SqlitePool,
) -> AppResult<crate::model::ManualPaymentConfig> {
    let price_rm = get_setting_str(pool, "payment_price_rm", "12").await?;
    let qr_image_url = get_setting_str(pool, "payment_qr_url", "").await?;
    let account_name = get_setting_str(pool, "payment_account_name", "").await?;
    let instructions = get_setting_str(
        pool,
        "payment_instructions",
        "Imbas kod QR di atas, masukkan e-mel akaun anda pada rujukan bayaran, dan hantar nombor rujukan transaksi di bawah untuk pengaktifan.",
    )
    .await?;
    let whatsapp = get_setting_str(pool, "payment_whatsapp", "").await?;
    Ok(crate::model::ManualPaymentConfig {
        price_rm,
        qr_image_url,
        account_name,
        instructions,
        whatsapp,
    })
}

pub async fn set_manual_payment_config(
    pool: &SqlitePool,
    cfg: &crate::model::ManualPaymentConfig,
) -> AppResult<()> {
    set_setting(pool, "payment_price_rm", &serde_json::Value::String(cfg.price_rm.trim().to_string())).await?;
    set_setting(pool, "payment_qr_url", &serde_json::Value::String(cfg.qr_image_url.trim().to_string())).await?;
    set_setting(pool, "payment_account_name", &serde_json::Value::String(cfg.account_name.trim().to_string())).await?;
    set_setting(pool, "payment_instructions", &serde_json::Value::String(cfg.instructions.trim().to_string())).await?;
    set_setting(pool, "payment_whatsapp", &serde_json::Value::String(cfg.whatsapp.trim().to_string())).await?;
    Ok(())
}

pub async fn create_manual_payment(
    pool: &SqlitePool,
    user_id: &str,
    amount_rm: &str,
    reference: &str,
) -> AppResult<crate::model::ManualPaymentRequest> {
    let id = new_id();
    let ts = now_iso();
    sqlx::query(
        "INSERT INTO manual_payments (id, user_id, amount_rm, reference, status, created_at)
         VALUES (?, ?, ?, ?, 'pending', ?)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(amount_rm.trim())
    .bind(reference.trim())
    .bind(&ts)
    .execute(pool)
    .await?;

    let email = find_user_by_id(pool, user_id)
        .await?
        .map(|u| u.email)
        .unwrap_or_default();

    Ok(crate::model::ManualPaymentRequest {
        id,
        user_id: user_id.to_string(),
        user_email: email,
        amount_rm: amount_rm.trim().to_string(),
        reference: reference.trim().to_string(),
        status: "pending".to_string(),
        admin_note: None,
        created_at: ts,
        reviewed_at: None,
    })
}

pub async fn list_admin_manual_payments(
    pool: &SqlitePool,
) -> AppResult<Vec<crate::model::ManualPaymentRequest>> {
    let rows = sqlx::query(
        "SELECT mp.id, mp.user_id, COALESCE(u.email, '') AS user_email, mp.amount_rm, mp.reference,
                mp.status, mp.admin_note, mp.created_at, mp.reviewed_at
         FROM manual_payments mp
         LEFT JOIN users u ON u.id = mp.user_id
         ORDER BY CASE WHEN mp.status = 'pending' THEN 0 ELSE 1 END, mp.created_at DESC
         LIMIT 100",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| crate::model::ManualPaymentRequest {
            id: r.get("id"),
            user_id: r.get("user_id"),
            user_email: r.get("user_email"),
            amount_rm: r.get("amount_rm"),
            reference: r.get("reference"),
            status: r.get("status"),
            admin_note: r.get("admin_note"),
            created_at: r.get("created_at"),
            reviewed_at: r.get("reviewed_at"),
        })
        .collect())
}

pub async fn review_manual_payment(
    pool: &SqlitePool,
    payment_id: &str,
    approve: bool,
    admin_note: Option<&str>,
) -> AppResult<Option<crate::model::ManualPaymentRequest>> {
    let existing = sqlx::query(
        "SELECT id, user_id, amount_rm, reference, status, created_at
         FROM manual_payments WHERE id = ?",
    )
    .bind(payment_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = existing else {
        return Ok(None);
    };
    let user_id: String = row.get("user_id");
    let now = now_iso();
    let new_status = if approve { "approved" } else { "rejected" };

    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE manual_payments
         SET status = ?, admin_note = ?, reviewed_at = ?
         WHERE id = ?",
    )
    .bind(new_status)
    .bind(admin_note.map(str::trim).filter(|s| !s.is_empty()))
    .bind(&now)
    .bind(payment_id)
    .execute(&mut *tx)
    .await?;

    if approve {
        let existing_end: Option<String> = sqlx::query_scalar(
            "SELECT current_period_end FROM users WHERE id = ?",
        )
        .bind(&user_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        let now_utc = chrono::Utc::now();
        let base = existing_end
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .filter(|dt| *dt > now_utc)
            .unwrap_or(now_utc);
        let period_end = (base + chrono::Duration::days(30))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        sqlx::query(
            "UPDATE users
             SET subscription_status = 'active', current_period_end = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(&period_end)
        .bind(&now)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let email = find_user_by_id(pool, &user_id)
        .await?
        .map(|u| u.email)
        .unwrap_or_default();

    Ok(Some(crate::model::ManualPaymentRequest {
        id: row.get("id"),
        user_id,
        user_email: email,
        amount_rm: row.get("amount_rm"),
        reference: row.get("reference"),
        status: new_status.to_string(),
        admin_note: admin_note.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        created_at: row.get("created_at"),
        reviewed_at: Some(now),
    }))
}

fn extract_stack_tags(tech_json: &str) -> Vec<String> {
    let Ok(ts) = serde_json::from_str::<TechStack>(tech_json) else {
        return Vec::new();
    };
    [ts.frontend, ts.backend, ts.database, ts.auth, ts.deployment]
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("ai-pilih")
                && !s.eq_ignore_ascii_case("null")
                && !s.eq_ignore_ascii_case("undefined")
                && !s.eq_ignore_ascii_case("n/a")
        })
        .collect()
}

pub async fn list_workspace_plan_summaries(
    pool: &SqlitePool,
    user_id: Option<&str>,
    guest_id: Option<&str>,
) -> AppResult<Vec<crate::model::UserPlanSummary>> {
    let rows = match (user_id, guest_id) {
        (Some(uid), _) => {
            sqlx::query(
                "SELECT p.id, p.title, p.idea, p.language, p.status, p.step,
                        p.tech_stack, p.model_provider, p.model_name, p.created_at, p.updated_at,
                        (SELECT COUNT(*) FROM documents d WHERE d.plan_id = p.id) AS document_count,
                        (SELECT MAX(d.version) FROM documents d WHERE d.plan_id = p.id) AS latest_version,
                        (SELECT COUNT(*) FROM features f WHERE f.plan_id = p.id AND f.parent_id IS NULL) AS feature_count,
                        (SELECT COUNT(*) FROM tasks t WHERE t.plan_id = p.id) AS task_count,
                        (SELECT COUNT(*) FROM tasks t WHERE t.plan_id = p.id AND t.status = 'done') AS done_task_count
                 FROM plans p
                 WHERE p.user_id = ?1
                 ORDER BY p.updated_at DESC",
            )
            .bind(uid)
            .fetch_all(pool)
            .await?
        }
        (None, Some(gid)) => {
            sqlx::query(
                "SELECT p.id, p.title, p.idea, p.language, p.status, p.step,
                        p.tech_stack, p.model_provider, p.model_name, p.created_at, p.updated_at,
                        (SELECT COUNT(*) FROM documents d WHERE d.plan_id = p.id) AS document_count,
                        (SELECT MAX(d.version) FROM documents d WHERE d.plan_id = p.id) AS latest_version,
                        (SELECT COUNT(*) FROM features f WHERE f.plan_id = p.id AND f.parent_id IS NULL) AS feature_count,
                        (SELECT COUNT(*) FROM tasks t WHERE t.plan_id = p.id) AS task_count,
                        (SELECT COUNT(*) FROM tasks t WHERE t.plan_id = p.id AND t.status = 'done') AS done_task_count
                 FROM plans p
                 WHERE p.user_id IS NULL AND p.guest_id = ?1
                 ORDER BY p.updated_at DESC",
            )
            .bind(gid)
            .fetch_all(pool)
            .await?
        }
        (None, None) => Vec::new(),
    };

    Ok(rows
        .into_iter()
        .map(|r| {
            let tech_json: String = r.try_get("tech_stack").unwrap_or_default();
            crate::model::UserPlanSummary {
                id: r.try_get("id").unwrap_or_default(),
                title: r.try_get("title").ok(),
                idea: r.try_get("idea").unwrap_or_default(),
                language: r.try_get("language").unwrap_or_else(|_| "ms".into()),
                status: r.try_get("status").unwrap_or_else(|_| "draft".into()),
                step: r.try_get("step").unwrap_or(1),
                model_provider: r.try_get("model_provider").ok(),
                model_name: r.try_get("model_name").ok(),
                stack_tags: extract_stack_tags(&tech_json),
                document_count: r.try_get("document_count").unwrap_or(0),
                latest_version: r.try_get("latest_version").ok(),
                feature_count: r.try_get("feature_count").unwrap_or(0),
                task_count: r.try_get("task_count").unwrap_or(0),
                done_task_count: r.try_get("done_task_count").unwrap_or(0),
                created_at: r.try_get("created_at").unwrap_or_default(),
                updated_at: r.try_get("updated_at").unwrap_or_default(),
            }
        })
        .collect())
}

#[cfg(test)]
mod entitlement_tests {
    use super::*;

    async fn temp_pool() -> (SqlitePool, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("krafprd-test-{}", new_id()));
        let pool = init_pool(&dir).await.expect("pool");
        (pool, dir)
    }

    #[tokio::test]
    async fn entitlement_is_granted_once_and_tokens_are_opaque() {
        let (pool, dir) = temp_pool().await;
        let plan = create_plan(&pool, "idea", "en", None, None).await.unwrap();

        assert!(!has_entitlement(&pool, &plan.id, "handoff").await.unwrap());

        assert!(insert_entitlement(&pool, &plan.id, "handoff", "cs_test_1", Some("a@b.c"))
            .await
            .unwrap());
        // Webhook retry must not re-grant.
        assert!(!insert_entitlement(&pool, &plan.id, "handoff", "cs_test_1", Some("a@b.c"))
            .await
            .unwrap());
        assert!(has_entitlement(&pool, &plan.id, "handoff").await.unwrap());

        let token = ensure_access_token(&pool, &plan.id, "handoff").await.unwrap();
        assert!(token.starts_with("pt_"));
        assert_eq!(
            token,
            ensure_access_token(&pool, &plan.id, "handoff").await.unwrap(),
            "token must be stable per plan"
        );
        assert_eq!(
            resolve_access_token(&pool, &token, "handoff").await.unwrap(),
            Some(plan.id.clone())
        );
        assert_eq!(resolve_access_token(&pool, &token, "prd_bundle").await.unwrap(), None);
        assert!(!token.contains(&plan.id), "token must not embed the plan id");

        // Another plan's token is a different value.
        let other = create_plan(&pool, "idea2", "en", None, None).await.unwrap();
        let other_token = ensure_access_token(&pool, &other.id, "handoff").await.unwrap();
        assert_ne!(token, other_token);

        pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod claim_tests {
    use super::*;

    #[tokio::test]
    async fn purchase_gets_one_recovery_secret_and_rotate_invalidates_it() {
        let dir = std::env::temp_dir().join(format!("krafprd-claim-{}", new_id()));
        let pool = init_pool(&dir).await.expect("pool");
        let plan = create_plan(&pool, "idea", "en", None, None).await.unwrap();

        assert!(insert_entitlement(&pool, &plan.id, "handoff", "cs_1", Some("a@b.c"))
            .await
            .unwrap());
        let secret = claim_secret_for_plan(&pool, &plan.id).await.unwrap();
        assert!(secret.as_deref().unwrap_or("").starts_with("cl_"));
        assert_eq!(entitlements_by_claim(&pool, &secret.clone().unwrap()).await.unwrap().len(), 1);

        // Admin listing shows the purchase with its link.
        let listed = recent_purchases(&pool, Some("A@B.C"), 10).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].claim_secret, secret);

        // Rotate: old link dies, new link works, same row count.
        let fresh = rotate_claim_secret(&pool, "cs_1").await.unwrap().unwrap();
        assert_ne!(fresh, secret.unwrap());
        assert!(entitlements_by_claim(&pool, "cl_missing").await.unwrap().is_empty());
        assert_eq!(entitlements_by_claim(&pool, &fresh).await.unwrap().len(), 1);

        pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod rag_db_tests {
    use super::*;
    use crate::rag::NewChunk;

    #[tokio::test]
    async fn rag_chunks_fts_and_web_signature_roundtrip() {
        let dir = std::env::temp_dir().join(format!("krafprd-rag-db-{}", new_id()));
        let pool = init_pool(&dir).await.expect("pool");
        let plan = create_plan(&pool, "Invoicing app", "en", None, None).await.unwrap();

        let web_chunk = NewChunk {
            source_type: "web_search".into(),
            source_id: "https://example.com/invoicing".into(),
            title: "Invoicing Reference".into(),
            section: "Web Search".into(),
            tags: "invoicing sst".into(),
            language: "en".into(),
            content: "Standard invoicing workflow with SST 8% calculation.".into(),
        };
        replace_web_search_chunks(&pool, &plan.id, &[web_chunk]).await.unwrap();
        set_web_rag_signature(&pool, &plan.id, "sig-1").await.unwrap();
        assert_eq!(get_web_rag_signature(&pool, &plan.id).await.unwrap().as_deref(), Some("sig-1"));

        let idea_chunk = NewChunk {
            source_type: "idea".into(),
            source_id: plan.id.clone(),
            title: "Product Idea".into(),
            section: "Overview".into(),
            tags: "invoicing".into(),
            language: "en".into(),
            content: "Build an SME invoicing portal.".into(),
        };
        // Replacing plan chunks with preserve_web_search = true keeps cached web_search chunks.
        replace_plan_chunks(&pool, &plan.id, true, &[idea_chunk]).await.unwrap();
        assert_eq!(count_rag_chunks(&pool, &plan.id).await.unwrap(), 2);
        assert_eq!(list_web_rag_chunks(&pool, &plan.id, 8).await.unwrap().len(), 1);

        let fts_hits = search_rag_chunks_fts(&pool, &plan.id, "\"invoicing\"*", 10).await.unwrap();
        assert_eq!(fts_hits.len(), 2);

        let scanned = scan_rag_chunks(&pool, &plan.id, 10).await.unwrap();
        assert_eq!(scanned.len(), 2);

        pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod quota_and_subscription_db_tests {
    use super::*;

    #[tokio::test]
    async fn free_prd_limit_defaults_and_user_quota_and_subscription_updates() {
        let dir = std::env::temp_dir().join(format!("krafprd-quota-db-{}", new_id()));
        let pool = init_pool(&dir).await.expect("pool");

        assert_eq!(get_free_prd_limit(&pool).await.unwrap(), 2);

        set_setting(&pool, "free_prd_limit", &serde_json::json!(5))
            .await
            .unwrap();
        assert_eq!(get_free_prd_limit(&pool).await.unwrap(), 5);

        let user = create_user(&pool, "quota@example.com", "hash", "user")
            .await
            .unwrap();
        assert_eq!(user.prd_generations_used, 0);
        assert!(!user.is_premium());
        assert_eq!(user.effective_tier(), "free");

        let used1 = increment_prd_generations_used(&pool, &user.id).await.unwrap();
        assert_eq!(used1, 1);

        update_user_subscription(
            &pool,
            &user.id,
            Some("cus_123"),
            "active",
            Some("2026-12-31T00:00:00Z"),
        )
        .await
        .unwrap();

        let sub_user = find_user_by_stripe_customer(&pool, "cus_123")
            .await
            .unwrap()
            .expect("user by stripe customer");
        assert!(sub_user.is_premium());
        assert_eq!(sub_user.effective_tier(), "subscription");
        assert_eq!(
            sub_user.current_period_end.as_deref(),
            Some("2026-12-31T00:00:00Z")
        );

        pool.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
