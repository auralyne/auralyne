// Settings commands - Tauri command handlers for settings operations
use crate::core::{AppState, ModelSettings, UserSettings};
use tauri::State;

#[tauri::command]
pub async fn get_user_settings(state: State<'_, AppState>) -> Result<UserSettings, String> {
    println!("[Settings] get_user_settings called");
    let db = &state.db;
    let result = db.get_user_settings().map_err(|e| {
        println!("[Settings] Error getting user settings: {}", e);
        e.to_string()
    });
    println!("[Settings] User settings retrieved: {:?}", result);
    result
}

/// Effective models directory (custom setting or platform default).
#[tauri::command]
pub async fn get_models_dir(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.models_dir.lock().await.to_string_lossy().to_string())
}

/// Change the models directory. All downloads, imports and model
/// detection use it immediately; the choice persists across restarts.
/// Pass an empty string to restore the platform default.
#[tauri::command]
pub async fn set_models_dir(
    path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let trimmed = path.trim();
    let resolved = if trimmed.is_empty() {
        // Restore default: app-data/models (release) or the dev tree.
        state.model_downloader.default_dir.clone()
    } else {
        let p = std::path::PathBuf::from(trimmed);
        std::fs::create_dir_all(&p)
            .map_err(|e| format!("Cannot create directory: {}", e))?;
        p
    };

    // Persist in user_settings so the next launch resolves the same dir.
    let mut settings = state.db.get_user_settings().map_err(|e| e.to_string())?;
    settings.models_dir = if trimmed.is_empty() {
        String::new()
    } else {
        resolved.to_string_lossy().to_string()
    };
    state.db.update_user_settings(&settings).map_err(|e| e.to_string())?;

    // Hot-swap the live paths: marketplace + settings discovery read
    // state.models_dir, the downloader keeps its own active_dir.
    *state.models_dir.lock().await = resolved.clone();
    state.model_downloader.set_dir(resolved.clone()).await;
    // Invalidate cached discovery so the new folder is scanned.
    *state.discovered_models.lock().await = None;

    Ok(resolved.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn update_user_settings(
    settings: UserSettings,
    state: State<'_, AppState>,
) -> Result<(), String> {
    println!(
        "[Settings] update_user_settings called with: {:?}",
        settings
    );
    let db = &state.db;
    let result = db.update_user_settings(&settings).map_err(|e| {
        println!("[Settings] Error updating user settings: {}", e);
        e.to_string()
    });
    result?;
    println!("[Settings] User settings updated successfully");

    // Hot-apply the inference profile when the loaded model has no custom
    // settings (priority: model settings > profile > defaults).
    let model_name = state.current_model.lock().await.clone();
    let model_settings = db.get_model_settings(&model_name).unwrap_or(None);
    let has_custom = model_settings.is_some();
    // context_size = 0 in model_settings means "inherit global default"
    let has_custom_ctx = model_settings
        .as_ref()
        .map(|s| s.context_size > 0)
        .unwrap_or(false);
    if !has_custom {
        let profile = settings.inference_profile.clone();
        let mut effective = crate::core::InferenceParams::default();
        effective.apply_inference_profile(&profile);

        let mut engine = state.engine_guard().await;
        effective.enable_thinking = engine.params().enable_thinking;
        effective.reasoning_effort = engine.params().reasoning_effort.clone();
        // Log old -> new for every sampling param changed by the profile switch
        macro_rules! pdiff {
            ($name:literal, $f:ident) => {
                if engine.params().$f != effective.$f {
                    println!(
                        "[SETTINGS] inference_profile '{}' applied: {}: {:?} -> {:?}",
                        profile, $name, engine.params().$f, effective.$f
                    );
                }
            };
        }
        pdiff!("temperature", temperature);
        pdiff!("top_p", top_p);
        pdiff!("top_k", top_k);
        pdiff!("min_p", min_p);
        pdiff!("presence_penalty", presence_penalty);
        pdiff!("repeat_penalty", repeat_penalty);
        pdiff!("repeat_last_n", repeat_last_n);
        pdiff!("max_tokens", max_tokens);
        pdiff!("seed", seed);
        pdiff!("stop_sequences", stop_sequences);
        *engine.params_mut() = effective.clone();
        drop(engine);

        let mut current_params = state.current_params.lock().await;
        *current_params = effective;
    }

    // Hot-apply the global default context when the loaded model has no
    // custom settings (per-model context_size always takes priority).
    let new_ctx = settings.default_context_size.max(0) as usize;
    if !has_custom_ctx {
        let current_ctx = state.current_config.lock().await.context_length;
        if current_ctx != new_ctx {
            let mut config = state.current_config.lock().await;
            config.context_length = new_ctx;
            drop(config);

            // Context length is a llama-server concern: API providers fix
            // their own window, so only reload the local engine.
            if state.is_api_engine().await {
                println!(
                    "[SETTINGS] API engine active - provider manages context size (config updated to {})",
                    new_ctx
                );
            } else {
                let mut llama = state.llama.lock().await;
                match llama.apply_context_length(new_ctx).await {
                    Ok(reloaded) => println!(
                        "[SETTINGS] default_context_size applied: {} -> {} (server reloaded: {})",
                        current_ctx, new_ctx, reloaded
                    ),
                    Err(e) => println!(
                        "[SETTINGS] Failed to apply default_context_size {}: {}",
                        new_ctx, e
                    ),
                }
            }
        }
    }

    // Enabling "Start llama.cpp at launch" boots the server immediately so
    // the toggle has a visible effect without waiting for a restart.
    // ensure_server_running is a no-op when a compatible server is already up.
    // Skipped entirely in API mode: the local engine must stay stopped.
    if settings.llama_autostart && !state.is_api_engine().await {
        let llama = state.llama.clone();
        tauri::async_runtime::spawn(async move {
            let client = llama.lock().await;
            if let Err(e) = client.ensure_server_running().await {
                println!("[SETTINGS] llama_autostart failed: {}", e);
            }
        });
    }

    Ok(())
}

#[tauri::command]
pub async fn get_model_settings(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<Option<ModelSettings>, String> {
    println!("[Settings] get_model_settings called for: {}", model_name);
    let db = &state.db;
    let result = db.get_model_settings(&model_name).map_err(|e| {
        println!("[Settings] Error getting model settings: {}", e);
        e.to_string()
    });
    if let Ok(Some(ref settings)) = &result {
        println!(
            "[Settings] Model settings from DB: temp={}, context={}",
            settings.temperature, settings.context_size
        );
    } else {
        println!(
            "[Settings] No custom settings found in DB for model: {}",
            model_name
        );
    }
    result
}

#[tauri::command]
pub async fn save_model_settings(
    settings: ModelSettings,
    state: State<'_, AppState>,
) -> Result<(), String> {
    println!(
        "[Settings] save_model_settings called for: {} with temp: {}, context: {}",
        settings.model_name, settings.temperature, settings.context_size
    );
    let db = &state.db;
    let result = db.save_model_settings(&settings).map_err(|e| {
        println!("[Settings] Error saving model settings: {}", e);
        e.to_string()
    });
    println!("[Settings] Model settings saved successfully to database");
    result
}

#[tauri::command]
pub async fn get_all_model_settings(
    state: State<'_, AppState>,
) -> Result<Vec<ModelSettings>, String> {
    println!("[Settings] get_all_model_settings called");
    let db = &state.db;
    let result = db.get_all_model_settings().map_err(|e| {
        println!("[Settings] Error getting all model settings: {}", e);
        e.to_string()
    });
    println!(
        "[Settings] All model settings retrieved: {} settings",
        result.as_ref().map(|s| s.len()).unwrap_or(0)
    );
    result
}

#[tauri::command]
pub async fn delete_model_settings(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    println!(
        "[Settings] delete_model_settings called for: {}",
        model_name
    );
    let db = &state.db;
    let result = db.delete_model_settings(&model_name).map_err(|e| {
        println!("[Settings] Error deleting model settings: {}", e);
        e.to_string()
    });
    println!("[Settings] Model settings deleted successfully");
    result
}

#[tauri::command]
pub async fn reset_model_settings(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    println!("[Settings] reset_model_settings called for: {}", model_name);
    let db = &state.db;

    // Delete current settings to fall back to defaults
    db.delete_model_settings(&model_name).map_err(|e| {
        println!("[Settings] Error resetting model settings: {}", e);
        e.to_string()
    })?;

    println!("[Settings] Model settings reset to defaults");
    Ok(())
}

#[tauri::command]
pub async fn get_inference_profiles(
) -> Result<Vec<crate::core::InferenceProfileDef>, String> {
    Ok(crate::core::inference_profile_definitions())
}

#[tauri::command]
pub async fn get_model_inference_stats(
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::ModelUsageStats>, String> {
    let mut stats = state
        .db
        .get_model_usage_stats()
        .map_err(|e| e.to_string())?;

    // Resolve is_installed against the models directory (handles renamed/deleted files)
    let models_dir = state.models_dir.lock().await.clone();
    let installed: std::collections::HashSet<String> =
        crate::core::discover_local_models(&models_dir)
            .into_iter()
            .map(|m| m.name)
            .collect();
    for s in &mut stats {
        s.is_installed = installed.contains(&s.model_name);
    }

    Ok(stats)
}

#[tauri::command]
pub async fn apply_model_settings(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    println!("[Settings] apply_model_settings called for: {}", model_name);

    let db = &state.db;
    let current_settings = db.get_model_settings(&model_name).map_err(|e| {
        println!("[Settings] Error getting model settings for apply: {}", e);
        e.to_string()
    })?;

    if let Some(settings) = current_settings {
        println!(
            "[Settings] Applying custom settings: temp={}, context={}",
            settings.temperature, settings.context_size
        );

        // Only hot-apply to the engine when this is the LOADED model.
        // Editing another model's settings used to mutate the running
        // client's params/context (and could trigger a pointless
        // llama-server respawn); those settings are picked up from the
        // DB on the next model switch anyway.
        let loaded = state.current_model.lock().await.clone();
        let same_model = loaded.eq_ignore_ascii_case(&model_name)
            || std::path::Path::new(&loaded)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(&model_name))
                .unwrap_or(false);
        if !same_model {
            println!(
                "[Settings] '{}' is not the loaded model ('{}') - settings saved, apply skipped",
                model_name, loaded
            );
            return Ok(false);
        }

        let resolved_ctx = if settings.context_size > 0 {
            settings.context_size as usize
        } else {
            // context_size = 0: inherit the global default context
            // (0 = Auto: the fit engine picks the largest window that fits)
            db.get_user_settings()
                .ok()
                .map(|s| s.default_context_size.max(0) as usize)
                .unwrap_or(0)
        };

        // API engine: sampling params apply in place; context length and
        // server reload are provider-managed, so there is nothing to reload.
        if state.is_api_engine().await {
            let mut engine = state.engine_guard().await;
            engine.params_mut().apply_model_settings(&settings);
            drop(engine);
            let mut params = state.current_params.lock().await;
            params.apply_model_settings(&settings);
            drop(params);
            println!("[Settings] Applied settings to API engine (no reload)");
            return Ok(false);
        }

        let requires_reload = {
            let mut llama = state.llama.lock().await;
            llama
                .update_runtime_settings(&settings, Some(resolved_ctx))
                .await
                .map_err(|e| {
                    println!("[Settings] Error applying runtime settings: {}", e);
                    e.to_string()
                })?
        };
        {
            let mut config = state.current_config.lock().await;
            config.context_length = resolved_ctx;
            drop(config);
        }

        let mut params = state.current_params.lock().await;
        params.apply_model_settings(&settings);
        drop(params);

        println!(
            "[Settings] Settings applied, reload required: {}",
            requires_reload
        );
        Ok(requires_reload)
    } else {
        // No custom settings, use defaults
        println!("[Settings] No custom settings, using defaults");
        Ok(false)
    }
}

/// Model-picker "Vision" toggle: persisted in user_settings and applied
/// to the live client. When the loaded model actually has an mmproj
/// candidate and the server is running, llama-server is restarted right
/// away so the change takes effect immediately (attach or detach
/// --mmproj) instead of waiting for the next model switch.
#[tauri::command]
pub async fn set_vision_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut settings) = state.db.get_user_settings() {
        settings.vision_enabled = enabled;
        let _ = state.db.update_user_settings(&settings);
    }

    // Apply to whichever engine is live: ApiClient.vision_enabled gates
    // screen tools and multimodal request building the same way.
    let api_active = {
        let mut engine = state.engine_guard().await;
        engine.set_vision_enabled(enabled);
        engine.kind() == crate::providers::EngineKind::Api
    };
    if api_active {
        println!("[Settings] vision_enabled = {} (API engine)", enabled);
        return Ok(());
    }

    let mut llama = state.llama.lock().await;
    llama.vision_enabled = enabled;

    // Only restart when an external mmproj exists for the loaded model:
    // without one the toggle changes nothing at spawn, and models with an
    // embedded projector cannot lose vision anyway.
    let has_mmproj = crate::vision::mmproj::select_mmproj(
        llama.current_model_path(),
        None,
    )
    .is_some();
    // Schedule whenever an mmproj exists — even while the server is
    // still loading or fully stopped. The background task waits on
    // server_start_lock, so it always sees a stable state: a finished
    // spawn gets its /props vision compared against the flag and
    // restarted once if they disagree; a dead/absent server needs no
    // restart (the next lazy spawn already picks up the flag).
    if has_mmproj {
        println!(
            "[Settings] vision_enabled = {} - scheduling llama-server vision sync",
            enabled
        );
        // Reloading a multi-GB model takes minutes — do NOT make the UI
        // wait. The toggle is persisted + applied to the client flag
        // immediately; the server restart runs in the background and any
        // send that arrives meanwhile simply waits on the server spawn.
        let llama_arc = state.llama.clone();
        drop(llama);
        tauri::async_runtime::spawn(async move {
            let llama = llama_arc.lock().await;
            // Serialize with in-flight spawns/switches: server_start_lock
            // is held for the whole health-check → spawn → ready
            // sequence, so once we hold it the server state is stable.
            // The old code stopped the server OUTSIDE the lock — it could
            // kill a spawn that was still loading, after which every
            // waiting ensure_server_running spawned another one: the
            // repeated VRAM unload/reload the user saw.
            let _guard = llama.server_start_lock.lock().await;
            // Fast-skip when we have no spawned llama-server process — avoids
            // blocking `state.llama.lock()` on loopback HTTP /health timeouts
            // (vision sync fires multiple times on model switch).
            if llama.server_process.lock().await.is_none() {
                return;
            }
            if !llama.health_check().await.unwrap_or(false) {
                return;
            }
            // Server is up: restart only when /props modalities disagree
            // with the desired flag (re-read — a newer toggle may have
            // landed while we waited on the lock).
            let want = llama.vision_enabled;
            let server_has_vision = llama
                .get_server_capabilities()
                .await
                .ok()
                .flatten()
                .map(|c| {
                    matches!(
                        c.vision.status,
                        crate::core::CapabilityStatus::Supported
                    )
                })
                .unwrap_or(false);
            if server_has_vision == want {
                println!(
                    "[Settings] llama-server already matches vision_enabled={}",
                    want
                );
                return;
            }
            // Re-check mmproj for the model ACTUALLY loaded now — a model
            // switch may have landed while we waited.
            let has_mmproj_now = crate::vision::mmproj::select_mmproj(
                llama.current_model_path(),
                None,
            )
            .is_some();
            if !has_mmproj_now {
                return;
            }
            let model_name = llama
                .current_model_path()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
            println!(
                "[Settings] vision_enabled = {} - restarting llama-server (mmproj {})",
                want,
                if want { "attach" } else { "detach" }
            );
            let _ = llama.stop_server().await;
            if let Err(e) = llama.start_server_monitored_inner(&model_name, 0, None).await {
                crate::logging::log_error_backend(&format!(
                    "[Settings] vision toggle server reload failed: {}",
                    e
                ));
            }
        });
    } else {
        println!("[Settings] vision_enabled = {}", enabled);
    }
    Ok(())
}

/// Model-picker "MTP" toggle: persisted in user_settings and applied to
/// the live client. When the loaded GGUF actually ships a NextN/MTP
/// draft head and the server is running, llama-server is restarted in
/// the background so --spec-type draft-mtp is added or removed right
/// away instead of waiting for the next model switch.
#[tauri::command]
pub async fn set_mtp_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut settings) = state.db.get_user_settings() {
        settings.mtp_enabled = enabled;
        let _ = state.db.update_user_settings(&settings);
    }

    // MTP (speculative decoding) is a llama.cpp-only feature: persist the
    // preference but skip touching any client when the API engine is live.
    if state.is_api_engine().await {
        println!("[Settings] mtp_enabled = {} (API engine - ignored)", enabled);
        return Ok(());
    }

    let mut llama = state.llama.lock().await;
    llama.mtp_enabled = enabled;

    // Only restart when the loaded model can actually use MTP: for
    // models without a NextN head the toggle changes nothing at spawn.
    let has_nextn = crate::models::gguf_meta::read_nextn_predict_layers(
        llama.current_model_path(),
    )
    .unwrap_or(0)
        > 0;
    let running = llama.health_check().await.unwrap_or(false);
    if has_nextn && running {
        let model_name = llama
            .current_model_path()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        println!(
            "[Settings] mtp_enabled = {} - restarting llama-server in background (mtp {})",
            enabled,
            if enabled { "on" } else { "off" }
        );
        // Reloading a multi-GB model takes minutes — do NOT make the UI
        // wait. The toggle is persisted + applied to the client flag
        // immediately; the server restart runs in the background and any
        // send that arrives meanwhile simply waits on the server spawn.
        let llama_arc = state.llama.clone();
        drop(llama);
        tauri::async_runtime::spawn(async move {
            let llama = llama_arc.lock().await;
            // Serialize with in-flight spawns/switches: server_start_lock
            // is held for the whole health-check → stop → spawn sequence,
            // so the state compared below is stable (same pattern as the
            // vision sync above — the old code stopped the server outside
            // the lock and could kill a spawn still loading).
            let _guard = llama.server_start_lock.lock().await;
            // Fast-skip when we have no spawned llama-server process — avoids
            // blocking `state.llama.lock()` on loopback HTTP /health timeouts
            // (vision sync fires multiple times on model switch).
            if llama.server_process.lock().await.is_none() {
                return;
            }
            if !llama.health_check().await.unwrap_or(false) {
                return;
            }
            // Coalesce rapid toggles: re-read the desired state and the
            // model ACTUALLY loaded now — a newer toggle may have landed
            // while we waited, and the server may already match it. Without
            // this, three quick toggles queued three full model reloads.
            let want_spec = llama.mtp_enabled
                && (crate::models::draft::select_draft(llama.current_model_path())
                    .is_some()
                    || crate::models::gguf_meta::read_nextn_predict_layers(
                        llama.current_model_path(),
                    )
                    .unwrap_or(0)
                        > 0);
            let server_has_spec = llama
                .get_model_info()
                .await
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| {
                    j.pointer("/default_generation_settings/params/speculative.types")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.is_empty() && s != "none")
                })
                .unwrap_or(false);
            if server_has_spec == want_spec {
                println!(
                    "[Settings] llama-server already matches mtp spec decoding={}",
                    want_spec
                );
                return;
            }
            let _ = llama.stop_server().await;
            if let Err(e) = llama.start_server_monitored_inner(&model_name, 0, None).await {
                crate::logging::log_error_backend(&format!(
                    "[Settings] mtp toggle server reload failed: {}",
                    e
                ));
            }
        });
    } else {
        println!("[Settings] mtp_enabled = {}", enabled);
    }
    Ok(())
}
