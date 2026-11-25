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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ByomConfig {
    pub use_server_default: bool,
    pub provider: String,
    pub protocol: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub prd_model: String,
    pub requires_key: bool,
}

impl Default for ByomConfig {
    fn default() -> Self {
        Self {
            use_server_default: false,
            provider: "openai".into(),
            protocol: "openai".into(),
            base_url: "https://api.openai.com/v1".into(),
            api_key: String::new(),
            model: "gpt-4.1".into(),
            prd_model: String::new(),
            requires_key: true,
        }
    }
}

impl ByomConfig {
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
                    "SpecKraf".into()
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
pub struct JobStep {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub state: String,
}
