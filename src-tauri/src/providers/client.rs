//! ApiClient: the cloud counterpart of LlamaClient. Same generation
//! contract (`generate_stream` tuple, stats, in-flight guard, tool
//! registry) so the rest of the app cannot tell which engine produced
//! tokens.

use anyhow::Result;
use futures_util::{Stream, StreamExt};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::Mutex as TokioMutex;

use super::catalog::AuthStyle;
use super::stream::{consume_events, NormalizedEvent, SseFramer};
use super::types::*;
use crate::core::client::InFlightGuard;
use crate::core::{
    CapabilityStatus, GenerationStats, InferenceParams, OperationMode, ToolDefinition,
    ToolRegistry,
};
use crate::vision::{MediaCapabilities, VisionDetection, VisionState};

/// Default context assumption for API models whose provider does not
/// report a window. Generous but bounded: most modern API models offer
/// ≥128k; smaller ones surface provider errors that trigger the existing
/// context-compaction retry path.
const DEFAULT_API_CTX: usize = 128_000;

pub struct ApiClient {
    pub client: reqwest::Client,
    pub provider_id: String,
    pub provider_name: String,
    pub protocol: ApiProtocol,
    /// Preset slug when the connection came from the catalog (drives auth
    /// style and provider-specific headers like OpenRouter's referer).
    pub preset_slug: Option<String>,
    pub base_url: String,
    /// Unsealed key, memory only. Empty for keyless local gateways.
    pub api_key: String,
    pub model_id: String,
    pub model_display_name: String,
    pub capabilities: ApiModelCapabilities,
    pub params: InferenceParams,
    /// Shared with LlamaClient: MCP/plugin/builtin registrations made via
    /// state.llama are visible here and vice versa.
    pub tool_registry: Arc<Mutex<ToolRegistry>>,
    pub generation_stats: Arc<TokioMutex<Option<GenerationStats>>>,
    pub in_flight: Arc<AtomicUsize>,
    pub last_activity: Arc<Mutex<Instant>>,
    /// Mirrors user_settings.vision_enabled for the screen-tools gate.
    pub vision_enabled: bool,
}

impl ApiClient {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        provider: &ProviderConnection,
        model: Option<&ApiModelInfo>,
        tool_registry: Arc<Mutex<ToolRegistry>>,
        params: InferenceParams,
        vision_enabled: bool,
    ) -> Self {
        let preset_slug = crate::providers::catalog::preset_by_slug(&provider.id)
            .map(|p| p.slug.to_string());
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(600))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
            provider_id: provider.id.clone(),
            provider_name: provider.name.clone(),
            protocol: provider.protocol,
            preset_slug,
            base_url: provider.base_url.clone(),
            api_key: provider.api_key.clone(),
            model_id: model
                .map(|m| m.model_id.clone())
                .unwrap_or_default(),
            model_display_name: model
                .map(|m| {
                    if m.display_name.is_empty() {
                        m.model_id.clone()
                    } else {
                        m.display_name.clone()
                    }
                })
                .unwrap_or_default(),
            capabilities: model
                .map(|m| m.capabilities.clone())
                .unwrap_or_default(),
            params,
            tool_registry,
            generation_stats: Arc::new(TokioMutex::new(None)),
            in_flight: Arc::new(AtomicUsize::new(0)),
            last_activity: Arc::new(Mutex::new(Instant::now())),
            vision_enabled,
        }
    }

    /// Switch the selected model on an existing client (picker change
    /// within the same provider keeps params/registry).
    pub fn set_model(&mut self, model: &ApiModelInfo) {
        self.model_id = model.model_id.clone();
        self.model_display_name = if model.display_name.is_empty() {
            model.model_id.clone()
        } else {
            model.display_name.clone()
        };
        self.capabilities = model.capabilities.clone();
        self.touch_activity();
    }

    pub fn touch_activity(&self) {
        if let Ok(mut last) = self.last_activity.lock() {
            *last = Instant::now();
        }
    }

    pub fn begin_inference(&self) -> InFlightGuard {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        self.touch_activity();
        InFlightGuard {
            counter: Arc::clone(&self.in_flight),
            activity: Arc::clone(&self.last_activity),
        }
    }

    // ---------- Capability surface (EngineGuard parity) ----------

    pub fn effective_ctx(&self) -> usize {
        self.capabilities
            .context_length
            .unwrap_or(DEFAULT_API_CTX)
    }

    pub fn get_context_length(&self) -> usize {
        self.effective_ctx()
    }

    /// Cheap liveness check: the engine is "ready" whenever a provider +
    /// model + credentials are configured. Real reachability is verified
    /// by test_connection / the first generation.
    /// A configured provider+model counts as healthy: there is no local
    /// server to probe, and auth/connectivity problems surface as
    /// generation errors — not as a perpetual "loading model" state.
    /// (Requiring a non-empty api_key used to leave keyless/custom
    /// providers stuck at modelStatus='loading' forever.)
    pub async fn health_check(&self) -> Result<bool> {
        Ok(!self.model_id.is_empty())
    }

    /// Alias used by notify paths: in API mode there is no server to warm
    /// up, so a configured provider counts as running.
    pub async fn compatible_server_running(&self) -> bool {
        self.health_check().await.unwrap_or(false)
    }

    /// No provider exposes llama.cpp's exact tokenizer endpoint; callers
    /// fall back to the local estimator (context budgeting already handles
    /// Err by estimating).
    pub async fn count_chat_input_tokens(
        &self,
        _request_body: &serde_json::Value,
    ) -> Result<usize> {
        Err(anyhow::anyhow!("token counting not supported for API providers"))
    }

    pub fn auth_style(&self) -> AuthStyle {
        crate::providers::catalog::auth_style_for(
            self.protocol,
            self.preset_slug.as_deref().or(Some(self.provider_id.as_str())),
        )
    }

    /// Auth + provider-specific headers for a request. `thinking` adds the
    /// Anthropic interleaved-thinking beta when relevant.
    fn request_headers(&self, thinking: bool) -> Vec<(String, String)> {
        let mut h: Vec<(String, String)> = Vec::new();
        match self.auth_style() {
            AuthStyle::Bearer => {
                if !self.api_key.is_empty() {
                    h.push(("Authorization".into(), format!("Bearer {}", self.api_key)));
                }
            }
            AuthStyle::Anthropic => {
                if !self.api_key.is_empty() {
                    h.push(("x-api-key".into(), self.api_key.clone()));
                }
                h.push((
                    "anthropic-version".into(),
                    super::anthropic::ANTHROPIC_VERSION.into(),
                ));
                if thinking {
                    h.push((
                        "anthropic-beta".into(),
                        super::anthropic::INTERLEAVED_THINKING_BETA.into(),
                    ));
                }
            }
            AuthStyle::GeminiHeader => {
                if !self.api_key.is_empty() {
                    h.push(("x-goog-api-key".into(), self.api_key.clone()));
                }
            }
            AuthStyle::None => {}
        }
        // OpenRouter attribution headers (optional but recommended).
        if self.preset_slug.as_deref() == Some("openrouter") {
            h.push(("HTTP-Referer".into(), "https://auralyne.app".into()));
            h.push(("X-Title".into(), "Auralyne".into()));
        }
        h
    }

    fn apply_headers(
        &self,
        req: reqwest::RequestBuilder,
        thinking: bool,
    ) -> reqwest::RequestBuilder {
        let mut r = req.header("Content-Type", "application/json");
        for (k, v) in self.request_headers(thinking) {
            r = r.header(k.as_str(), v.as_str());
        }
        r
    }

    // ---------- Tools ----------

    pub fn get_tools(&self) -> Vec<ToolDefinition> {
        let registry = self.tool_registry.lock().unwrap();
        registry.all().to_vec()
    }

    pub fn register_tool(&self, tool: ToolDefinition) {
        self.tool_registry.lock().unwrap().register(tool);
    }

    pub fn remove_tool(&self, name: &str) {
        self.tool_registry.lock().unwrap().remove(name);
    }

    pub fn screen_tools_enabled(&self) -> bool {
        crate::vision::screen::screen_tools_allowed(
            self.vision_enabled,
            self.vision_state(),
        )
    }

    pub fn vision_state(&self) -> VisionState {
        match self.capabilities.vision {
            CapabilityStatus::Supported => VisionState::VisionExternal,
            CapabilityStatus::Unsupported => VisionState::TextOnly,
            CapabilityStatus::Unknown => VisionState::VisionUnknown,
        }
    }

    /// Synthesized detection for UI gates that expect VisionDetection.
    pub fn vision_detection(&self) -> VisionDetection {
        VisionDetection {
            state: self.vision_state(),
            architecture: Some(format!("api:{}", self.protocol.as_str())),
            requires_mmproj: false,
            mmproj: None,
            candidates: vec![],
            confidence: 1.0,
            reason: format!(
                "API model capability reported by provider ({})",
                match self.capabilities.vision {
                    CapabilityStatus::Supported => "vision supported",
                    CapabilityStatus::Unsupported => "text only",
                    CapabilityStatus::Unknown => "unknown",
                }
            ),
        }
    }

    /// Media capabilities for attachment gating: image support comes from
    /// model metadata; video/audio are not claimed (providers handle
    /// transcoding differently and we do not advertise them).
    pub fn media_capabilities(&self) -> MediaCapabilities {
        use CapabilityStatus as CS;
        let image = match self.capabilities.vision {
            CapabilityStatus::Supported => CS::Supported,
            CapabilityStatus::Unsupported => CS::Unsupported,
            CapabilityStatus::Unknown => CS::Unknown,
        };
        MediaCapabilities {
            image,
            video: CS::Unsupported,
            audio: CS::Unsupported,
            reason: "API provider model".to_string(),
        }
    }

    /// Tools filtered exactly like the local path: registry → mode filter →
    /// prefs → screen tools. Reuses the same free functions. Borrows the
    /// registry slice like LlamaClient::get_filtered_tools — cloning every
    /// schema up front (get_tools().to_vec()) deep-copied hundreds of
    /// mcp__* definitions on every agentic iteration.
    pub fn get_filtered_tools(&self, operation_mode: &OperationMode) -> Vec<ToolDefinition> {
        let registry = self.tool_registry.lock().unwrap();
        crate::core::tool_filter::filtered_tools(
            registry.all(),
            operation_mode,
            self.screen_tools_enabled(),
        )
    }

    /// Whether this model exposes a reasoning-effort knob the UI should
    /// offer. Provider-dependent: Anthropic uses thinking budgets, Gemini
    /// thinkingBudget, OpenAI reasoning_effort.
    pub fn sends_reasoning_effort(&self) -> bool {
        match self.capabilities.thinking {
            CapabilityStatus::Supported => true,
            _ => false,
        }
    }

    // ---------- Model catalog ----------

    /// Fetch the provider's model list and enrich with capabilities.
    pub async fn fetch_models(&self) -> Result<Vec<ApiModelInfo>> {
        let raw = match self.protocol {
            ApiProtocol::OpenAiCompat => {
                let extra = self.extra_openai_headers();
                super::openai::list_models(&self.client, &self.base_url, &self.api_key, &extra)
                    .await?
            }
            ApiProtocol::Anthropic => {
                super::anthropic::list_models(&self.client, &self.base_url, &self.api_key).await?
            }
            ApiProtocol::Gemini => {
                super::gemini::list_models(&self.client, &self.base_url, &self.api_key).await?
            }
        };
        let ts = chrono::Utc::now().to_rfc3339();
        let mut out = Vec::with_capacity(raw.len());
        for (id, meta) in raw {
            let caps = match self.protocol {
                ApiProtocol::OpenAiCompat => super::openai::capabilities_for(&id, &meta),
                ApiProtocol::Anthropic => super::anthropic::capabilities_for(&id),
                ApiProtocol::Gemini => super::gemini::capabilities_for(&id, &meta),
            };
            let display = meta
                .get("display_name")
                .or_else(|| meta.get("displayName"))
                .or_else(|| meta.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            out.push(ApiModelInfo {
                provider_id: self.provider_id.clone(),
                provider_name: self.provider_name.clone(),
                model_id: id.clone(),
                display_name: if display.is_empty() { id } else { display },
                protocol: self.protocol,
                capabilities: caps,
                fetched_at: ts.clone(),
            });
        }
        Ok(out)
    }

    fn extra_openai_headers(&self) -> Vec<(String, String)> {
        let mut h = Vec::new();
        if self.preset_slug.as_deref() == Some("openrouter") {
            h.push(("HTTP-Referer".into(), "https://auralyne.app".into()));
            h.push(("X-Title".into(), "Auralyne".into()));
        }
        h
    }

    /// Cheap connectivity test: GET the model catalog with a short timeout.
    pub async fn test_connection(&self) -> ProviderTestResult {
        let start = Instant::now();
        match tokio::time::timeout(
            std::time::Duration::from_secs(20),
            self.fetch_models(),
        )
        .await
        {
            Ok(Ok(models)) => ProviderTestResult {
                ok: true,
                latency_ms: start.elapsed().as_millis() as u64,
                model_count: Some(models.len()),
                error: None,
                models,
            },
            Ok(Err(e)) => ProviderTestResult {
                ok: false,
                latency_ms: start.elapsed().as_millis() as u64,
                model_count: None,
                error: Some(e.to_string()),
                models: vec![],
            },
            Err(_) => ProviderTestResult {
                ok: false,
                latency_ms: start.elapsed().as_millis() as u64,
                model_count: None,
                error: Some("connection timed out after 20s".to_string()),
                models: vec![],
            },
        }
    }

    /// Short single-turn completion (conversation titles, tests).
    pub async fn generate_chat_response(
        &self,
        system: &str,
        user: &str,
        max_tokens: i32,
    ) -> Result<String> {
        match self.protocol {
            ApiProtocol::OpenAiCompat => {
                let body = serde_json::json!({
                    "model": self.model_id,
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": user}
                    ],
                    "max_tokens": max_tokens.max(256),
                    "stream": false
                });
                let url = super::openai::chat_url(&self.base_url);
                let mut req = self
                    .client
                    .post(&url)
                    .header("Content-Type", "application/json");
                for (k, v) in self.request_headers(false) {
                    req = req.header(k.as_str(), v.as_str());
                }
                for (k, v) in self.extra_openai_headers() {
                    req = req.header(k.as_str(), v.as_str());
                }
                let resp = req
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| anyhow::anyhow!("request failed: {}", e))?;
                let status = resp.status();
                // Non-streaming completions are small (bounded by
                // max_tokens) — cap anyway so a misbehaving endpoint
                // cannot exhaust memory.
                let text = crate::web::read_body_capped(resp, 2 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
                if !status.is_success() {
                    return Err(anyhow::anyhow!(
                        "{} — {}",
                        status_hint(status.as_u16()),
                        &text[..text.len().min(400)]
                    ));
                }
                let json: serde_json::Value = serde_json::from_str(&text)
                    .map_err(|e| anyhow::anyhow!("invalid JSON: {}", e))?;
                Ok(json
                    .pointer("/choices/0/message/content")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string())
            }
            ApiProtocol::Anthropic => {
                super::anthropic::simple_completion(
                    &self.client,
                    &self.base_url,
                    &self.api_key,
                    &self.model_id,
                    system,
                    user,
                    max_tokens,
                )
                .await
            }
            ApiProtocol::Gemini => {
                super::gemini::simple_completion(
                    &self.client,
                    &self.base_url,
                    &self.api_key,
                    &self.model_id,
                    system,
                    user,
                    max_tokens,
                )
                .await
            }
        }
    }

    // ---------- Streaming ----------

    /// Build the request (url, body, thinking flag) for this protocol.
    fn build_request(
        &self,
        messages: &[serde_json::Value],
        tools_json: &[serde_json::Value],
        forced_tool_call: bool,
        continuation: bool,
        operation_mode: OperationMode,
        enable_thinking: bool,
    ) -> (String, serde_json::Value, bool) {
        match self.protocol {
            ApiProtocol::OpenAiCompat => (
                super::openai::chat_url(&self.base_url),
                super::openai::build_chat_body(
                    &self.model_id,
                    messages,
                    tools_json,
                    forced_tool_call,
                    continuation,
                    &self.params,
                    operation_mode,
                    enable_thinking,
                    self.effective_ctx(),
                ),
                false,
            ),
            ApiProtocol::Anthropic => (
                super::anthropic::messages_url(&self.base_url),
                super::anthropic::build_chat_body(
                    &self.model_id,
                    messages,
                    tools_json,
                    forced_tool_call,
                    continuation,
                    &self.params,
                    operation_mode,
                    enable_thinking,
                    self.effective_ctx(),
                ),
                enable_thinking,
            ),
            ApiProtocol::Gemini => (
                super::gemini::stream_url(&self.base_url, &self.model_id),
                super::gemini::build_chat_body(
                    &self.model_id,
                    messages,
                    tools_json,
                    forced_tool_call,
                    continuation,
                    &self.params,
                    operation_mode,
                    enable_thinking,
                    self.effective_ctx(),
                ),
                false,
            ),
        }
    }

    /// POST the chat request and return the raw SSE byte stream.
    /// Retries transient failures (429 rate limit, 5xx, connect errors)
    /// with exponential backoff — free-tier providers routinely throttle
    /// agentic loops that fire one request per tool iteration.
    async fn open_stream(
        &self,
        url: &str,
        body: &serde_json::Value,
        thinking: bool,
        generation_cancelled: &Arc<TokioMutex<bool>>,
    ) -> Result<impl Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Unpin> {
        const MAX_ATTEMPTS: u32 = 4;
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            // Headers can take a while on queued free-tier models; cap the
            // wait so a dead endpoint surfaces an error instead of hanging
            // until the global 600s timeout.
            let send = self
                .apply_headers(self.client.post(url), thinking)
                .json(body)
                .send();
            let resp = match tokio::time::timeout(std::time::Duration::from_secs(120), send).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    if attempt < MAX_ATTEMPTS && is_retryable_reqwest_error(&e) {
                        if self
                            .sleep_before_retry(attempt, generation_cancelled, None)
                            .await
                        {
                            continue;
                        }
                        return Err(anyhow::anyhow!("generation cancelled"));
                    }
                    return Err(anyhow::anyhow!("provider request failed: {}", e));
                }
                Err(_) => {
                    if attempt < MAX_ATTEMPTS {
                        if self.sleep_before_retry(attempt, generation_cancelled, None).await {
                            continue;
                        }
                        return Err(anyhow::anyhow!("generation cancelled"));
                    }
                    return Err(anyhow::anyhow!(
                        "Le fournisseur n'a pas répondu sous 120s (file d'attente probable — réessaie ou change de modèle)"
                    ));
                }
            };
            let status = resp.status();
            if status.is_success() {
                return Ok(resp.bytes_stream());
            }
            let retry_after = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            // Error bodies are only inspected for a short message — cap the
            // read so a hostile/buggy endpoint cannot stream unbounded data.
            let text = crate::web::read_body_capped(resp, 256 * 1024)
                .await
                .unwrap_or_default();
            let code = status.as_u16();
            let retryable = matches!(code, 429 | 500 | 502 | 503 | 504);
            if retryable && attempt < MAX_ATTEMPTS {
                println!(
                    "[API] provider returned {} — retrying (attempt {}/{})",
                    code, attempt, MAX_ATTEMPTS
                );
                if self
                    .sleep_before_retry(attempt, generation_cancelled, retry_after)
                    .await
                {
                    continue;
                }
                return Err(anyhow::anyhow!("generation cancelled"));
            }
            let msg = extract_provider_error(&text).unwrap_or_else(|| text.clone());
            // OpenRouter wraps upstream failures: error.metadata.provider_name
            // names the backend that actually failed (e.g. "Nvidia") — surface
            // it so users know it's the provider's endpoint, not their key.
            let upstream = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/metadata/provider_name")
                        .and_then(|p| p.as_str())
                        .map(String::from)
                });
            let msg = match upstream {
                Some(p) if !msg.contains(&p) => format!("{} (upstream: {})", msg, p),
                _ => msg,
            };
            return Err(anyhow::anyhow!(
                "{} — {}",
                status_hint(code),
                truncate_str(&msg, 500)
            ));
        }
    }

    /// Backoff between stream-open retries: honours Retry-After when the
    /// provider sends one, otherwise 2s/4s/8s. Returns false when the user
    /// cancelled during the wait.
    async fn sleep_before_retry(
        &self,
        attempt: u32,
        generation_cancelled: &Arc<TokioMutex<bool>>,
        retry_after_secs: Option<u64>,
    ) -> bool {
        let delay = retry_after_secs
            .unwrap_or(0)
            .max(2u64.saturating_pow(attempt.min(4)))
            .min(30);
        let deadline = Instant::now() + std::time::Duration::from_secs(delay);
        loop {
            if *generation_cancelled.lock().await {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500).min(deadline - now)).await;
        }
    }

    /// Same signature as LlamaClient::generate_stream.
    #[allow(clippy::too_many_arguments)]
    pub async fn generate_stream<F>(
        &self,
        messages: Vec<serde_json::Value>,
        enable_thinking: bool,
        generation_cancelled: Arc<TokioMutex<bool>>,
        callback: F,
        include_tools: bool,
        operation_mode: OperationMode,
        forced_tool_names: &[String],
        continuation: bool,
        starting_episode_id: u32,
        starting_last_was_reasoning: bool,
        include_workspace_tools: bool,
        window: Option<&tauri::Window>,
    ) -> Result<(
        String,
        Option<String>,
        Vec<crate::core::StreamingToolCall>,
        u32,
        bool,
        crate::core::GenerationEndReason,
    )>
    where
        F: Fn(String, bool),
    {
        let _in_flight = self.begin_inference();
        *self.generation_stats.lock().await = None;

        // ---- Tool selection: identical pipeline to the local path ----
        let last_user_text = messages
            .iter()
            .rev()
            .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
            .and_then(|m| m.get("content"))
            .map(|c| match c {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => String::new(),
            })
            .unwrap_or_default();

        let mut tools = if include_tools {
            self.get_filtered_tools(&operation_mode)
        } else {
            Vec::new()
        };
        if !include_workspace_tools {
            tools.retain(|t| {
                !crate::core::WORKSPACE_TOOL_NAMES.contains(&t.name.as_str())
            });
        }
        if !forced_tool_names.is_empty() {
            tools.retain(|t| forced_tool_names.contains(&t.name));
        }
        let tools = crate::core::tool_filter::cap_by_relevance(
            tools,
            &last_user_text,
        );

        let (tools_json, _level) = if include_tools && !tools.is_empty() {
            crate::core::serialize_tool_definitions(
                &tools,
                crate::core::tool_schema_budget_for_ctx(self.effective_ctx()),
            )
        } else {
            (Vec::new(), 0)
        };
        let forced = include_tools && !tools.is_empty() && !forced_tool_names.is_empty();

        let (url, body, thinking) = self.build_request(
            &messages,
            &tools_json,
            forced,
            continuation,
            operation_mode,
            enable_thinking && self.capabilities.thinking != CapabilityStatus::Unsupported,
        );

        println!(
            "[API] {} → {} (model {}, tools {}, thinking {})",
            self.protocol.as_str(),
            url,
            self.model_id,
            tools_json.len(),
            enable_thinking
        );

        let byte_stream = self
            .open_stream(&url, &body, thinking, &generation_cancelled)
            .await?;
        let events = self.event_stream_decoded(byte_stream);

        consume_events(
            events,
            &generation_cancelled,
            callback,
            starting_episode_id,
            starting_last_was_reasoning,
            window,
            &self.generation_stats,
        )
        .await
    }

    /// Protocol-aware event stream (kept separate so decoder state lives
    /// in one place per request).
    fn event_stream_decoded(
        &self,
        byte_stream: impl Stream<Item = Result<bytes::Bytes, reqwest::Error>>
            + Unpin
            + Send
            + 'static,
    ) -> std::pin::Pin<Box<dyn Stream<Item = Result<NormalizedEvent>> + Send>> {
        match self.protocol {
            ApiProtocol::OpenAiCompat => Box::pin(sse_events(byte_stream, |p| {
                super::openai::decode_chunk(p)
            })),
            ApiProtocol::Anthropic => {
                let mut decoder = super::anthropic::AnthropicDecoder::new();
                Box::pin(sse_events_named_with(byte_stream, move |ev, data| {
                    decoder.decode(ev, data)
                }))
            }
            ApiProtocol::Gemini => {
                let mut decoder = super::gemini::GeminiDecoder::new();
                Box::pin(sse_events(byte_stream, move |p| decoder.decode(p)))
            }
        }
    }
}

// ---------- SSE → NormalizedEvent plumbing ----------

/// Unnamed `data:` payloads (OpenAI-compat, Gemini).
fn sse_events<S, F>(
    byte_stream: S,
    decode: F,
) -> std::pin::Pin<Box<dyn Stream<Item = Result<NormalizedEvent>> + Send>>
where
    S: Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Unpin + Send + 'static,
    F: FnMut(&str) -> Vec<NormalizedEvent> + Send + 'static,
{
    Box::pin(futures_util::stream::unfold(
        (byte_stream, SseFramer::new(), VecDeque::new(), decode),
        |(mut bs, mut framer, mut pending, mut decode)| async move {
            loop {
                if let Some(ev) = pending.pop_front() {
                    return Some((Ok(ev), (bs, framer, pending, decode)));
                }
                if framer.is_done() {
                    for payload in framer.finish() {
                        pending.extend(decode(&payload));
                    }
                    if let Some(ev) = pending.pop_front() {
                        return Some((Ok(ev), (bs, framer, pending, decode)));
                    }
                    return None;
                }
                match bs.next().await {
                    Some(Ok(chunk)) => {
                        for payload in framer.feed(&chunk) {
                            pending.extend(decode(&payload));
                        }
                    }
                    Some(Err(e)) => {
                        return Some((
                            Err(anyhow::anyhow!("stream read error: {}", e)),
                            (bs, framer, pending, decode),
                        ));
                    }
                    None => {
                        for payload in framer.finish() {
                            pending.extend(decode(&payload));
                        }
                        framer = SseFramer::new();
                        // mark done by feeding nothing; loop will drain pending
                        // then hit is_done? finish() doesn't set done — emulate.
                        // Simplest: push a sentinel via done flag.
                        // We can't set done (private); instead return remaining
                        // pending then None on next iteration — handled below.
                        if pending.is_empty() {
                            return None;
                        }
                    }
                }
            }
        },
    ))
}

/// Named `event:`/`data:` pairs (Anthropic).
fn sse_events_named_with<S, F>(
    byte_stream: S,
    decode: F,
) -> std::pin::Pin<Box<dyn Stream<Item = Result<NormalizedEvent>> + Send>>
where
    S: Stream<Item = Result<bytes::Bytes, reqwest::Error>> + Unpin + Send + 'static,
    F: FnMut(&str, &str) -> Vec<NormalizedEvent> + Send + 'static,
{
    Box::pin(futures_util::stream::unfold(
        (
            byte_stream,
            SseFramer::new(),
            VecDeque::new(),
            decode,
            String::new(),
            false,
        ),
        |(mut bs, mut framer, mut pending, mut decode, mut cur_event, mut stream_done)| async move {
            loop {
                if let Some(ev) = pending.pop_front() {
                    return Some((Ok(ev), (bs, framer, pending, decode, cur_event, stream_done)));
                }
                if stream_done {
                    return None;
                }
                match bs.next().await {
                    Some(Ok(chunk)) => {
                        for (name, payload) in framer.feed_named(&chunk) {
                            if let Some(ev_name) = name.strip_prefix("__event__:") {
                                cur_event = ev_name.to_string();
                                continue;
                            }
                            let ev_name = if cur_event.is_empty() {
                                ""
                            } else {
                                cur_event.as_str()
                            };
                            pending.extend(decode(ev_name, &payload));
                            cur_event.clear();
                        }
                        if framer.is_done() {
                            stream_done = true;
                        }
                    }
                    Some(Err(e)) => {
                        return Some((
                            Err(anyhow::anyhow!("stream read error: {}", e)),
                            (bs, framer, pending, decode, cur_event, stream_done),
                        ));
                    }
                    None => {
                        stream_done = true;
                    }
                }
            }
        },
    ))
}

/// Human-readable hint for an HTTP status code, prepended to provider
/// error bodies so failures are actionable (bad key vs rate limit vs
/// model missing) instead of a raw status + blob.
pub(crate) fn status_hint(code: u16) -> &'static str {
    match code {
        400 => "Requête refusée par le fournisseur (payload invalide ou paramètre non supporté)",
        401 => "Clé API invalide ou manquante — vérifie la clé dans Settings → AI providers",
        402 => "Crédits épuisés ou paiement requis sur le compte provider",
        403 => "Accès refusé — la clé n'a pas les droits pour ce modèle/endpoint",
        404 => "Modèle ou endpoint introuvable — vérifie le nom du modèle",
        408 => "Timeout côté provider",
        413 => "Requête trop volumineuse",
        422 => "Format de requête rejeté par le provider",
        429 => "Rate limit — trop de requêtes, réessaie dans quelques instants",
        500..=599 => "Erreur interne du provider — réessaie plus tard",
        _ => "Erreur provider",
    }
}

fn extract_provider_error(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    v.pointer("/error/message")
        .and_then(|m| m.as_str())
        .map(String::from)
        .or_else(|| {
            v.get("error")
                .and_then(|e| e.as_str())
                .map(String::from)
        })
}

/// Network-level failures worth retrying: connect timeouts, DNS hiccups,
/// connection resets. Request-build errors are not.
fn is_retryable_reqwest_error(e: &reqwest::Error) -> bool {
    e.is_connect() || e.is_timeout()
}

fn truncate_str(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        let mut end = n;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}
