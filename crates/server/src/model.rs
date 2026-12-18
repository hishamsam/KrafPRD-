use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_language() -> String {
    "ms".to_string()
}

fn default_type() -> String {
    "text".to_string()
}

fn default_plan_type() -> String {
    "free".to_string()
}

fn default_status() -> String {
    "draft".to_string()
}

/* ------------------------------- primitives ------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TechStack {
    pub frontend: String,
    pub backend: String,
    pub database: String,
    #[serde(default)]
    pub auth: String,
    pub deployment: String,
}

impl Default for TechStack {
    fn default() -> Self {
        Self {
            frontend: "ai-pilih".into(),
            backend: "ai-pilih".into(),
            database: "ai-pilih".into(),
            auth: "ai-pilih".into(),
            deployment: "ai-pilih".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default)]
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(rename = "type", default = "default_type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswers {
    #[serde(default)]
    pub questions: Vec<Question>,
    #[serde(default)]
    pub answers: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubFeature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    pub parent_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Roadmap {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(default)]
    pub sub_features: Vec<SubFeature>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersion {
    pub id: String,
    pub plan_id: String,
    pub content: String,
    pub version: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub plan_id: String,
    pub role: String,
    pub content: Vec<ChatPart>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatPart {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedFeature {
    pub id: String,
    pub plan_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedTask {
    pub id: String,
    pub plan_id: String,
    pub feature_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub plan_id: String,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub status: String,
    pub error: Option<String>,
    pub committed_at: Option<String>,
    pub text: Option<String>,
}

/* ---------------------------------- plan --------------------------------- */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub idea: String,
    #[serde(default = "default_language")]
    pub language: String,
    pub title: Option<String>,
    pub step: i64,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub tech_stack: TechStack,
    #[serde(default)]
    pub extras: Vec<String>,
    #[serde(default)]
    pub question_answers: QuestionAnswers,
    pub experience: Option<String>,
    pub budget: Option<String>,
    #[serde(default = "default_plan_type")]
    pub plan_type: String,
    #[serde(default)]
    pub prd_addon_reserved: bool,
    #[serde(default)]
    pub paywall_seen: bool,
    pub roadmap: Option<Roadmap>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Anonymous browser owner token hash. Internal only; never serialized.
    #[serde(skip)]
    pub guest_id: Option<String>,
    pub workspace_id: Option<String>,
    pub workspace_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_prd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub versions: Option<Vec<DocumentVersion>>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    pub id: String,
    pub title: String,
    pub idea: String,
    pub status: String,
    pub step: i64,
    pub language: String,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPayload {
    pub plan: Plan,
    pub documents: Vec<DocumentVersion>,
    pub chat_messages: Vec<ChatMessage>,
    pub features: Vec<GeneratedFeature>,
    pub tasks: Vec<GeneratedTask>,
    pub attachments: Vec<Attachment>,
}

/* ------------------------------- db rows --------------------------------- */

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PlanRow {
    pub id: String,
    pub idea: String,
    pub language: String,
    pub title: Option<String>,
    pub step: i64,
    pub status: String,
    pub tech_stack: String,
    pub extras: String,
    pub question_answers: String,
    pub experience: Option<String>,
    pub budget: Option<String>,
    pub plan_type: String,
    pub prd_addon_reserved: bool,
    pub paywall_seen: bool,
    pub roadmap: Option<String>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub user_id: Option<String>,
    pub guest_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn parse_json_or<T: serde::de::DeserializeOwned + Default>(raw: &str) -> T {
    serde_json::from_str(raw).unwrap_or_default()
}

impl PlanRow {
    pub fn into_plan(self) -> Plan {
        let language = if self.language == "en" { "en" } else { "ms" };
        let roadmap: Option<Roadmap> = self
            .roadmap
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok());
        Plan {
            workspace_name: self.title.clone(),
            workspace_id: None,
            id: self.id,
            idea: self.idea,
            language: language.to_string(),
            title: self.title,
            step: self.step,
            status: self.status,
            tech_stack: parse_json_or(&self.tech_stack),
            extras: parse_json_or(&self.extras),
            question_answers: parse_json_or(&self.question_answers),
            experience: self.experience,
            budget: self.budget,
            plan_type: self.plan_type,
            prd_addon_reserved: self.prd_addon_reserved,
            paywall_seen: self.paywall_seen,
            roadmap,
            model_provider: self.model_provider,
            model_name: self.model_name,
            user_id: self.user_id,
            guest_id: self.guest_id,
            generated_prd: None,
            versions: None,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DocumentRow {
    pub id: String,
    pub plan_id: String,
    pub content: String,
    pub version: i64,
    pub created_at: String,
}

impl From<DocumentRow> for DocumentVersion {
    fn from(row: DocumentRow) -> Self {
        Self {
            id: row.id,
            plan_id: row.plan_id,
            content: row.content,
            version: row.version,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChatRow {
    pub id: String,
    pub plan_id: String,
    pub role: String,
    pub content: String,
    pub created_at: String,
}

impl ChatRow {
    pub fn into_message(self) -> ChatMessage {
        ChatMessage {
            id: self.id,
            plan_id: self.plan_id,
            role: self.role,
            content: parse_json_or(&self.content),
            created_at: self.created_at,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FeatureRow {
    pub id: String,
    pub plan_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub summary: Option<String>,
}

impl From<FeatureRow> for GeneratedFeature {
    fn from(row: FeatureRow) -> Self {
        Self {
            id: row.id,
            plan_id: row.plan_id,
            parent_id: row.parent_id,
            name: row.name,
            summary: row.summary,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaskRow {
    pub id: String,
    pub plan_id: String,
    pub feature_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
}

impl From<TaskRow> for GeneratedTask {
    fn from(row: TaskRow) -> Self {
        Self {
            id: row.id,
            plan_id: row.plan_id,
            feature_id: row.feature_id,
            title: row.title,
            description: row.description,
            status: row.status,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AttachmentRow {
    pub id: String,
    pub plan_id: String,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub text: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub created_at: String,
}

impl From<AttachmentRow> for Attachment {
    fn from(row: AttachmentRow) -> Self {
        Self {
            id: row.id,
            plan_id: row.plan_id,
            file_name: row.file_name,
            mime_type: row.mime_type,
            size_bytes: row.size_bytes,
            status: row.status,
            error: row.error,
            committed_at: Some(row.created_at),
            text: row.text,
        }
    }
}

/* ---------------------------------- auth --------------------------------- */

#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(dead_code)]
pub struct UserRow {
    pub id: String,
    pub email: String,
    pub password_hash: String,
    pub role: String,
    pub tier_override: String,
    pub subscription_status: String,
    pub stripe_customer_id: Option<String>,
    pub current_period_end: Option<String>,
    pub prd_generations_used: i64,
    pub created_at: String,
    pub updated_at: String,
}

pub fn is_subscription_active(subscription_status: &str, current_period_end: Option<&str>) -> bool {
    if !matches!(subscription_status, "active" | "trialing") {
        return false;
    }
    if let Some(end_str) = current_period_end {
        if !end_str.trim().is_empty() {
            if let Ok(end_dt) = chrono::DateTime::parse_from_rfc3339(end_str) {
                return end_dt.with_timezone(&chrono::Utc) > chrono::Utc::now();
            }
        }
    }
    true
}

impl UserRow {
    pub fn has_active_subscription(&self) -> bool {
        is_subscription_active(&self.subscription_status, self.current_period_end.as_deref())
    }

    pub fn effective_subscription_status(&self) -> String {
        if matches!(self.subscription_status.as_str(), "active" | "trialing")
            && !self.has_active_subscription()
        {
            "expired".to_string()
        } else {
            self.subscription_status.clone()
        }
    }

    #[cfg(test)]
    pub fn is_premium(&self) -> bool {
        self.tier_override == "free_premium" || self.has_active_subscription()
    }

    pub fn effective_tier(&self) -> &'static str {
        if self.tier_override == "free_premium" {
            "free_premium"
        } else if self.has_active_subscription() {
            "subscription"
        } else {
            "free"
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPlanSummary {
    pub id: String,
    pub title: Option<String>,
    pub idea: String,
    pub language: String,
    pub status: String,
    pub step: i64,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub stack_tags: Vec<String>,
    pub document_count: i64,
    pub latest_version: Option<i64>,
    pub feature_count: i64,
    pub task_count: i64,
    pub done_task_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub id: String,
    pub email: String,
    pub role: String,
    pub tier_override: String,
    pub subscription_status: String,
    pub current_period_end: Option<String>,
    pub prd_generations_used: i64,
    pub created_at: String,
}

impl From<UserRow> for PublicUser {
    fn from(row: UserRow) -> Self {
        let subscription_status = row.effective_subscription_status();
        Self {
            id: row.id,
            email: row.email,
            role: row.role,
            tier_override: row.tier_override,
            subscription_status,
            current_period_end: row.current_period_end,
            prd_generations_used: row.prd_generations_used,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserSummary {
    pub id: String,
    pub email: String,
    pub role: String,
    pub tier_override: String,
    pub effective_tier: String,
    pub subscription_status: String,
    pub current_period_end: Option<String>,
    pub prd_generations_used: i64,
    pub created_at: String,
}

impl From<UserRow> for AdminUserSummary {
    fn from(row: UserRow) -> Self {
        let effective_tier = row.effective_tier().to_string();
        let subscription_status = row.effective_subscription_status();
        Self {
            id: row.id,
            email: row.email,
            role: row.role,
            tier_override: row.tier_override,
            effective_tier,
            subscription_status,
            current_period_end: row.current_period_end,
            prd_generations_used: row.prd_generations_used,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminAnalytics {
    pub total_users: i64,
    pub active_subscribers: i64,
    pub free_tier_users: i64,
    pub free_premium_users: i64,
    pub total_plans: i64,
    pub total_prds_generated: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ManualPaymentConfig {
    pub price_rm: String,
    pub qr_image_url: String,
    pub account_name: String,
    pub instructions: String,
    pub whatsapp: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualPaymentRequest {
    pub id: String,
    pub user_id: String,
    pub user_email: String,
    pub amount_rm: String,
    pub reference: String,
    pub status: String,
    pub admin_note: Option<String>,
    pub created_at: String,
    pub reviewed_at: Option<String>,
}
