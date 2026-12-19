//! BYOK provider types: connections, models, engine selection.
//!
//! A `ProviderConnection` is a user-owned API endpoint + key. API keys are
//! stored sealed (see `crate::secrets`) and are NEVER serialized to the
//! frontend — `has_key` is the only key-related field exposed.

use serde::{Deserialize, Serialize};

/// Wire protocol spoken by a provider. Three real protocols are supported;
/// every OpenAI-compatible endpoint (OpenAI, OpenRouter, Mistral, DeepSeek,
/// Groq, Cerebras, Together, xAI, NVIDIA NIM, custom) maps to OpenAiCompat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiProtocol {
    /// POST {base}/chat/completions, SSE `data:` chunks, OpenAI message/tool
    /// format. Covers the vast majority of BYOK providers.
    OpenAiCompat,
    /// POST {base}/v1/messages, SSE `event:`/`data:` pairs, Anthropic
    /// Messages format (system param, content blocks, tool_use/tool_result).
    Anthropic,
    /// POST {base}/models/{model}:streamGenerateContent?alt=sse, Gemini
    /// generateContent format (contents/parts, functionCall/functionResponse,
    /// thought parts).
    Gemini,
}

impl ApiProtocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            ApiProtocol::OpenAiCompat => "openai_compat",
            ApiProtocol::Anthropic => "anthropic",
            ApiProtocol::Gemini => "gemini",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "openai_compat" | "openai" => Some(ApiProtocol::OpenAiCompat),
            "anthropic" => Some(ApiProtocol::Anthropic),
            "gemini" => Some(ApiProtocol::Gemini),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ApiProtocol::OpenAiCompat => "OpenAI-compatible",
            ApiProtocol::Anthropic => "Anthropic Messages",
            ApiProtocol::Gemini => "Gemini generateContent",
        }
    }
}

/// Which execution engine produces tokens. Persisted as the single source of
/// truth for the whole app: picker, send path, boot behavior, health checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// llama.cpp server + local GGUF model.
    #[default]
    Local,
    /// Remote BYOK provider + selected API model.
    Api,
}

/// A user-configured provider connection. `api_key` holds the UNSEALED key
/// in memory only — it is `#[serde(skip)]` so it can never leak to the
/// frontend, and the DB stores only the `enc:v1:` sealed form.
#[derive(Debug, Clone)]
pub struct ProviderConnection {
    pub id: String,
    pub name: String,
    pub protocol: ApiProtocol,
    pub base_url: String,
    pub enabled: bool,
    /// Unsealed API key in memory. Empty when the provider needs no key
    /// (rare local gateways) or when only metadata was loaded.
    pub api_key: String,
    /// Whether a sealed key exists in the DB (never the key itself).
    pub has_key: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Frontend-safe view of a provider connection (no key material at all).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub protocol: ApiProtocol,
    pub base_url: String,
    pub enabled: bool,
    pub has_key: bool,
    pub created_at: String,
    pub updated_at: String,
    /// Number of cached models discovered for this provider.
    pub model_count: usize,
    /// Last model-fetch error, if any (surfaced in Settings UI).
    pub last_error: Option<String>,
    /// Masked key fingerprint (e.g. `sk-or-v1-…1c8e`) so the user can
    /// recognise which key is stored. Never contains the secret part.
    #[serde(default)]
    pub key_hint: Option<String>,
}

/// Capabilities of an API model, as reported by the provider catalog or a
/// curated table. `Unknown` means "not advertised" — callers must not treat
/// it as supported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiModelCapabilities {
    #[serde(default)]
    pub vision: crate::core::CapabilityStatus,
    #[serde(default)]
    pub tools: crate::core::CapabilityStatus,
    #[serde(default)]
    pub thinking: crate::core::CapabilityStatus,
    /// Provider-reported context window in tokens, when known.
    #[serde(default)]
    pub context_length: Option<usize>,
    /// Max output tokens when the provider reports one.
    #[serde(default)]
    pub max_output_tokens: Option<usize>,
    /// Known-free pricing when the provider reports it (e.g. OpenRouter
    /// `:free` variants or zero `pricing` fields). `None` = unknown —
    /// pickers treat unknown as paid since API models are paid unless
    /// explicitly free.
    #[serde(default)]
    pub is_free: Option<bool>,
    /// Non-chat endpoints (embeddings, tts, image/audio generation,
    /// moderation, rerank…) that cannot serve chat completions. Hidden
    /// from the model picker unconditionally.
    #[serde(default)]
    pub non_chat: bool,
}

impl Default for ApiModelCapabilities {
    fn default() -> Self {
        use crate::core::CapabilityStatus::*;
        Self {
            // Conservative defaults: tools are near-universal on modern API
            // models; vision and thinking are opt-in knowledge only.
            vision: Unknown,
            tools: Supported,
            thinking: Unknown,
            context_length: None,
            max_output_tokens: None,
            is_free: None,
            non_chat: false,
        }
    }
}

/// A model exposed by a connected provider, cached in the DB after a
/// successful catalog fetch so the picker works offline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiModelInfo {
    pub provider_id: String,
    pub provider_name: String,
    /// Real model id sent to the provider API (e.g. "gpt-4o-mini",
    /// "claude-sonnet-4-5", "models/gemini-2.0-flash" stripped to
    /// "gemini-2.0-flash").
    pub model_id: String,
    pub display_name: String,
    pub protocol: ApiProtocol,
    #[serde(default)]
    pub capabilities: ApiModelCapabilities,
    pub fetched_at: String,
}

impl ApiModelInfo {
    /// Stable picker key: provider_id + model_id.
    pub fn picker_key(&self) -> String {
        format!("{}::{}", self.provider_id, self.model_id)
    }
}

/// Persisted engine selection — the app's single source of truth.
/// Stored as JSON in `user_settings.engine_selection`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EngineSelection {
    #[serde(default)]
    pub kind: EngineKind,
    /// Set when kind == Api.
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    /// Set when kind == Local: GGUF file name (mirrors last_model.json).
    #[serde(default)]
    pub local_model: Option<String>,
}

/// Result of a provider connection test.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub model_count: Option<usize>,
    pub error: Option<String>,
    /// Models fetched during the test (so the UI can offer selection).
    pub models: Vec<ApiModelInfo>,
}
