// Model commands - Tauri command handlers for model operations
use crate::core::{
    AppState, DiscoveredModel, ModelCapabilitiesDetailed, ToolCall, ToolDefinition,
};
use tauri::State;

#[tauri::command]
pub async fn discover_models(state: State<'_, AppState>) -> Result<Vec<DiscoveredModel>, String> {
    // Try to use cached models first
    let cache = state.discovered_models.lock().await;
    if let Some(models) = cache.as_ref() {
        println!(
            "[Backend] Returning cached models ({} models)",
            models.len()
        );
        return Ok(models.clone());
    }
    drop(cache);

    // If cache is empty, discover and cache them
    println!("[Backend] Cache empty, discovering models...");
    let models_dir = state.model_downloader.dir().await;
    let models = crate::core::discover_local_models(&models_dir);

    // Update cache
    let mut cache = state.discovered_models.lock().await;
    *cache = Some(models.clone());

    Ok(models)
}

#[tauri::command]
pub async fn register_tool(state: State<'_, AppState>, tool: ToolDefinition) -> Result<(), String> {
    let llama = state.llama.lock().await;
    llama.register_tool(tool);
    Ok(())
}

#[tauri::command]
pub async fn get_registered_tools(
    state: State<'_, AppState>,
) -> Result<Vec<ToolDefinition>, String> {
    let llama = state.llama.lock().await;
    Ok(llama.get_tools())
}

#[tauri::command]
pub async fn get_tool_calls_for_message(
    state: State<'_, AppState>,
    message_id: i64,
) -> Result<Vec<ToolCall>, String> {
    let db = &state.db;
    db.get_tool_calls_for_message(message_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_tool_calls_for_conversation(
    state: State<'_, AppState>,
    conversation_id: i64,
) -> Result<Vec<ToolCall>, String> {
    let db = &state.db;
    println!(
        "[DB] Getting tool calls for conversation {}",
        conversation_id
    );
    match db.get_tool_calls_for_conversation(conversation_id) {
        Ok(calls) => {
            println!(
                "[DB] Found {} tool calls for conversation {}",
                calls.len(),
                conversation_id
            );
            Ok(calls)
        }
        Err(e) => {
            eprintln!(
                "[ERROR] Failed to get tool calls for conversation {}: {}",
                conversation_id, e
            );
            // Return empty array instead of error to avoid JSON parsing issues
            Ok(vec![])
        }
    }
}

/// TaskFlow plans persisted for a conversation (oldest first). Each entry
/// is the plan JSON plus its message_id so the UI can anchor the block to
/// the assistant message that declared it. Operations are not included -
/// they are grouped client-side from tool_calls.taskflow_step.
#[tauri::command]
pub async fn get_taskflow_plans(
    state: State<'_, AppState>,
    conversation_id: i64,
) -> Result<Vec<serde_json::Value>, String> {
    Ok(crate::taskflow::plans_for_conversation(
        state.db.as_ref(),
        conversation_id,
    ))
}

#[tauri::command]
pub async fn get_model_capabilities(
    state: State<'_, AppState>,
) -> Result<ModelCapabilitiesDetailed, String> {
    // File-based detection first: it reads the GGUF chat template and is
    // effectively instant. Going through /props first made the thinking
    // picker wait on a possibly-still-loading llama-server (no client
    // timeout → minutes of "nothing displayed").
    // API engine: capabilities come from the provider catalog entry, not
    // from GGUF/server detection. Only take the engine guard when API is
    // selected — for Local it locks the llama mutex, which a model switch
    // holds for the entire GGUF load, and the file-based detection below
    // does not need it.
    let engine_is_api = matches!(
        *state.engine_kind.lock().await,
        crate::providers::EngineKind::Api
    );
    if engine_is_api {
        let engine = state.engine_guard().await;
        if let Some(caps) = engine.api_model_capabilities() {
            use crate::core::CapabilityStatus as CS;
            let reason_for = |s: &CS, supported: &str, unsupported: &str, unknown: &str| {
                match s {
                    CS::Supported => supported.to_string(),
                    CS::Unsupported => unsupported.to_string(),
                    CS::Unknown => unknown.to_string(),
                }
            };
            let mut capabilities = ModelCapabilitiesDetailed::default();
            capabilities.vision.status = caps.vision.clone();
            capabilities.vision.reason = reason_for(
                &caps.vision,
                "Provider reports vision support",
                "Provider reports no vision support",
                "Vision support not advertised by provider",
            );
            capabilities.thinking.status = caps.thinking.clone();
            capabilities.thinking.controllable = false;
            capabilities.thinking.reason = reason_for(
                &caps.thinking,
                "Provider handles reasoning natively",
                "Provider reports no reasoning support",
                "Reasoning support not advertised by provider",
            );
            capabilities.tools.status = caps.tools.clone();
            capabilities.tools.reason = reason_for(
                &caps.tools,
                "Provider supports tool calling",
                "Provider reports no tool support",
                "Tool support not advertised by provider",
            );
            return Ok(capabilities);
        }
    }

    let current_model = state.current_model.lock().await.clone();
    let models_dir = state.model_downloader.dir().await;
    let model_path =
        crate::core::resolve_model_file(&models_dir, &current_model);

    let mut capabilities = model_path
        .as_deref()
        .map(crate::core::detect_model_capabilities)
        .unwrap_or_default();

    // Enrich with the running server's /props where file-based detection
    // is inconclusive (bounded 4s wait inside get_server_capabilities).
    if capabilities.thinking.status == crate::core::CapabilityStatus::Unknown
        || capabilities.vision.status == crate::core::CapabilityStatus::Unknown
    {
        // The llama mutex is held for the whole model load during a
        // switch — don't let the /props enrichment wait minutes behind
        // it. File-based detection above already answered; skip the
        // server merge when the lock is not immediately available.
        let llama = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            state.llama.lock(),
        )
        .await;
        if let Ok(llama) = llama {
            if let Ok(Some(server_caps)) = llama.get_server_capabilities().await {
                println!("[CAPABILITY] Merging server-reported capabilities from /props");
                if capabilities.thinking.status == crate::core::CapabilityStatus::Unknown {
                    capabilities.thinking = server_caps.thinking;
                }
                if capabilities.vision.status == crate::core::CapabilityStatus::Unknown {
                    capabilities.vision = server_caps.vision;
                }
            }
        }
    }

    Ok(capabilities)
}

#[tauri::command]
pub async fn select_model(
    model_name: String,
    provider: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut current_model = state.current_model.lock().await;
    *current_model = model_name.clone();

    let mut current_provider = state.current_provider.lock().await;
    *current_provider = provider;

    Ok(())
}

/// Compute the Auralyne fit plan for a model exactly as the spawn path
/// would (same requested context resolution, same lock rules). Returns
/// None when an explicit GPU placement is configured — in that case the
/// user manages devices manually and auto-fit does not apply.
async fn fit_report_for_model(
    state: &AppState,
    model_name: &str,
    model_path: &std::path::Path,
) -> Option<crate::gpu::fit::FitComputation> {
    if state
        .db
        .get_model_gpu_placement(model_name)
        .ok()
        .flatten()
        .is_some()
    {
        return None;
    }

    let settings = state.db.get_model_settings(model_name).ok().flatten();
    // A persisted auto-fit decline means llama.cpp defaults apply —
    // don't re-ask on every switch.
    if settings.as_ref().map(|s| s.fit_disabled).unwrap_or(false) {
        return None;
    }
    let default_ctx = state
        .db
        .get_user_settings()
        .ok()
        .map(|s| s.default_context_size.max(0) as usize)
        .unwrap_or(0);

    let ctx_locked = settings
        .as_ref()
        .map(|s| s.context_size > 0)
        .unwrap_or(false);
    let requested_ctx = settings
        .as_ref()
        .map(|s| s.context_size)
        .filter(|&c| c > 0)
        .map(|c| c as usize)
        .unwrap_or(default_ctx);
    // gpu_layers >= 90 is the "all layers" sentinel written by the
    // marketplace download path, not a manual pin (same rule as
    // LlamaClient::new_with_settings).
    let ngl_locked = settings.as_ref().and_then(|s| {
        (s.gpu_layers >= 0 && s.gpu_layers < 90).then_some(s.gpu_layers)
    });
    let cache_type_k = settings
        .as_ref()
        .map(|s| s.cache_type_k.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "q8_0".to_string());
    let cache_type_v = settings
        .as_ref()
        .map(|s| s.cache_type_v.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "q8_0".to_string());

    let llama_path = state.llama_path.lock().await.clone();
    let devices = crate::gpu::detection::detect_devices(Some(&llama_path));
    // Honor the picker Vision/MTP toggles: a disabled mmproj or draft
    // head costs no VRAM.
    let settings = state.db.get_user_settings().ok();
    let vision_on = settings.as_ref().map(|s| s.vision_enabled).unwrap_or(true);
    let mtp_on = settings.as_ref().map(|s| s.mtp_enabled).unwrap_or(false);
    let mmproj = if vision_on {
        crate::vision::mmproj::select_mmproj(model_path, None)
    } else {
        None
    };
    let draft = if mtp_on {
        crate::models::draft::select_draft(model_path)
    } else {
        None
    };

    Some(crate::gpu::fit::compute(&crate::gpu::fit::FitRequest {
        model_path: model_path.to_path_buf(),
        mmproj_path: mmproj.map(|m| m.path),
        draft_path: draft.map(|d| d.path),
        requested_ctx,
        cache_type_k,
        cache_type_v,
        devices,
        ctx_locked,
        ngl_locked,
        budget_milli: 1000,
    }))
}

/// Pre-flight fit check for the model picker: reports whether loading
/// this model requires the auto-fit confirmation popup.
/// File-based vision capability of the selected model, independent of
/// the running server. The attach gate needs to know whether the MODEL
/// can do vision even while llama-server runs without --mmproj (the
/// picker Vision toggle off) — /props would report Unsupported there.
#[tauri::command]
pub async fn get_model_vision_capability(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    // API engine: capabilities come from the provider catalog entry.
    // Video/audio attachments are not part of the API wire protocols.
    {
        let engine = state.engine_guard().await;
        if let Some(caps) = engine.api_model_capabilities() {
            let s = |c: &crate::core::CapabilityStatus| format!("{:?}", c);
            return Ok(serde_json::json!({
                "status": s(&caps.vision),
                "requires_mmproj": false,
                "mmproj_available": false,
                "modalities": {
                    "image": s(&caps.vision),
                    "video": "Unsupported",
                    "audio": "Unsupported",
                },
                "engine": "api",
            }));
        }
    }
    let model_name = state.current_model.lock().await.clone();
    let models_dir = state.model_downloader.dir().await;
    let Some(model_path) =
        crate::core::resolve_model_file(&models_dir, &model_name)
    else {
        return Ok(serde_json::json!({ "status": "Unknown" }));
    };
    let caps = crate::core::detect_vision_capability(&model_path);
    // Per-modality media capabilities (image/video/audio) from the
    // selected mmproj's clip.has_*_encoder keys + arch fallback — the
    // attach gate needs these independently of the running server.
    let media = crate::vision::detect_media_capabilities(&model_path);
    let status_str = |s: &crate::core::CapabilityStatus| {
        format!("{:?}", s)
    };
    Ok(serde_json::json!({
        "status": format!("{:?}", caps.status),
        "requires_mmproj": caps.requires_mmproj,
        "mmproj_available": caps.mmproj_available,
        "modalities": {
            "image": status_str(&media.image),
            "video": status_str(&media.video),
            "audio": status_str(&media.audio),
        },
        "media_reason": media.reason,
    }))
}

#[tauri::command]
pub async fn check_model_fit(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let models_dir = state.model_downloader.dir().await;
    let Some(model_path) =
        crate::core::resolve_model_file(&models_dir, &model_name)
    else {
        return Err(format!(
            "Model file not found: {:?}",
            models_dir.join(&model_name)
        ));
    };
    match fit_report_for_model(&state, &model_name, &model_path).await {
        Some(fit) => Ok(serde_json::json!({
            "needs_fit": fit.needs_fit,
            "fit": fit,
        })),
        None => Ok(serde_json::json!({
            "needs_fit": false,
            "managed": false,
        })),
    }
}

#[tauri::command]
pub async fn switch_model(
    model_name: String,
    auto_fit: Option<bool>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    switch_model_impl(model_name, auto_fit, state.inner()).await
}

/// Engine-aware local model switch. Also resets the persisted engine
/// selection to Local so a restart restores llama.cpp, not a stale API
/// provider.
pub(crate) async fn switch_model_impl(
    model_name: String,
    auto_fit: Option<bool>,
    state: &AppState,
) -> Result<serde_json::Value, String> {
    let current_model = state.current_model.lock().await.clone();
    println!("[MODEL SWITCH] Current: {}", current_model);
    println!("[MODEL SWITCH] Requested: {}", model_name);

    let models_dir = state.model_downloader.dir().await;
    let Some(model_path) =
        crate::core::resolve_model_file(&models_dir, &model_name)
    else {
        return Err(format!(
            "Model file not found: {:?}",
            models_dir.join(&model_name)
        ));
    };

    // Auto-fit gate: when the model does not fit the GPU at the requested
    // settings, ask the frontend to confirm before touching the running
    // server. auto_fit: None = ask, Some(true) = accepted, Some(false) =
    // declined (llama.cpp --fit applies instead).
    let fit_report = fit_report_for_model(&state, &model_name, &model_path).await;
    if let Some(fit) = &fit_report {
        if fit.needs_fit && auto_fit.is_none() {
            println!(
                "[MODEL SWITCH] Model needs fit (ctx {} -> {}, gpu_layers {}) - asking user",
                fit.requested_ctx, fit.ctx_size, fit.gpu_layers
            );
            return Ok(serde_json::json!({
                "status": "needs_fit",
                "fit": fit,
            }));
        }
    }

    // Persist the user's choice immediately: if the server restart below
    // fails or the app exits mid-switch, the next launch must still restore
    // THIS model instead of silently falling back to the previous one.
    {
        let mut path = dirs::config_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
        path.push("auralyne");
        path.push("last_model.json");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&model_name) {
            let _ = std::fs::write(&path, json);
        }
    }

    // Update current model NOW, before the server stop/restart below: the
    // switch can take minutes on big GGUFs, and get_model_capabilities /
    // file-based detection must already resolve the NEW model so the
    // thinking-effort picker and vision checks answer instantly instead
    // of waiting for llama-server to finish loading.
    {
        let mut current_model = state.current_model.lock().await;
        *current_model = model_name.clone();
    }

    println!("[MODEL SWITCH] Stopping old llama-server...");

    // Capture whether a server was actually running BEFORE killing it. The
    // restart decision below must not health-check the new client after the
    // old server is already dead - that always reports false and silently
    // defers the boot to the next message, stalling the first send by the
    // full model load time.
    let was_running = {
        let llama = state.llama.lock().await;
        let running = llama.health_check().await.unwrap_or(false);
        if let Err(e) = llama.stop_server().await {
            println!("Warning: Failed to stop server: {}", e);
        }
        running
    };

    println!("[MODEL SWITCH] Old llama-server stopped");

    // Get current config
    let mut config = state.current_config.lock().await.clone();
    let params = state.current_params.lock().await.clone();

    // Extract quantization from actual model filename
    let actual_quantization = crate::core::Quantization::from_filename(&model_name);
    println!(
        "[MODEL SWITCH] Actual quantization from filename: {}",
        actual_quantization.display_name()
    );

    println!("[MODEL SWITCH] Starting llama-server with {}", model_name);

    // Get llama.cpp path from state
    let mut llama_path = state.llama_path.lock().await.clone();

    // Self-heal: the session path may still point at the legacy dir if a
    // runtime was activated without the repoint landing (busy lock, older
    // build). When the managed runtime has a server, prefer it and repair
    // the session pointer so every later spawn benefits too.
    if crate::core::find_llama_server(&llama_path).is_none() {
        if let Some(mgr) = crate::runtime::manager() {
            let active = mgr.paths().active.clone();
            if crate::core::find_llama_server(&active).is_some() {
                println!("[MODEL SWITCH] session runtime path stale — using managed active: {:?}", active);
                llama_path = active.clone();
                *state.llama_path.lock().await = active;
            }
        }
    }

    println!("[MODEL SWITCH] llama.cpp path: {:?}", llama_path);
    println!("[MODEL SWITCH] model path: {:?}", model_path);

    // Load model settings from database
    let db = &state.db;
    let model_settings = db.get_model_settings(&model_name).map_err(|e| {
        println!("[MODEL SWITCH] Failed to load model settings: {}", e);
        e.to_string()
    })?;

    println!("[MODEL SWITCH] Model settings: {:?}", model_settings);

    // Global default context, used whenever the model has no custom
    // context_size (per-model settings always take priority). 0 = Auto:
    // the fit engine picks the largest window that fits.
    let default_ctx = db
        .get_user_settings()
        .ok()
        .map(|s| s.default_context_size.max(0) as usize)
        .unwrap_or(0);

    // Create new llama client with model settings
    let resolved_ctx: usize;
    let mut new_llama = if let Some(settings) = model_settings {
        println!(
            "[MODEL SWITCH] Using custom model settings: context={}",
            settings.context_size
        );
        let mut custom_config = config.clone();
        if settings.context_size > 0 {
            custom_config.context_length = settings.context_size as usize;
            resolved_ctx = custom_config.context_length;
        } else {
            // context_size = 0: inherit the global default context
            custom_config.context_length = default_ctx;
            resolved_ctx = default_ctx;
        }

        // Update AppState current_config with the resolved context
        {
            let mut current_config = state.current_config.lock().await;
            current_config.context_length = resolved_ctx;
        }

        let mut custom_params = params.clone();
        custom_params.apply_model_settings(&settings);

        // Update AppState current_params
        let mut current_params = state.current_params.lock().await;
        *current_params = custom_params.clone();
        drop(current_params);

        crate::core::LlamaClient::new_with_settings(
            "127.0.0.1".to_string(),
            8080,
            llama_path,
            model_path,
            custom_config,
            custom_params,
            actual_quantization.clone(),
            Some(settings),
        )
    } else {
        // No per-model settings: resolve fresh params = defaults + global profile.
        // Do NOT reuse current_params: it may carry the previous model's settings.
        println!("[MODEL SWITCH] Using default model settings + global profile");

        // No per-model settings: inherit the global default context
        config.context_length = default_ctx;
        resolved_ctx = default_ctx;
        {
            let mut current_config = state.current_config.lock().await;
            current_config.context_length = default_ctx;
        }
        println!(
            "[MODEL SWITCH] No per-model context, using global default_context_size = {}",
            default_ctx
        );

        let mut profile_params = crate::core::InferenceParams::default();
        if let Ok(user_settings) = db.get_user_settings() {
            profile_params.apply_inference_profile(&user_settings.inference_profile);
        }

        // Keep AppState current_params in sync for the next switch
        let mut current_params = state.current_params.lock().await;
        *current_params = profile_params.clone();
        drop(current_params);

        crate::core::LlamaClient::new(
            "127.0.0.1".to_string(),
            8080,
            llama_path,
            model_path,
            config,
            profile_params,
            actual_quantization.clone(),
        )
    };

    // GPU Manager: attach the persisted per-model placement. It is resolved
    // into llama-server args the next time the server spawns (lazy start or
    // the ensure_server_running call below).
    match db.get_model_gpu_placement(&model_name) {
        Ok(Some(cfg)) => {
            println!(
                "[MODEL SWITCH] GPU placement: mode={:?}, devices={:?}",
                cfg.placement.mode, cfg.placement.devices
            );
            new_llama.set_gpu_placement(Some(cfg.placement));
        }
        Ok(None) => new_llama.set_gpu_placement(None),
        Err(e) => println!("[MODEL SWITCH] GPU placement load failed: {}", e),
    }

    // Picker "Vision" toggle: carried over from user settings so a model
    // switch respawns with (or without) --mmproj accordingly.
    if let Ok(us) = db.get_user_settings() {
        new_llama.vision_enabled = us.vision_enabled;
        new_llama.mtp_enabled = us.mtp_enabled;
    }

    // Persist the user's auto-fit choice: accepting clears the flag,
    // declining sets it — the decline must survive restarts, otherwise
    // the fit engine silently re-engages on next launch.
    if let Some(accepted) = auto_fit {
        let disabled = !accepted;
        if let Err(e) = db.set_model_fit_disabled(&model_name, disabled) {
            println!("[MODEL SWITCH] Failed to persist fit_disabled: {}", e);
        }
    }

    // User declined auto-fit: bypass the Auralyne fit engine for this
    // model and let llama.cpp defaults (--fit) handle the offload.
    if auto_fit == Some(false) {
        new_llama.fit_disabled = true;
    }

    // Update state
    let mut llama_state = state.llama.lock().await;
    // The new client starts with an empty tool registry: carry over the tools
    // registered on the old one (built-ins, MCP tools, current schemas) instead
    // of re-declaring potentially stale definitions.
    let existing_tools = llama_state.get_tools();
    *llama_state = new_llama;
    for tool in existing_tools {
        llama_state.register_tool(tool);
    }
    llama_state.update_config(resolved_ctx);
    drop(llama_state);

    // Update current quantization in AppState
    let mut current_quantization = state.current_quantization.lock().await;
    *current_quantization = actual_quantization.clone();
    drop(current_quantization);

    // Restart immediately when a server was actually running: switching
    // models must kill + relaunch llama-server right away instead of
    // deferring the boot to the next message. When no server was running
    // (idle timeout / never started), keep the lazy start so picking a
    // model in the picker does not pay the full load time for nothing.
    let llama = state.llama.lock().await;
    if was_running {
        if let Err(e) = llama.ensure_server_running().await {
            return Err(format!("Failed to start server with new model: {}", e));
        }
        println!("[MODEL SWITCH] New llama-server ready");
    } else {
        println!("[MODEL SWITCH] Server was stopped - will start lazily on next message");
    }
    println!("[MODEL SWITCH] Loaded model: {}", model_name);

    println!("[MODEL SWITCH] Persistence updated");

    // Engine selection: switching to a local model deactivates API mode.
    // The ApiClient stays cached in state.api for a quick switch back.
    *state.engine_kind.lock().await = crate::providers::EngineKind::Local;
    {
        let sel = crate::providers::EngineSelection {
            kind: crate::providers::EngineKind::Local,
            provider_id: None,
            model_id: None,
            local_model: Some(model_name.clone()),
        };
        if let Err(e) = state.db.set_engine_selection(&sel) {
            println!("[MODEL SWITCH] engine_selection persist failed: {}", e);
        }
    }
    {
        let mut cp = state.current_provider.lock().await;
        *cp = "auralyne".to_string();
    }

    // Report the fit plan when auto-fit was applied so the UI can tell
    // the user the context/offload was adjusted automatically. The spawn's
    // own plan is authoritative: the pre-switch estimate ran while the old
    // server still held VRAM, so it can promise a context reduction the
    // real spawn did not need (or vice versa). Only fall back to it when
    // no spawn happened at all (lazy start).
    let spawn_fit = llama.last_fit_report().await;
    let fit_applied = match spawn_fit {
        Some(f) if f.needs_fit => Some(f),
        Some(_) => None,
        None => fit_report.filter(|f| f.needs_fit && auto_fit == Some(true)),
    };
    // server_running tells the frontend the truth: false means the model
    // is selected but llama-server has NOT booted (lazy start) — the UI
    // must stay in 'loading' instead of flashing 'ready' and triggering
    // a bogus "llama.cpp unreachable" popup on the next health poll.
    Ok(serde_json::json!({
        "status": "switched",
        "fit": fit_applied,
        "server_running": was_running,
    }))
}

#[tauri::command]
pub async fn get_current_model(state: State<'_, AppState>) -> Result<String, String> {
    let current_model = state.current_model.lock().await;
    Ok(current_model.clone())
}

#[tauri::command]
pub async fn get_current_info(
    _state: State<'_, AppState>,
) -> Result<crate::core::SystemInfo, String> {
    let info = crate::core::SystemInfo {
        cpu: "Unknown".to_string(),
        gpu: "Unknown".to_string(),
        ram_gb: crate::core::detect_ram_gb(),
        os: std::env::consts::OS.to_string(),
        compatible_models: vec![],
    };
    Ok(info)
}

#[tauri::command]
pub async fn check_llama_health(state: State<'_, AppState>) -> Result<bool, String> {
    // Engine-aware: API mode reports configured state without touching
    // llama-server (which must stay stopped).
    let engine = state.engine_guard().await;
    engine.health_check().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_generation(
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    println!("[CANCEL] Generation cancellation requested (conv {:?})", conversation_id);
    match conversation_id {
        // Targeted stop: only the generation registered on this chat is
        // cancelled - generations running in other conversations are
        // untouched (they have their own token).
        Some(id) => {
            if let Some(token) = state.cancel_token(id) {
                *token.lock().await = true;
            }
        }
        // No target: cancel every in-flight generation (app shutdown).
        None => {
            for token in state.cancel_all_generations() {
                *token.lock().await = true;
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn download_model(
    model_id: String,
    state: State<'_, AppState>,
    window: tauri::Window,
) -> Result<String, String> {
    println!("[MARKETPLACE] Download requested for model: {}", model_id);

    let file_path = match state
        .model_downloader
        .download_model_from_hf_url(&model_id, Some(&window))
        .await
    {
        Ok(p) => p,
        Err(e) => {
            // Surface the failure as a global notification event so it is
            // visible even when the user is not on the marketplace page.
            // A user-initiated cancel is not an error: skip the popup.
            let msg = e.to_string();
            if !msg.contains("cancelled") && !msg.contains("canceled") {
                let _ = window.emit("model_download_error", (&model_id, &msg));
            }
            return Err(msg);
        }
    };

    // Emit completion event
    let _ = window.emit("model_download_completed", (&model_id, &file_path));

    // Invalidate the discovered models cache so the new model appears immediately
    let mut cache = state.discovered_models.lock().await;
    *cache = None;
    drop(cache);
    println!("[MARKETPLACE] Model cache invalidated after download");

    // Save model settings to database with optimal llama.cpp parameters.
    // context_size = 0 means "inherit the global default" (Settings slider,
    // 12000 tokens by default) until the user customizes it per-model.
    let db = &state.db;
    let llama_params = get_model_llama_params(&model_id);

    // Use only the filename for settings lookup, not the full path
    let filename = std::path::Path::new(&file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&file_path);

    let settings = crate::core::ModelSettings {
        model_name: filename.to_string(),
        temperature: 0.7,
        top_p: 0.95,
        top_k: 20,
        min_p: 0.05,
        repeat_penalty: 1.0,
        repeat_last_n: 64,
        presence_penalty: 0.0,
        max_tokens: -1,
        seed: -1,
        context_size: 0,
        batch_size: llama_params["batch_size"].as_i64().unwrap_or(512) as i32,
        micro_batch_size: llama_params["micro_batch_size"].as_i64().unwrap_or(512) as i32,
        gpu_layers: llama_params["gpu_layers"].as_i64().unwrap_or(99) as i32,
        flash_attention: llama_params["flash_attention"].as_bool().unwrap_or(true),
        threads: -1,
        threads_batch: -1,
        cache_type_k: "q8_0".to_string(),
        cache_type_v: "q8_0".to_string(),
        backend: "auto".to_string(),
        stop_sequences: None,
        fit_disabled: false,
        frequency_penalty: 0.0,
        typical_p: 1.0,
        top_n_sigma: 1.0,
        xtc_probability: 0.0,
        xtc_threshold: 0.1,
        dynatemp_range: 0.0,
        dynatemp_exponent: 1.0,
        mirostat: 0,
        mirostat_tau: 5.0,
        mirostat_eta: 0.1,
        dry_multiplier: 0.8,
        dry_base: 1.75,
        dry_allowed_length: 2,
        dry_penalty_last_n: 4096,
        dry_sequence_breakers: None,
        ignore_eos: false,
    };

    db.save_model_settings(&settings)
        .map_err(|e| e.to_string())?;

    println!(
        "[MARKETPLACE] Download completed and settings saved for: {}",
        filename
    );
    Ok(file_path)
}

fn get_model_llama_params(model_id: &str) -> serde_json::Value {
    match model_id {
        "arduino-llm-7b-v2" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
        "qwen3.5-27b" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 256,
            "micro_batch_size": 256
        }),
        "qwen3.5-9b" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
        "qwen2.5-coder-14b" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
        "qwen2.5-coder-7b" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
        "qwen3-coder-next" => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
        _ => serde_json::json!({
            "kv_k": "Q8_0",
            "kv_v": "Q8_0",
            "gpu_layers": 99,
            "flash_attention": true,
            "parallel": 1,
            "batch_size": 512,
            "micro_batch_size": 512
        }),
    }
}

#[tauri::command]
pub async fn cancel_model_download(
    _model_id: String,
    state: State<'_, AppState>,
    _window: tauri::Window,
) -> Result<(), String> {
    println!("[MARKETPLACE] Cancel download requested");
    state.model_downloader.cancel_download().await;
    Ok(())
}

#[tauri::command]
pub async fn get_model_download_status(
    _model_id: String,
    _state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    Ok(serde_json::Value::Null)
}

#[tauri::command]
pub async fn get_marketplace_catalog() -> Result<Vec<serde_json::Value>, String> {
    let catalog = crate::core::ModelDownloadManager::get_model_catalog();
    catalog
        .into_iter()
        .map(|m| serde_json::to_value(m).map_err(|e| e.to_string()))
        .collect()
}

#[tauri::command]
pub async fn get_file_size(file_path: String) -> Result<u64, String> {
    let path = std::path::PathBuf::from(&file_path);
    let metadata =
        std::fs::metadata(&path).map_err(|e| format!("Failed to get file metadata: {}", e))?;
    Ok(metadata.len())
}

#[tauri::command]
pub async fn delete_model(model_id: String, state: State<'_, AppState>) -> Result<(), String> {
    println!("[MARKETPLACE] Delete requested for model: {}", model_id);

    // Try to find model info by ID first
    let model_info = crate::core::ModelDownloadManager::get_model_info(&model_id);

    let (filename, target_path) = if let Some(info) = model_info {
        (info.filename.clone(), info.filename)
    } else {
        // If not found in catalog, treat model_id as filename directly
        println!(
            "[MARKETPLACE] Model ID not in catalog, treating as filename: {}",
            model_id
        );
        (model_id.clone(), model_id.as_str().to_string())
    };

    let models_dir = state.model_downloader.dir().await;
    let Some(target_path) =
        crate::core::resolve_model_file(&models_dir, &target_path)
    else {
        return Err(format!(
            "Model file not found: {:?}",
            models_dir.join(&target_path)
        ));
    };

    println!("[MARKETPLACE] Deleting file: {:?}", target_path);

    // Models downloaded into a per-model subdirectory (models/{slug}/)
    // own their whole folder — remove it so mmproj/shards go with it.
    let parent = target_path.parent().unwrap_or(models_dir.as_path());
    let result = if parent != models_dir {
        std::fs::remove_dir_all(parent)
    } else {
        std::fs::remove_file(&target_path)
    };
    result.map_err(|e| format!("Failed to delete model: {}", e))?;

    // Also delete model settings from database
    let db = &state.db;
    let _ = db.delete_model_settings(&filename);

    println!("[MARKETPLACE] Delete completed");
    Ok(())
}

// ---------- rename / bulk delete / factory reset ----------

/// Sanitize a user-chosen model base name (the part before ".gguf" and
/// before any "-00001-of-00002" shard suffix).
fn sanitize_model_base_name(raw: &str) -> Result<String, String> {
    let mut s = raw.trim().to_string();
    // get() instead of indexing: a multibyte tail would make len-5 a
    // non-char-boundary and panic on user input.
    if s.len() >= 5
        && s.get(s.len() - 5..)
            .map(|t| t.eq_ignore_ascii_case(".gguf"))
            .unwrap_or(false)
    {
        s.truncate(s.len() - 5);
    }
    // A pasted full filename may still carry the "-00001-of-00002" shard
    // suffix — the shard suffix is re-appended per file, so strip it here
    // or the rename would produce "-of-00002-of-00002" doubled names.
    if let Some((base, _)) = shard_split(s.trim_end()) {
        s = base.to_string();
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        return Err("Model name cannot be empty".to_string());
    }
    if s.chars().any(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return Err("Model name contains invalid characters".to_string());
    }
    if s.len() > 120 {
        return Err("Model name is too long (max 120 chars)".to_string());
    }
    Ok(s)
}

/// Split a GGUF stem into (model prefix, shard suffix).
/// "Qwen-00001-of-00002" -> Some(("Qwen", "-00001-of-00002")).
/// Returns None for non-sharded names.
fn shard_split(stem: &str) -> Option<(&str, &str)> {
    let (prefix, suffix) = stem.rsplit_once("-of-")?;
    let (name_part, num) = prefix.rsplit_once('-')?;
    if !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
        && !suffix.is_empty()
        && suffix.chars().all(|c| c.is_ascii_digit())
    {
        Some((name_part, &stem[name_part.len()..]))
    } else {
        None
    }
}

fn gguf_stem(file_name: &str) -> Option<&str> {
    file_name
        .strip_suffix(".gguf")
        .or_else(|| file_name.strip_suffix(".GGUF"))
}

/// Rename a model: every shard of a sharded GGUF is renamed consistently
/// (llama.cpp requires the `-0000N-of-0000M` pattern), the mmproj and any
/// other sidecar files keep their names. All DB references keyed by the
/// old file name (settings, GPU placement, inference stats, conversation
/// model) are updated to the new primary file name.
#[tauri::command]
pub async fn rename_model(
    old_name: String,
    new_name: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let models_dir = state.model_downloader.dir().await;
    let Some(old_path) = crate::core::resolve_model_file(&models_dir, &old_name) else {
        return Err(format!("Model file not found: {}", old_name));
    };
    let new_base = sanitize_model_base_name(&new_name)?;

    let dir = old_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| models_dir.clone());
    let old_file = old_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid model file name".to_string())?
        .to_string();
    let old_stem = gguf_stem(&old_file)
        .ok_or_else(|| format!("Not a GGUF file: {}", old_file))?
        .to_string();

    // Renaming the loaded model: stop the server first — Windows keeps
    // file handles on mmap'd weights and the rename would fail anyway.
    let current = state.current_model.lock().await.clone();
    let is_current = current == old_name;
    if is_current {
        let llama = state.llama.lock().await;
        let _ = llama.stop_server().await;
    }

    // Collect (src, dst) pairs first so a name collision aborts BEFORE
    // anything is moved.
    let mut moves: Vec<(std::path::PathBuf, String)> = Vec::new();
    if let Some((prefix, _)) = shard_split(&old_stem) {
        let prefix = prefix.to_string();
        let rd = std::fs::read_dir(&dir)
            .map_err(|e| format!("Cannot list model directory: {}", e))?;
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else { continue };
            let Some(stem) = gguf_stem(fname) else { continue };
            let Some((pfx, shard_suffix)) = shard_split(stem) else { continue };
            if pfx == prefix {
                moves.push((p.clone(), format!("{}{}.gguf", new_base, shard_suffix)));
            }
        }
        if moves.is_empty() {
            return Err("No shard files found for this model".to_string());
        }
    } else {
        moves.push((old_path.clone(), format!("{}.gguf", new_base)));
    }

    for (_, dst) in &moves {
        if dir.join(dst).exists() {
            return Err(format!("A model named \"{}\" already exists", new_base));
        }
    }

    let mut new_primary_name: Option<String> = None;
    for (src, dst) in &moves {
        let dst_path = dir.join(dst);
        std::fs::rename(src, &dst_path)
            .map_err(|e| format!("Failed to rename {}: {}", src.display(), e))?;
        if src == &old_path {
            new_primary_name = Some(dst.clone());
        }
    }
    let new_model_name = new_primary_name.unwrap_or_else(|| moves[0].1.clone());

    // Update every DB reference keyed by the old file name.
    {
        let conn = state.db.conn.lock().unwrap();
        for sql in [
            "UPDATE model_settings SET model_name = ?2 WHERE model_name = ?1",
            "UPDATE model_gpu_placement SET model_name = ?2 WHERE model_name = ?1",
            "UPDATE inference_metrics SET model_name = ?2 WHERE model_name = ?1",
            "UPDATE conversations SET model = ?2 WHERE model = ?1",
        ] {
            let _ = conn.execute(sql, rusqlite::params![old_name, new_model_name]);
        }
    }

    if is_current {
        *state.current_model.lock().await = new_model_name.clone();
    }
    *state.discovered_models.lock().await = None;

    println!(
        "[MARKETPLACE] Renamed model {} -> {}",
        old_name, new_model_name
    );
    Ok(new_model_name)
}

/// Delete EVERY downloaded model: stops llama-server first (open file
/// handles would block deletion on Windows), removes all GGUF files and
/// per-model directories under the models dir, and clears the settings /
/// GPU-placement rows. Inference history is kept.
#[tauri::command]
pub async fn delete_all_models(state: State<'_, AppState>) -> Result<usize, String> {
    {
        let llama = state.llama.lock().await;
        let _ = llama.stop_server().await;
    }

    let models_dir = state.model_downloader.dir().await;
    let mut deleted = 0usize;
    let mut first_err: Option<String> = None;

    if let Ok(rd) = std::fs::read_dir(&models_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let is_gguf = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("gguf"))
                .unwrap_or(false);
            let res = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else if is_gguf {
                std::fs::remove_file(&p)
            } else {
                continue;
            };
            match res {
                Ok(()) => deleted += 1,
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(format!("{}: {}", p.display(), e));
                    }
                }
            }
        }
    }

    {
        let conn = state.db.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM model_settings", []);
        let _ = conn.execute("DELETE FROM model_gpu_placement", []);
    }
    *state.current_model.lock().await = String::new();
    *state.discovered_models.lock().await = None;

    if let Some(e) = first_err {
        println!("[MARKETPLACE] delete_all_models partial failure: {}", e);
    }
    println!("[MARKETPLACE] delete_all_models removed {} entries", deleted);
    Ok(deleted)
}

/// Factory reset: wipes every user table, restores default settings,
/// deletes EVERY file under the data dir — runtime, models, ffmpeg,
/// skills, connectors, workspaces — then the frontend relaunches the
/// app so nothing stale survives in memory. On the next boot the
/// startup pipeline re-provisions everything automatically: the runtime
/// update check re-downloads llama.cpp, the channel sync re-installs
/// official MCP connectors and re-syncs the model/skills catalogs, and
/// the onboarding wizard walks the user through picking a model.
#[tauri::command]
pub async fn factory_reset(state: State<'_, AppState>) -> Result<(), String> {
    {
        let llama = state.llama.lock().await;
        let _ = llama.stop_server().await;
    }

    // 1. Empty every user table, then restore the settings row to
    //    factory defaults (the row must exist for UPDATEs to land).
    {
        let conn = state.db.conn.lock().unwrap();
        let tables: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            rows.flatten().collect()
        };
        for table in &tables {
            if table == "user_settings" {
                continue;
            }
            conn.execute(&format!("DELETE FROM \"{}\"", table), [])
                .map_err(|e| format!("Failed to clear {}: {}", table, e))?;
        }
        conn.execute("DELETE FROM user_settings", [])
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO user_settings (id, custom_instructions, use_default_instructions, developer_mode, inference_profile, updated_at)
             VALUES (1, '', 1, 0, 'custom', ?1)",
            [chrono::Utc::now().to_rfc3339()],
        )
        .map_err(|e| e.to_string())?;
    }

    // 2. Stop every MCP session (stdio children included) and clear the
    //    in-memory connector list so nothing keeps running with wiped
    //    credentials until the relaunch.
    crate::mcp::runtime::stop_all().await;
    {
        let mut connectors = state.mcp_manager.connectors.lock().await;
        connectors.clear();
    }
    *state.current_model.lock().await = String::new();
    *state.discovered_models.lock().await = None;

    // 3. Delete every file/dir under the data dir — runtime, ffmpeg,
    //    models, skills, everything. The only survivors are the live
    //    SQLite files (still open — the tables are already empty).
    let models_dir = state.model_downloader.dir().await;
    let Some(data_dir) = models_dir.parent().map(|p| p.to_path_buf()) else {
        return Err("Cannot resolve data directory".to_string());
    };
    if let Ok(rd) = std::fs::read_dir(&data_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("auralyne.db") {
                continue;
            }
            let p = entry.path();
            let res = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            if let Err(e) = res {
                println!("[FACTORY-RESET] could not remove {}: {}", p.display(), e);
            }
        }
    }

    println!("[FACTORY-RESET] complete — frontend will relaunch");
    Ok(())
}
