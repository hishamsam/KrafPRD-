#![allow(dead_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub tier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub base_url: String,
    pub requires_key: bool,
    pub key_placeholder: String,
    pub docs_url: String,
    pub models: Vec<ModelOption>,
}

fn default_provider() -> String {
    "openai".into()
}
fn default_protocol() -> String {
    "openai".into()
}
fn default_base_url() -> String {
    "https://api.openai.com/v1".into()
}
fn default_model() -> String {
    "gpt-4.1".into()
}
fn default_requires_key() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ByomConfig {
    #[serde(default)]
    pub use_server_default: bool,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default)]
    pub prd_model: String,
    #[serde(default = "default_requires_key")]
    pub requires_key: bool,
    #[serde(default)]
    pub saved_at: Option<f64>,
}

impl Default for ByomConfig {
    fn default() -> Self {
        Self {
            use_server_default: false,
            provider: default_provider(),
            protocol: default_protocol(),
            base_url: default_base_url(),
            api_key: String::new(),
            model: default_model(),
            prd_model: String::new(),
            requires_key: default_requires_key(),
            saved_at: None,
        }
    }
}

pub const BYOM_TTL_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

pub fn is_byom_expired(saved_at: Option<f64>, now_ms: f64) -> bool {
    match saved_at {
        Some(ts) if ts.is_finite() && now_ms.is_finite() => now_ms - ts >= BYOM_TTL_MS,
        _ => false,
    }
}

/// Clears `api_key` and `saved_at` when a stored BYOM key is older than 24 hours.
/// Returns `(updated_config, was_expired)`.
pub fn clear_expired_byom(mut config: ByomConfig, now_ms: f64) -> (ByomConfig, bool) {
    if is_byom_expired(config.saved_at, now_ms) {
        let had_key = !config.api_key.trim().is_empty();
        config.api_key.clear();
        config.saved_at = None;
        return (config, had_key);
    }
    (config, false)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub role: String,
    #[serde(default)]
    pub tier_override: String,
    #[serde(default)]
    pub subscription_status: String,
    #[serde(default)]
    pub current_period_end: Option<String>,
    #[serde(default)]
    pub prd_generations_used: i64,
    #[serde(default)]
    pub created_at: String,
}

impl AuthUser {
    pub fn is_premium(&self) -> bool {
        self.tier_override == "free_premium"
            || matches!(self.subscription_status.as_str(), "active" | "trialing")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthMeResponse {
    pub authenticated: bool,
    #[serde(rename = "google_oauth_enabled", default)]
    pub google_oauth_enabled: bool,
    #[serde(rename = "self_hosted", default)]
    pub self_hosted: bool,
    pub user: Option<AuthUser>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthResponse {
    pub user: AuthUser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgotPasswordResponse {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardPlanSummary {
    pub id: String,
    pub title: Option<String>,
    pub idea: String,
    pub language: String,
    pub status: String,
    #[serde(default = "default_step")]
    pub step: i64,
    #[serde(default)]
    pub model_provider: Option<String>,
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub stack_tags: Vec<String>,
    pub document_count: i64,
    pub latest_version: Option<i64>,
    #[serde(default)]
    pub feature_count: i64,
    #[serde(default)]
    pub task_count: i64,
    #[serde(default)]
    pub done_task_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

fn default_step() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStats {
    #[serde(default)]
    pub total_plans: i64,
    #[serde(default)]
    pub prd_ready_plans: i64,
    #[serde(default)]
    pub total_prds: i64,
    #[serde(default)]
    pub total_features: i64,
    #[serde(default)]
    pub total_tasks: i64,
    #[serde(default)]
    pub done_tasks: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManualPaymentConfig {
    #[serde(default)]
    pub price_rm: String,
    #[serde(default)]
    pub qr_image_url: String,
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub whatsapp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManualPaymentRequest {
    pub id: String,
    pub user_id: String,
    #[serde(default)]
    pub user_email: String,
    pub amount_rm: String,
    pub reference: String,
    pub status: String,
    pub admin_note: Option<String>,
    pub created_at: String,
    pub reviewed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardData {
    #[serde(default)]
    pub user: Option<AuthUser>,
    pub effective_tier: String,
    #[serde(default)]
    pub license: String,
    pub is_premium: bool,
    pub free_prd_limit: i64,
    pub prd_generations_used: i64,
    pub remaining_free_prds: Option<i64>,
    pub payments_enabled: bool,
    pub has_stripe_customer: bool,
    #[serde(default)]
    pub stats: WorkspaceStats,
    #[serde(default)]
    pub manual_payment_config: Option<ManualPaymentConfig>,
    #[serde(default)]
    pub payment_requests: Vec<ManualPaymentRequest>,
    pub plans: Vec<DashboardPlanSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AdminAnalytics {
    pub total_users: i64,
    pub active_subscribers: i64,
    pub free_tier_users: i64,
    pub free_premium_users: i64,
    pub total_plans: i64,
    pub total_prds_generated: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUsersResponse {
    pub users: Vec<AdminUserSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUpdateUserResponse {
    pub user: AdminUserSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminSettingsResponse {
    pub free_prd_limit: i64,
    #[serde(default)]
    pub manual_payment: Option<ManualPaymentConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminPaymentsResponse {
    pub payments: Vec<ManualPaymentRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualPaymentActionResponse {
    pub payment: ManualPaymentRequest,
}

impl ByomConfig {
    /// Trims whitespace and normalizes user-entered connection fields.
    pub fn normalized(mut self) -> Self {
        self.use_server_default = false;
        self.provider = self.provider.trim().to_string();
        self.protocol = self.protocol.trim().to_string();
        let mut base = self.base_url.trim().trim_end_matches('/').to_string();
        for suffix in ["/chat/completions", "/completions", "/messages"] {
            if base.len() >= suffix.len()
                && base[base.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
            {
                base = base[..base.len() - suffix.len()]
                    .trim_end_matches('/')
                    .to_string();
                break;
            }
        }
        self.base_url = base;
        let trimmed_key = self.api_key.trim();
        self.api_key = trimmed_key
            .strip_prefix("Bearer ")
            .or_else(|| trimmed_key.strip_prefix("bearer "))
            .unwrap_or(trimmed_key)
            .trim()
            .to_string();
        self.model = self.model.trim().to_string();
        self.prd_model = self.prd_model.trim().to_string();
        self
    }

    pub fn is_configured(&self) -> bool {
        if self.use_server_default {
            return true;
        }
        if self.base_url.trim().is_empty() || self.model.trim().is_empty() {
            return false;
        }
        if self.requires_key && self.api_key.trim().is_empty() {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ActiveModelMeta {
    pub provider: String,
    pub protocol: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub prd_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerDefault {
    pub configured: bool,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub prd_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersResponse {
    pub providers: Vec<ProviderPreset>,
    #[serde(default)]
    pub server_default: Option<ServerDefault>,
    #[serde(default)]
    pub active_model: Option<ActiveModelMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TestConnectionResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub reply: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub rationale: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    #[serde(default)]
    pub required: bool,
}

pub fn question_kind(q: &Question) -> &str {
    if q.kind.is_empty() {
        "text"
    } else {
        &q.kind
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TechStack {
    #[serde(default)]
    pub frontend: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub auth: String,
    #[serde(default)]
    pub deployment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TechRecommendation {
    #[serde(default)]
    pub frontend: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub auth: String,
    #[serde(default)]
    pub deployment: String,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswers {
    #[serde(default)]
    pub questions: Vec<Question>,
    #[serde(default)]
    pub answers: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubFeature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub parent_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Roadmap {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(default)]
    pub sub_features: Vec<SubFeature>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedFeature {
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedTask {
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub feature_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersion {
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ChatPart {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub content: Vec<ChatPart>,
    #[serde(default)]
    pub created_at: String,
}

impl ChatMessage {
    pub fn text(&self) -> String {
        self.content.iter().map(|p| p.text.clone()).collect::<Vec<_>>().join("")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub size_bytes: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    #[serde(default)]
    pub idea: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub step: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tech_stack: TechStack,
    #[serde(default)]
    pub extras: Vec<String>,
    #[serde(default)]
    pub question_answers: QuestionAnswers,
    #[serde(default)]
    pub experience: Option<String>,
    #[serde(default)]
    pub budget: Option<String>,
    #[serde(default)]
    pub plan_type: String,
    #[serde(default)]
    pub prd_addon_reserved: bool,
    #[serde(default)]
    pub paywall_seen: bool,
    #[serde(default)]
    pub roadmap: Option<Roadmap>,
    #[serde(default)]
    pub model_provider: Option<String>,
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub workspace_name: Option<String>,
    #[serde(default)]
    pub generated_prd: Option<String>,
    #[serde(default)]
    pub versions: Option<Vec<DocumentVersion>>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

impl Plan {
    pub fn display_title(&self) -> String {
        self.title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| {
                let idea = self.idea.trim();
                if idea.is_empty() {
                    "KrafPRD".into()
                } else {
                    idea.chars().take(64).collect()
                }
            })
    }

    /// Display step (0..=5) driven by persisted state, used for sidebar progress.
    pub fn effective_step(&self) -> usize {
        if !self.tasks_is_empty_hint() {
            5
        } else if self
            .generated_prd
            .as_deref()
            .map(|p| !p.trim().is_empty())
            .unwrap_or(false)
        {
            4
        } else if self.roadmap.is_some() {
            3
        } else if !self.tech_stack.frontend.is_empty()
            && self.tech_stack.frontend != "ai-pilih"
        {
            2
        } else if !self.question_answers.answers.is_empty() {
            1
        } else {
            0
        }
    }

    fn tasks_is_empty_hint(&self) -> bool {
        self.status == "completed_tasks"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub idea: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub step: i64,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub model_provider: Option<String>,
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanPayload {
    pub plan: Plan,
    #[serde(default)]
    pub documents: Vec<DocumentVersion>,
    #[serde(default)]
    pub chat_messages: Vec<ChatMessage>,
    #[serde(default)]
    pub features: Vec<GeneratedFeature>,
    #[serde(default)]
    pub tasks: Vec<GeneratedTask>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GenerateJob {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub plan_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub done_features: i64,
    #[serde(default)]
    pub total_features: i64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub steps: Vec<JobStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebRagSource {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RagMeta {
    #[serde(default)]
    pub retrieved_chunks: usize,
    #[serde(default)]
    pub indexed_chunks: usize,
    #[serde(default)]
    pub detected_domains: Vec<String>,
    #[serde(default)]
    pub web_sources: Vec<WebRagSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct JobStep {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub state: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byom_key_expires_only_after_24_hours() {
        let now = 1_700_000_000_000.0;
        let fresh = ByomConfig {
            api_key: "sk-fresh".into(),
            saved_at: Some(now - (23.0 * 3600.0 * 1000.0)),
            ..ByomConfig::default()
        };
        let (fresh_out, fresh_expired) = clear_expired_byom(fresh, now);
        assert!(!fresh_expired);
        assert_eq!(fresh_out.api_key, "sk-fresh");
        assert!(fresh_out.saved_at.is_some());

        let stale = ByomConfig {
            api_key: "sk-stale".into(),
            saved_at: Some(now - BYOM_TTL_MS - 1000.0),
            ..ByomConfig::default()
        };
        let (stale_out, stale_expired) = clear_expired_byom(stale, now);
        assert!(stale_expired);
        assert!(stale_out.api_key.is_empty());
        assert!(stale_out.saved_at.is_none());
        assert!(!stale_out.is_configured());

        // Legacy entries without savedAt remain usable without breaking existing flows.
        let legacy = ByomConfig {
            api_key: "sk-legacy".into(),
            saved_at: None,
            ..ByomConfig::default()
        };
        let (legacy_out, legacy_expired) = clear_expired_byom(legacy, now);
        assert!(!legacy_expired);
        assert_eq!(legacy_out.api_key, "sk-legacy");
    }
}
