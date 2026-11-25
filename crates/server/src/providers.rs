use serde::{Deserialize, Serialize};

/// Wire protocol spoken by an upstream model provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    #[default]
    Openai,
    Anthropic,
    Gemini,
}

impl Protocol {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "anthropic" => Self::Anthropic,
            "gemini" => Self::Gemini,
            _ => Self::Openai,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: &'static str,
    pub label: &'static str,
    pub tier: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub protocol: Protocol,
    pub base_url: &'static str,
    pub requires_key: bool,
    pub key_placeholder: &'static str,
    pub docs_url: &'static str,
    pub models: Vec<ModelOption>,
}

const fn model(id: &'static str, label: &'static str, tier: &'static str) -> ModelOption {
    ModelOption { id, label, tier }
}

/// Catalog of well-known BYOM providers and flagship models.
pub fn providers() -> Vec<ProviderPreset> {
    vec![
        ProviderPreset {
            id: "openai",
            name: "OpenAI (ChatGPT)",
            protocol: Protocol::Openai,
            base_url: "https://api.openai.com/v1",
            requires_key: true,
            key_placeholder: "sk-...",
            docs_url: "https://platform.openai.com/api-keys",
            models: vec![
                model("gpt-4.1", "GPT-4.1", "flagship"),
                model("gpt-4.1-mini", "GPT-4.1 Mini", "fast"),
                model("gpt-4o", "GPT-4o", "flagship"),
                model("gpt-4o-mini", "GPT-4o Mini", "fast"),
                model("o4-mini", "o4-mini (Reasoning)", "reasoning"),
                model("o3-mini", "o3-mini (Reasoning)", "reasoning"),
            ],
        },
        ProviderPreset {
            id: "anthropic",
            name: "Anthropic (Claude)",
            protocol: Protocol::Anthropic,
            base_url: "https://api.anthropic.com/v1",
            requires_key: true,
            key_placeholder: "sk-ant-...",
            docs_url: "https://console.anthropic.com/settings/keys",
            models: vec![
                model("claude-sonnet-4-5", "Claude Sonnet 4.5", "flagship"),
                model("claude-opus-4-1", "Claude Opus 4.1", "flagship"),
                model("claude-3-7-sonnet-latest", "Claude 3.7 Sonnet", "flagship"),
                model("claude-3-5-haiku-latest", "Claude 3.5 Haiku", "fast"),
            ],
        },
        ProviderPreset {
            id: "deepseek",
            name: "DeepSeek",
            protocol: Protocol::Openai,
            base_url: "https://api.deepseek.com/v1",
            requires_key: true,
            key_placeholder: "sk-...",
            docs_url: "https://platform.deepseek.com/api_keys",
            models: vec![
                model("deepseek-chat", "DeepSeek V3 (Chat)", "flagship"),
                model("deepseek-reasoner", "DeepSeek R1 (Reasoner)", "reasoning"),
            ],
        },
        ProviderPreset {
            id: "gemini",
            name: "Google Gemini",
            protocol: Protocol::Gemini,
            base_url: "https://generativelanguage.googleapis.com/v1beta",
            requires_key: true,
            key_placeholder: "AIza...",
            docs_url: "https://aistudio.google.com/apikey",
            models: vec![
                model("gemini-2.5-pro", "Gemini 2.5 Pro", "flagship"),
                model("gemini-2.5-flash", "Gemini 2.5 Flash", "fast"),
                model("gemini-2.0-flash", "Gemini 2.0 Flash", "fast"),
            ],
        },
        ProviderPreset {
            id: "openrouter",
            name: "OpenRouter",
            protocol: Protocol::Openai,
            base_url: "https://openrouter.ai/api/v1",
            requires_key: true,
            key_placeholder: "sk-or-v1-...",
            docs_url: "https://openrouter.ai/keys",
            models: vec![
                model(
                    "anthropic/claude-sonnet-4.5",
                    "Claude Sonnet 4.5 (via OR)",
                    "flagship",
                ),
                model("openai/gpt-4o", "GPT-4o (via OR)", "flagship"),
                model(
                    "deepseek/deepseek-chat-v3-0324",
                    "DeepSeek V3 (via OR)",
                    "fast",
                ),
                model("google/gemini-2.5-flash", "Gemini 2.5 Flash (via OR)", "fast"),
                model(
                    "meta-llama/llama-3.3-70b-instruct",
                    "Llama 3.3 70B (via OR)",
                    "fast",
                ),
            ],
        },
        ProviderPreset {
            id: "groq",
            name: "Groq",
            protocol: Protocol::Openai,
            base_url: "https://api.groq.com/openai/v1",
            requires_key: true,
            key_placeholder: "gsk_...",
            docs_url: "https://console.groq.com/keys",
            models: vec![
                model("llama-3.3-70b-versatile", "Llama 3.3 70B Versatile", "fast"),
                model(
                    "deepseek-r1-distill-llama-70b",
                    "DeepSeek R1 Distill 70B",
                    "reasoning",
                ),
                model("qwen-qwq-32b", "Qwen QwQ 32B", "reasoning"),
            ],
        },
        ProviderPreset {
            id: "xai",
            name: "xAI (Grok)",
            protocol: Protocol::Openai,
            base_url: "https://api.x.ai/v1",
            requires_key: true,
            key_placeholder: "xai-...",
            docs_url: "https://console.x.ai/",
            models: vec![
                model("grok-3", "Grok 3", "flagship"),
                model("grok-3-mini", "Grok 3 Mini", "fast"),
            ],
        },
        ProviderPreset {
            id: "mistral",
            name: "Mistral AI",
            protocol: Protocol::Openai,
            base_url: "https://api.mistral.ai/v1",
            requires_key: true,
            key_placeholder: "...",
            docs_url: "https://console.mistral.ai/api-keys",
            models: vec![
                model("mistral-large-latest", "Mistral Large", "flagship"),
                model("mistral-small-latest", "Mistral Small", "fast"),
                model("codestral-latest", "Codestral", "flagship"),
            ],
        },
        ProviderPreset {
            id: "ollama",
            name: "Ollama (Local)",
            protocol: Protocol::Openai,
            base_url: "http://localhost:11434/v1",
            requires_key: false,
            key_placeholder: "optional (ollama)",
            docs_url: "https://ollama.com/library",
            models: vec![
                model("llama3.2", "Llama 3.2", "local"),
                model("qwen2.5-coder:14b", "Qwen 2.5 Coder 14B", "local"),
                model("deepseek-r1:14b", "DeepSeek R1 14B", "local"),
                model("gemma3:12b", "Gemma 3 12B", "local"),
            ],
        },
        ProviderPreset {
            id: "custom",
            name: "Custom OpenAI-Compatible",
            protocol: Protocol::Openai,
            base_url: "http://localhost:8000/v1",
            requires_key: false,
            key_placeholder: "sk-... (optional)",
            docs_url: "",
            models: vec![],
        },
    ]
}

pub fn get_provider_preset(provider_id: &str) -> ProviderPreset {
    providers()
        .into_iter()
        .find(|p| p.id == provider_id)
        .unwrap_or_else(|| providers().remove(0))
}
