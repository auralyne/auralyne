use super::*;

// --- Application State ---

pub struct AppState {
    pub db: Arc<Database>,
    pub llama: Arc<TokioMutex<LlamaClient>>,
    /// Active BYOK cloud engine. `Some` only while `engine_kind == Api`;
    /// shares the tool registry Arc with `llama` so MCP/plugin tools are
    /// identical in both modes.
    pub api: Arc<TokioMutex<Option<crate::providers::ApiClient>>>,
    /// Persisted engine selection — the single source of truth for which
    /// backend produces tokens (local llama.cpp vs remote BYOK provider).
    pub engine_kind: Arc<TokioMutex<crate::providers::EngineKind>>,
    pub model_downloader: Arc<ModelDownloader>,
    pub current_config: Arc<TokioMutex<ModelConfig>>,
    pub current_params: Arc<TokioMutex<InferenceParams>>,
    pub current_quantization: Arc<TokioMutex<Quantization>>,
    pub current_thinking_mode: Arc<TokioMutex<bool>>,
    /// Per-conversation generation cancellation tokens. Each send_message
    /// registers a fresh token keyed by conversation id; `cancel_generation`
    /// flips only the targeted chat's token, so stopping one chat can never
    /// resurrect or kill a generation running in another (the old single
    /// global flag was reset by every new send, reviving zombie streams).
    pub cancel_tokens: Arc<
        std::sync::Mutex<std::collections::HashMap<i64, Arc<TokioMutex<bool>>>>,
    >,
    pub tool_executor: Arc<ToolExecutor>,
    pub mcp_manager: Arc<McpManager>,
    pub current_model: Arc<TokioMutex<String>>,
    pub current_provider: Arc<TokioMutex<String>>,

    pub llama_path: Arc<TokioMutex<std::path::PathBuf>>,
    pub models_dir: Arc<TokioMutex<std::path::PathBuf>>,
    pub download_manager: Arc<downloads::DownloadManager>,
    pub notification_manager: Arc<notifications::NotificationManager>,
    pub discovered_models: Arc<TokioMutex<Option<Vec<DiscoveredModel>>>>,
    pub generation_stats: Arc<TokioMutex<Option<GenerationStats>>>,
    pub web_cache: Arc<TokioMutex<crate::web::WebCache>>,
    /// Live session state exposed to tools (about_auralyne): current mode,
    /// model and thinking flag, updated on every send_message.
    pub session_context: Arc<TokioMutex<SessionContext>>,
    /// Intelligent marketplace state (catalog cache, HF provider,
    /// favorites, download registry).
    pub marketplace: Arc<crate::marketplace::state::MarketplaceState>,
    /// Media generation orchestrator (image/video engines, lazy installs,
    /// external providers). Lives under `<app_data>/media/`.
    pub media: Arc<crate::media::manager::MediaManager>,
}

impl AppState {

    /// Register a fresh cancellation token for a generation on `conv_id`.
    /// Returns the token the generation pipeline polls; a stale token left
    /// by an earlier send on the same conversation is replaced.
    pub fn register_cancel(&self, conv_id: i64) -> Arc<TokioMutex<bool>> {
        let token = Arc::new(TokioMutex::new(false));
        self.cancel_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(conv_id, token.clone());
        token
    }

    /// Token of the generation currently registered on `conv_id`, if any.
    pub fn cancel_token(&self, conv_id: i64) -> Option<Arc<TokioMutex<bool>>> {
        self.cancel_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&conv_id)
            .cloned()
    }

    /// Drop the token once its generation returns (RAII guard in
    /// send_message covers every exit path, including errors).
    pub fn unregister_cancel(&self, conv_id: i64) {
        self.cancel_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&conv_id);
    }

    /// Every live token - used by the no-target cancel (app shutdown).
    pub fn cancel_all_generations(&self) -> Vec<Arc<TokioMutex<bool>>> {
        self.cancel_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }

    pub fn new_with_model(
        db: Database,
        llama: LlamaClient,
        model_downloader: ModelDownloader,
        model_name: String,
        llama_path: std::path::PathBuf,
        app_data_dir: std::path::PathBuf,
    ) -> Self {
        let ram_gb = detect_ram_gb();
        let quantization = Quantization::from_ram_gb(ram_gb);
        let config = ModelConfig::get_config(&ModelProfile::Fast); // Use Fast config as template
        let params = InferenceParams::default();
        let models_dir = model_downloader.models_dir.clone();
        let download_manager = Arc::new(downloads::DownloadManager::new());
        let notification_manager = Arc::new(notifications::NotificationManager::new());
        let db_arc = Arc::new(db);
        let mcp_manager = Arc::new(McpManager::new(db_arc.clone()));
        let session_context = Arc::new(TokioMutex::new(SessionContext::default()));
        let tool_executor = Arc::new(ToolExecutor::new(db_arc.clone(), session_context.clone()));
        let web_cache = Arc::new(TokioMutex::new(crate::web::WebCache::new()));
        let marketplace = Arc::new(crate::marketplace::state::MarketplaceState::new(models_dir.clone()));

        println!("Detected RAM: {} GB", ram_gb);
        println!(
            "Catalog quantization setting: {}",
            quantization.display_name()
        );
        println!("Using model: {}", model_name);
        let actual_quantization = Quantization::from_filename(&model_name);
        println!(
            "Actual model quantization: {}",
            actual_quantization.display_name()
        );

        // Load model settings from database to override defaults
        let model_settings = db_arc.get_model_settings(&model_name);
        let mut final_config = config;
        let mut final_params = params.clone();
        let has_custom_ctx = matches!(&model_settings, Ok(Some(s)) if s.context_size > 0);
        if let Ok(Some(settings)) = model_settings {
            println!(
                "[TRACE CONTEXT] DB context_size = {}",
                settings.context_size
            );
            println!("[TRACE CONTEXT] DB temperature = {}", settings.temperature);
            println!(
                "[TRACE CONTEXT] ModelConfig default context_length = {}",
                final_config.context_length
            );
            println!(
                "[TRACE CONTEXT] Default temperature = {}",
                final_params.temperature
            );

            // Apply all DB settings
            if settings.context_size > 0 {
                final_config.context_length = settings.context_size as usize;
            }
            final_params.apply_model_settings(&settings);

            println!(
                "[TRACE CONTEXT] ModelConfig effective context_length = {}",
                final_config.context_length
            );
            println!(
                "[TRACE CONTEXT] Effective temperature = {}",
                final_params.temperature
            );
        } else {
            // No per-model settings: apply the global inference profile if set
            let profile = db_arc
                .get_user_settings()
                .map(|s| s.inference_profile)
                .unwrap_or_else(|_| "custom".to_string());
            if final_params.apply_inference_profile(&profile) {
                println!(
                    "[TRACE CONTEXT] No custom settings in DB, using profile '{}' (temp={})",
                    profile, final_params.temperature
                );
            } else {
                println!(
                    "[TRACE CONTEXT] No custom settings in DB, using defaults (context={}, temp={})",
                    final_config.context_length, final_params.temperature
                );
            }
        }

        // Mirror main.rs: the global default context applies when the model
        // has no per-model context_size, so current_config matches the
        // context the LlamaClient was actually spawned with. Without this,
        // context budgeting trims at DEFAULT_CONTEXT_SIZE (12000) while the
        // server runs much larger, wiping tool history mid-loop.
        if !has_custom_ctx {
            if let Ok(user_settings) = db_arc.get_user_settings() {
                // 0 = Auto: context_length stays 0 so the fit engine gets
                // no ceiling and picks the largest window that fits.
                // A pinned global value becomes the ceiling for models
                // that remain on Auto.
                final_config.context_length =
                    user_settings.default_context_size.max(0) as usize;
            }
        }

        let engine_kind = db_arc
            .get_engine_selection()
            .map(|s| s.kind)
            .unwrap_or(crate::providers::EngineKind::Local);
        if engine_kind == crate::providers::EngineKind::Api {
            println!("[ENGINE] Restored API engine selection at startup");
        }

        let llama_arc = Arc::new(TokioMutex::new(llama));
        let media = crate::media::manager::MediaManager::new(
            &app_data_dir,
            llama_arc.clone(),
            llama_path.clone(),
            db_arc.clone(),
        );

        Self {
            db: db_arc,
            llama: llama_arc,
            api: Arc::new(TokioMutex::new(None)),
            engine_kind: Arc::new(TokioMutex::new(engine_kind)),
            model_downloader: Arc::new(model_downloader),
            current_config: Arc::new(TokioMutex::new(final_config)),
            current_params: Arc::new(TokioMutex::new(final_params)),
            current_quantization: Arc::new(TokioMutex::new(quantization)),
            current_thinking_mode: Arc::new(TokioMutex::new(false)),
            cancel_tokens: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            tool_executor,
            session_context,
            mcp_manager,
            current_model: Arc::new(TokioMutex::new(model_name)),
            current_provider: Arc::new(TokioMutex::new("auralyne".to_string())),
            llama_path: Arc::new(TokioMutex::new(llama_path)),
            models_dir: Arc::new(TokioMutex::new(models_dir)),
            download_manager,
            notification_manager,
            discovered_models: Arc::new(TokioMutex::new(None)),
            generation_stats: Arc::new(TokioMutex::new(None)),
            web_cache,
            marketplace,
            media,
        }
    }

    pub fn new_without_llama(
        db: Database,
        model_downloader: ModelDownloader,
        llama_path: std::path::PathBuf,
        app_data_dir: std::path::PathBuf,
    ) -> Self {
        let ram_gb = detect_ram_gb();
        let quantization = Quantization::from_ram_gb(ram_gb);
        let config = ModelConfig::get_config(&ModelProfile::Fast);
        let params = InferenceParams::default();
        let models_dir = model_downloader.models_dir.clone();
        let download_manager = Arc::new(downloads::DownloadManager::new());
        let notification_manager = Arc::new(notifications::NotificationManager::new());
        let db_arc = Arc::new(db);
        let mcp_manager = Arc::new(McpManager::new(db_arc.clone()));
        let web_cache = Arc::new(TokioMutex::new(crate::web::WebCache::new()));
        let marketplace = Arc::new(crate::marketplace::state::MarketplaceState::new(models_dir.clone()));

        println!("Detected RAM: {} GB", ram_gb);
        println!(
            "Catalog quantization setting: {}",
            quantization.display_name()
        );
        println!("No local models - using 'No model available' state");

        // Create a dummy llama client that won't be used
        let dummy_llama = LlamaClient::new(
            "127.0.0.1".to_string(),
            8080,
            llama_path.clone(),
            std::path::PathBuf::from("placeholder.gguf"),
            config.clone(),
            params.clone(),
            quantization.clone(),
        );
        let session_context = Arc::new(TokioMutex::new(SessionContext::default()));
        let tool_executor = Arc::new(ToolExecutor::new(db_arc.clone(), session_context.clone()));

        let engine_kind = db_arc
            .get_engine_selection()
            .map(|s| s.kind)
            .unwrap_or(crate::providers::EngineKind::Local);

        let llama_arc = Arc::new(TokioMutex::new(dummy_llama));
        let media = crate::media::manager::MediaManager::new(
            &app_data_dir,
            llama_arc.clone(),
            llama_path.clone(),
            db_arc.clone(),
        );

        Self {
            db: db_arc,
            llama: llama_arc,
            api: Arc::new(TokioMutex::new(None)),
            engine_kind: Arc::new(TokioMutex::new(engine_kind)),
            model_downloader: Arc::new(model_downloader),
            current_config: Arc::new(TokioMutex::new(config)),
            current_params: Arc::new(TokioMutex::new(params)),
            current_quantization: Arc::new(TokioMutex::new(quantization)),
            current_thinking_mode: Arc::new(TokioMutex::new(false)),
            cancel_tokens: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            tool_executor,
            session_context,
            mcp_manager,
            current_model: Arc::new(TokioMutex::new(String::new())),
            current_provider: Arc::new(TokioMutex::new("auralyne".to_string())),
            llama_path: Arc::new(TokioMutex::new(llama_path)),
            models_dir: Arc::new(TokioMutex::new(models_dir)),
            download_manager,
            notification_manager,
            discovered_models: Arc::new(TokioMutex::new(None)),
            generation_stats: Arc::new(TokioMutex::new(None)),
            web_cache,
            marketplace,
            media,
        }
    }

    /// Lock the currently selected engine. Generation paths use this
    /// instead of `state.llama` directly so local and API models share one
    /// code path. When the persisted selection is API but no client exists
    /// yet (fresh boot), the client is rebuilt lazily here from the DB.
    pub async fn engine_guard(&self) -> crate::core::EngineGuard<'_> {
        let mut kind = *self.engine_kind.lock().await;
        if kind == crate::providers::EngineKind::Api {
            if !self.ensure_api_client().await {
                // Persisted provider vanished (deleted/disabled): fall back
                // to the local engine rather than erroring every send.
                kind = crate::providers::EngineKind::Local;
                *self.engine_kind.lock().await = kind;
            }
        }
        match kind {
            crate::providers::EngineKind::Local => {
                crate::core::EngineGuard::Local(self.llama.lock().await)
            }
            crate::providers::EngineKind::Api => {
                crate::core::EngineGuard::Api(self.api.lock().await)
            }
        }
    }

    /// Rebuild the ApiClient from the persisted engine selection when the
    /// API engine is active but no client is loaded (app boot, provider
    /// re-added). Returns false when the selection is unusable — caller
    /// falls back to Local.
    async fn ensure_api_client(&self) -> bool {
        {
            let slot = self.api.lock().await;
            if slot.is_some() {
                return true;
            }
        }
        let sel = match self.db.get_engine_selection() {
            Ok(s) => s,
            Err(_) => return false,
        };
        let (provider_id, model_id) = match (sel.provider_id, sel.model_id) {
            (Some(p), Some(m)) => (p, m),
            _ => return false,
        };
        let provider = match self.db.get_api_provider(&provider_id) {
            Ok(Some(p)) if p.enabled => p,
            _ => {
                println!("[ENGINE] persisted API provider missing/disabled - falling back to local");
                return false;
            }
        };
        let model_info = self
            .db
            .get_api_model(&provider_id, &model_id)
            .ok()
            .flatten()
            .unwrap_or_else(|| crate::providers::ApiModelInfo {
                provider_id: provider_id.clone(),
                provider_name: provider.name.clone(),
                model_id: model_id.clone(),
                display_name: model_id.clone(),
                protocol: provider.protocol,
                capabilities: crate::providers::ApiModelCapabilities::default(),
                fetched_at: String::new(),
            });
        let params = self.current_params.lock().await.clone();
        let vision_enabled = self
            .db
            .get_user_settings()
            .map(|s| s.vision_enabled)
            .unwrap_or(true);
        let tool_registry = self.llama.lock().await.tool_registry.clone();
        let client = crate::providers::ApiClient::new(
            &provider,
            Some(&model_info),
            tool_registry,
            params,
            vision_enabled,
        );
        *self.api.lock().await = Some(client);
        {
            let mut cm = self.current_model.lock().await;
            *cm = format!("{}/{}", provider.name, model_info.display_name);
        }
        {
            let mut cp = self.current_provider.lock().await;
            *cp = provider.name.clone();
        }
        println!("[ENGINE] Restored API engine: {}/{}", provider.name, model_id);
        true
    }

    /// Convenience: is the API engine currently selected?
    pub async fn is_api_engine(&self) -> bool {
        *self.engine_kind.lock().await == crate::providers::EngineKind::Api
    }


}
