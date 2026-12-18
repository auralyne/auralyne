//! Built-in provider catalog. Adding a provider = one entry here; no
//! application rebuild logic beyond compiling the new constant.
//!
//! `base_url` is the API root used for BOTH model listing and chat calls;
//! each protocol module knows how to derive the exact endpoints from it.

use super::types::ApiProtocol;

/// How the API key is transmitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthStyle {
    /// `Authorization: Bearer <key>`
    Bearer,
    /// `x-api-key: <key>` + `anthropic-version` header
    Anthropic,
    /// `x-goog-api-key: <key>` header
    GeminiHeader,
    /// No authentication (local gateways, self-hosted).
    None,
}

#[derive(Debug, Clone, Copy)]
pub struct ProviderPreset {
    /// Stable slug — also used as `api_providers.id` for preset providers.
    pub slug: &'static str,
    pub display_name: &'static str,
    pub protocol: ApiProtocol,
    pub base_url: &'static str,
    pub auth: AuthStyle,
    /// Where the user creates a key (Settings UI link).
    pub key_url: &'static str,
    /// Short blurb shown in the "add provider" picker.
    pub description: &'static str,
}

pub const PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        slug: "openai",
        display_name: "OpenAI",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.openai.com/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://platform.openai.com/api-keys",
        description: "GPT-4o, o-series, GPT-5 and more",
    },
    ProviderPreset {
        slug: "anthropic",
        display_name: "Anthropic",
        protocol: ApiProtocol::Anthropic,
        base_url: "https://api.anthropic.com",
        auth: AuthStyle::Anthropic,
        key_url: "https://console.anthropic.com/settings/keys",
        description: "Claude models via the Messages API",
    },
    ProviderPreset {
        slug: "gemini",
        display_name: "Google Gemini",
        protocol: ApiProtocol::Gemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        auth: AuthStyle::GeminiHeader,
        key_url: "https://aistudio.google.com/apikey",
        description: "Gemini 2.x / 3 models via generateContent",
    },
    ProviderPreset {
        slug: "openrouter",
        display_name: "OpenRouter",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://openrouter.ai/api/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://openrouter.ai/keys",
        description: "Hundreds of models behind one OpenAI-compatible API",
    },
    ProviderPreset {
        slug: "mistral",
        display_name: "Mistral",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.mistral.ai/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://console.mistral.ai/api-keys",
        description: "Mistral Large, Codestral, Magistral",
    },
    ProviderPreset {
        slug: "deepseek",
        display_name: "DeepSeek",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.deepseek.com",
        auth: AuthStyle::Bearer,
        key_url: "https://platform.deepseek.com/api_keys",
        description: "DeepSeek V3 / R1 reasoning models",
    },
    ProviderPreset {
        slug: "groq",
        display_name: "Groq",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.groq.com/openai/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://console.groq.com/keys",
        description: "Ultra-fast inference for open models",
    },
    ProviderPreset {
        slug: "cerebras",
        display_name: "Cerebras",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.cerebras.ai/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://cloud.cerebras.ai/",
        description: "Wafer-scale inference, very high throughput",
    },
    ProviderPreset {
        slug: "together",
        display_name: "Together AI",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.together.xyz/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://api.together.ai/settings/api-keys",
        description: "Open and fine-tuned models",
    },
    ProviderPreset {
        slug: "xai",
        display_name: "xAI",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.x.ai/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://console.x.ai/",
        description: "Grok models",
    },
    ProviderPreset {
        slug: "nvidia",
        display_name: "NVIDIA NIM",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://integrate.api.nvidia.com/v1",
        auth: AuthStyle::Bearer,
        key_url: "https://build.nvidia.com/",
        description: "NVIDIA-hosted open models",
    },
    ProviderPreset {
        slug: "custom",
        display_name: "Custom (OpenAI-compatible)",
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "",
        auth: AuthStyle::Bearer,
        key_url: "",
        description: "Any endpoint speaking the OpenAI chat/completions API",
    },
];

/// Preset lookup by slug (also accepts a provider connection id for presets,
/// since preset connections use their slug as id).
pub fn preset_by_slug(slug: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|p| p.slug == slug)
}

/// Auth style for a connection: preset lookup first, then protocol default.
pub fn auth_style_for(protocol: ApiProtocol, preset_slug: Option<&str>) -> AuthStyle {
    if let Some(slug) = preset_slug {
        if let Some(p) = preset_by_slug(slug) {
            return p.auth;
        }
    }
    match protocol {
        ApiProtocol::Anthropic => AuthStyle::Anthropic,
        ApiProtocol::Gemini => AuthStyle::GeminiHeader,
        ApiProtocol::OpenAiCompat => AuthStyle::Bearer,
    }
}
