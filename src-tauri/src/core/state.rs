use super::*;

// --- Application State ---

pub struct AppState {
    pub db: Arc<Database>,
    pub llama: Arc<TokioMutex<LlamaClient>>,
    pub model_downloader: Arc<ModelDownloader>,
    pub current_config: Arc<TokioMutex<ModelConfig>>,
    pub current_params: Arc<TokioMutex<InferenceParams>>,
    pub current_quantization: Arc<TokioMutex<Quantization>>,
    pub current_thinking_mode: Arc<TokioMutex<bool>>,
    pub generation_cancelled: Arc<TokioMutex<bool>>,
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
}

impl AppState {

    pub fn new_with_model(
        db: Database,
        llama: LlamaClient,
        model_downloader: ModelDownloader,
        model_name: String,
        llama_path: std::path::PathBuf,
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
                if user_settings.default_context_size > 0 {
                    final_config.context_length = user_settings.default_context_size as usize;
                }
            }
        }

        Self {
            db: db_arc,
            llama: Arc::new(TokioMutex::new(llama)),
            model_downloader: Arc::new(model_downloader),
            current_config: Arc::new(TokioMutex::new(final_config)),
            current_params: Arc::new(TokioMutex::new(final_params)),
            current_quantization: Arc::new(TokioMutex::new(quantization)),
            current_thinking_mode: Arc::new(TokioMutex::new(false)),
            generation_cancelled: Arc::new(TokioMutex::new(false)),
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
        }
    }

    pub fn new_without_llama(
        db: Database,
        model_downloader: ModelDownloader,
        llama_path: std::path::PathBuf,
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

        Self {
            db: db_arc,
            llama: Arc::new(TokioMutex::new(dummy_llama)),
            model_downloader: Arc::new(model_downloader),
            current_config: Arc::new(TokioMutex::new(config)),
            current_params: Arc::new(TokioMutex::new(params)),
            current_quantization: Arc::new(TokioMutex::new(quantization)),
            current_thinking_mode: Arc::new(TokioMutex::new(false)),
            generation_cancelled: Arc::new(TokioMutex::new(false)),
            tool_executor,
            session_context,
            mcp_manager,
            current_model: Arc::new(TokioMutex::new("None".to_string())),
            current_provider: Arc::new(TokioMutex::new("auralyne".to_string())),
            llama_path: Arc::new(TokioMutex::new(llama_path)),
            models_dir: Arc::new(TokioMutex::new(models_dir)),
            download_manager,
            notification_manager,
            discovered_models: Arc::new(TokioMutex::new(None)),
            generation_stats: Arc::new(TokioMutex::new(None)),
            web_cache,
            marketplace,
        }
    }



}
