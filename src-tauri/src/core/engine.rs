//! Engine unification: `EngineGuard` is the single interface the
//! generation path uses regardless of which backend produces tokens.
//! `EngineKind` (persisted) decides which guard `AppState::engine_guard`
//! returns.

use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex as TokioMutex;

use crate::providers::{ApiClient, EngineKind};
use crate::vision::{MediaCapabilities, VisionDetection, VisionState};

use super::client::{InFlightGuard, LlamaClient};
use super::{
    GenerationEndReason, GenerationStats, InferenceParams, OperationMode, StreamingToolCall,
    ToolDefinition,
};

/// Lock guard over whichever engine is currently selected. Held for the
/// duration of a generation turn, exactly like the old `llama` guard.
pub enum EngineGuard<'a> {
    Local(tokio::sync::MutexGuard<'a, LlamaClient>),
    /// `Option<ApiClient>`: None only if the persisted selection points at
    /// a provider that was deleted — every method degrades to an explicit
    /// error instead of panicking.
    Api(tokio::sync::MutexGuard<'a, Option<ApiClient>>),
}

impl<'a> EngineGuard<'a> {
    pub fn kind(&self) -> EngineKind {
        match self {
            EngineGuard::Local(_) => EngineKind::Local,
            EngineGuard::Api(_) => EngineKind::Api,
        }
    }

    fn api(&self) -> Result<&ApiClient> {
        match self {
            EngineGuard::Api(g) => g
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("API engine selected but no provider client configured")),
            EngineGuard::Local(_) => {
                Err(anyhow::anyhow!("not an API engine"))
            }
        }
    }

    /// Human-readable label of the active model (metrics, UI, logs).
    pub fn model_label(&self) -> String {
        match self {
            EngineGuard::Local(l) => l
                .model_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("local model")
                .to_string(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| {
                    if a.model_display_name.is_empty() {
                        format!("{}/{}", a.provider_name, a.model_id)
                    } else {
                        format!("{}/{}", a.provider_name, a.model_display_name)
                    }
                })
                .unwrap_or_else(|| "api model".to_string()),
        }
    }

    // ---------- Generation ----------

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
        Vec<StreamingToolCall>,
        u32,
        bool,
        GenerationEndReason,
    )>
    where
        F: Fn(String, bool),
    {
        match self {
            EngineGuard::Local(l) => {
                l.generate_stream(
                    messages,
                    enable_thinking,
                    generation_cancelled,
                    callback,
                    include_tools,
                    operation_mode,
                    forced_tool_names,
                    continuation,
                    starting_episode_id,
                    starting_last_was_reasoning,
                    include_workspace_tools,
                    window,
                )
                .await
            }
            EngineGuard::Api(g) => {
                let api = g.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("API engine selected but no provider client configured")
                })?;
                api.generate_stream(
                    messages,
                    enable_thinking,
                    generation_cancelled,
                    callback,
                    include_tools,
                    operation_mode,
                    forced_tool_names,
                    continuation,
                    starting_episode_id,
                    starting_last_was_reasoning,
                    include_workspace_tools,
                    window,
                )
                .await
            }
        }
    }

    pub async fn generate_chat_response(
        &self,
        system: &str,
        user: &str,
        max_tokens: i32,
    ) -> Result<String> {
        match self {
            EngineGuard::Local(l) => {
                l.generate_chat_response(system, user, max_tokens.max(0) as u32).await
            }
            EngineGuard::Api(g) => {
                let api = g.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("API engine selected but no provider client configured")
                })?;
                api.generate_chat_response(system, user, max_tokens).await
            }
        }
    }

    // ---------- Lifecycle / health ----------

    pub fn begin_inference(&self) -> InFlightGuard {
        match self {
            EngineGuard::Local(l) => l.begin_inference(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.begin_inference())
                .unwrap_or_else(|| InFlightGuard {
                    counter: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                    activity: Arc::new(std::sync::Mutex::new(std::time::Instant::now())),
                }),
        }
    }

    pub async fn health_check(&self) -> Result<bool> {
        match self {
            EngineGuard::Local(l) => l.health_check().await,
            EngineGuard::Api(g) => {
                let api = g.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("API engine selected but no provider client configured")
                })?;
                api.health_check().await
            }
        }
    }

    /// Authenticated "server actually usable" probe. For API providers a
    /// configured client counts as running (no local server to verify).
    pub async fn compatible_server_running(&self) -> bool {
        match self {
            EngineGuard::Local(l) => l.compatible_server_running().await,
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| {
                    // Cheap synchronous check is enough: generation itself
                    // surfaces real connectivity errors.
                    !a.model_id.is_empty()
                })
                .unwrap_or(false),
        }
    }

    /// Local engine ops are no-ops/errors in API mode — callers that only
    /// make sense for llama.cpp get an explicit error.
    pub async fn ensure_server_running(&self) -> Result<()> {
        match self {
            EngineGuard::Local(l) => l.ensure_server_running().await,
            EngineGuard::Api(_) => Ok(()),
        }
    }

    pub async fn stop_server(&self) -> Result<()> {
        match self {
            EngineGuard::Local(l) => l.stop_server().await,
            EngineGuard::Api(_) => Ok(()),
        }
    }

    pub fn touch_activity(&self) {
        match self {
            EngineGuard::Local(l) => l.touch_activity(),
            EngineGuard::Api(g) => {
                if let Some(a) = g.as_ref() {
                    a.touch_activity();
                }
            }
        }
    }

    // ---------- Context / params / stats ----------

    pub fn effective_ctx(&self) -> usize {
        match self {
            EngineGuard::Local(l) => l.effective_ctx(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.effective_ctx())
                .unwrap_or(super::DEFAULT_CONTEXT_SIZE as usize),
        }
    }

    pub fn get_context_length(&self) -> usize {
        self.effective_ctx()
    }

    pub async fn count_chat_input_tokens(
        &self,
        request_body: &serde_json::Value,
    ) -> Result<usize> {
        match self {
            EngineGuard::Local(l) => l.count_chat_input_tokens(request_body).await,
            EngineGuard::Api(g) => {
                let api = g.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("API engine selected but no provider client configured")
                })?;
                api.count_chat_input_tokens(request_body).await
            }
        }
    }

    pub fn params(&self) -> &InferenceParams {
        match self {
            EngineGuard::Local(l) => &l.params,
            EngineGuard::Api(g) => &g
                .as_ref()
                .expect("api engine")
                .params,
        }
    }

    pub fn params_mut(&mut self) -> &mut InferenceParams {
        match self {
            EngineGuard::Local(l) => &mut l.params,
            EngineGuard::Api(g) => &mut g
                .as_mut()
                .expect("api engine")
                .params,
        }
    }

    pub fn generation_stats(&self) -> &Arc<TokioMutex<Option<GenerationStats>>> {
        match self {
            EngineGuard::Local(l) => &l.generation_stats,
            EngineGuard::Api(g) => &g
                .as_ref()
                .expect("api engine")
                .generation_stats,
        }
    }

    // ---------- Tools ----------

    pub fn get_filtered_tools(&self, operation_mode: &OperationMode) -> Vec<ToolDefinition> {
        match self {
            EngineGuard::Local(l) => l.get_filtered_tools(operation_mode),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.get_filtered_tools(operation_mode))
                .unwrap_or_default(),
        }
    }

    pub fn screen_tools_enabled(&self) -> bool {
        match self {
            EngineGuard::Local(l) => l.screen_tools_enabled(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.screen_tools_enabled())
                .unwrap_or(false),
        }
    }

    // ---------- Capabilities ----------

    pub fn vision_state(&self) -> VisionState {
        match self {
            EngineGuard::Local(l) => l.vision_detection().state,
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.vision_state())
                .unwrap_or(VisionState::VisionUnknown),
        }
    }

    pub fn vision_detection(&self) -> VisionDetection {
        match self {
            EngineGuard::Local(l) => l.vision_detection(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.vision_detection())
                .unwrap_or_else(|| VisionDetection {
                    state: VisionState::VisionUnknown,
                    architecture: None,
                    requires_mmproj: false,
                    mmproj: None,
                    candidates: vec![],
                    confidence: 0.0,
                    reason: "no API engine".to_string(),
                }),
        }
    }

    /// Media capabilities for attachment gating (image/video/audio).
    pub fn media_capabilities(&self) -> MediaCapabilities {
        match self {
            EngineGuard::Local(l) => {
                crate::vision::detect_media_capabilities(l.current_model_path())
            }
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.media_capabilities())
                .unwrap_or_else(|| MediaCapabilities {
                    image: crate::core::CapabilityStatus::Unknown,
                    video: crate::core::CapabilityStatus::Unsupported,
                    audio: crate::core::CapabilityStatus::Unsupported,
                    reason: "no API engine".to_string(),
                }),
        }
    }

    /// API-model capabilities when the API engine is live (None for local —
    /// local capabilities come from GGUF/server detection instead).
    pub fn api_model_capabilities(&self) -> Option<crate::providers::ApiModelCapabilities> {
        match self {
            EngineGuard::Api(g) => g.as_ref().map(|a| a.capabilities.clone()),
            EngineGuard::Local(_) => None,
        }
    }

    /// Whether the model's template/provider exposes a reasoning-effort
    /// knob worth showing in the UI.
    pub fn sends_reasoning_effort(&self) -> bool {
        match self {
            EngineGuard::Local(l) => l.sends_reasoning_effort(),
            EngineGuard::Api(g) => g
                .as_ref()
                .map(|a| a.sends_reasoning_effort())
                .unwrap_or(false),
        }
    }

    /// Sync the user-facing vision toggle into whichever engine is live
    /// (screen-tools gate reads it per request).
    pub fn set_vision_enabled(&mut self, enabled: bool) {
        match self {
            EngineGuard::Local(l) => l.vision_enabled = enabled,
            EngineGuard::Api(g) => {
                if let Some(a) = g.as_mut() {
                    a.vision_enabled = enabled;
                }
            }
        }
    }
}
