// GPU Manager commands — Tauri handlers. The frontend never touches
// hardware directly; everything is resolved here in the backend.
use crate::gpu::allocation::{self, ModelEstimate};
use crate::gpu::types::{
    CurrentAllocation, GpuDevice, GpuPlacement, GpuProfile, GpuStatsSnapshot, ModelGpuConfig,
    PlacementReport,
};
use crate::core::AppState;
use tauri::State;

/// Detect all GPUs with merged DXGI + vendor + llama.cpp runtime info.
#[tauri::command]
pub async fn gpu_list_devices(state: State<'_, AppState>) -> Result<Vec<GpuDevice>, String> {
    let llama_dir = state.llama_path.lock().await.clone();
    Ok(crate::gpu::detection::detect_devices(Some(&llama_dir)))
}

/// One-shot dynamic stats (VRAM/util/temp). The frontend normally receives
/// `gpu-stats` events instead of polling this.
#[tauri::command]
pub async fn gpu_get_stats() -> Result<GpuStatsSnapshot, String> {
    Ok(crate::gpu::monitor::collect_snapshot())
}

/// Raw llama.cpp device list (--list-devices), for diagnostics.
#[tauri::command]
pub async fn gpu_runtime_devices(state: State<'_, AppState>) -> Result<Vec<crate::gpu::LlamaDevice>, String> {
    let llama_dir = state.llama_path.lock().await.clone();
    Ok(crate::gpu::compatibility::probe_llama_devices(&llama_dir))
}

/// Resolve the model file + build a memory estimate for validation.
async fn model_estimate_for(
    state: &AppState,
    model_name: &str,
) -> Result<(std::path::PathBuf, ModelEstimate), String> {
    let models_dir = state.model_downloader.dir().await;
    let Some(model_path) = crate::core::resolve_model_file(&models_dir, model_name) else {
        return Err(format!("Model file not found: {}", model_name));
    };
    // ctx + KV types from the model's saved settings when available
    let (ctx, ck, cv) = state
        .db
        .get_model_settings(model_name)
        .ok()
        .flatten()
        .map(|s| {
            let ctx = if s.context_size > 0 {
                s.context_size as usize
            } else {
                state
                    .db
                    .get_user_settings()
                    .ok()
                    .map(|u| u.default_context_size.max(0) as usize)
                    // Auto (0): estimate against the auto ceiling so the
                    // placement check covers the largest possible window.
                    .map(|c| if c == 0 { crate::gpu::fit::MAX_FIT_CTX } else { c })
                    .unwrap_or(crate::gpu::fit::MAX_FIT_CTX)
            };
            (ctx, s.cache_type_k, s.cache_type_v)
        })
        .unwrap_or_else(|| {
            let ctx = state
                .db
                .get_user_settings()
                .ok()
                .map(|u| u.default_context_size.max(0) as usize)
                .map(|c| if c == 0 { crate::gpu::fit::MAX_FIT_CTX } else { c })
                .unwrap_or(crate::gpu::fit::MAX_FIT_CTX);
            (ctx, "q8_0".to_string(), "q8_0".to_string())
        });
    let estimate = allocation::estimate_model(&model_path, ctx, &ck, &cv);
    Ok((model_path, estimate))
}

/// Validate a placement against current hardware (+ optional model estimate).
#[tauri::command]
pub async fn gpu_validate_placement(
    placement: GpuPlacement,
    model_name: Option<String>,
    state: State<'_, AppState>,
) -> Result<PlacementReport, String> {
    let llama_dir = state.llama_path.lock().await.clone();
    let devices = crate::gpu::detection::detect_devices(Some(&llama_dir));

    let estimate = match &model_name {
        Some(name) => Some(model_estimate_for(&state, name).await?.1),
        None => None,
    };

    Ok(allocation::validate(&placement, &devices, estimate))
}

/// Automatic placement suggestion for a model.
#[tauri::command]
pub async fn gpu_auto_place(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<GpuPlacement, String> {
    let llama_dir = state.llama_path.lock().await.clone();
    let devices = crate::gpu::detection::detect_devices(Some(&llama_dir));
    let (_, estimate) = model_estimate_for(&state, &model_name).await?;
    Ok(allocation::auto_place(&estimate, &devices))
}

/// Read the persisted placement for a model.
#[tauri::command]
pub async fn gpu_get_model_placement(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<Option<ModelGpuConfig>, String> {
    state
        .db
        .get_model_gpu_placement(&model_name)
        .map_err(|e| e.to_string())
}

/// Persist a placement for a model. When the model is currently loaded and
/// the server is running, the new placement is applied immediately
/// (llama-server restart); otherwise it applies on next load.
#[tauri::command]
pub async fn gpu_set_model_placement(
    model_name: String,
    placement: GpuPlacement,
    profile_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .set_model_gpu_placement(&model_name, &placement, profile_id.as_deref())
        .map_err(|e| e.to_string())?;

    // Hot-apply when this is the loaded model.
    let current = state.current_model.lock().await.clone();
    if current == model_name {
        let mut llama = state.llama.lock().await;
        llama.set_gpu_placement(Some(placement));
        let running = llama.health_check().await.unwrap_or(false);
        if running {
            let _ = llama.stop_server().await;
            if let Err(e) = llama.start_server_monitored(&model_name).await {
                return Err(format!("Placement saved but server reload failed: {}", e));
            }
        }
    }
    Ok(())
}

/// Remove a model's custom placement (back to Auto defaults).
#[tauri::command]
pub async fn gpu_delete_model_placement(
    model_name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .delete_model_gpu_placement(&model_name)
        .map_err(|e| e.to_string())?;
    let current = state.current_model.lock().await.clone();
    if current == model_name {
        let mut llama = state.llama.lock().await;
        llama.set_gpu_placement(None);
    }
    Ok(())
}

// ---------- profiles ----------

#[tauri::command]
pub async fn gpu_list_profiles(state: State<'_, AppState>) -> Result<Vec<GpuProfile>, String> {
    state.db.list_gpu_profiles().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn gpu_save_profile(
    profile: GpuProfile,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.save_gpu_profile(&profile).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn gpu_delete_profile(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_gpu_profile(&id).map_err(|e| e.to_string())
}

/// Apply a saved profile's placement to a model (convenience wrapper).
#[tauri::command]
pub async fn gpu_apply_profile_to_model(
    model_name: String,
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let profile = state
        .db
        .get_gpu_profile(&profile_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Profile not found: {}", profile_id))?;
    state
        .db
        .set_model_gpu_placement(&model_name, &profile.placement, Some(&profile.id))
        .map_err(|e| e.to_string())?;

    let current = state.current_model.lock().await.clone();
    if current == model_name {
        let mut llama = state.llama.lock().await;
        llama.set_gpu_placement(Some(profile.placement));
        let running = llama.health_check().await.unwrap_or(false);
        if running {
            let _ = llama.stop_server().await;
            if let Err(e) = llama.start_server_monitored(&model_name).await {
                return Err(format!("Profile applied but server reload failed: {}", e));
            }
        }
    }
    Ok(())
}

/// Allocation view for the currently loaded model.
#[tauri::command]
pub async fn gpu_get_current_allocation(
    state: State<'_, AppState>,
) -> Result<CurrentAllocation, String> {
    let model_name = state.current_model.lock().await.clone();
    let placement = state
        .db
        .get_model_gpu_placement(&model_name)
        .ok()
        .flatten()
        .map(|c| c.placement);

    let llama = state.llama.lock().await;
    let stats = llama.runtime_stats.lock().await.clone();
    let server_running = llama.health_check().await.unwrap_or(false);
    let runtime_backend = if stats.gpu_backend.is_some() || stats.cpu_backend_detected {
        Some(stats.resolved_backend())
    } else {
        None
    };
    let runtime_devices = stats.device_name.iter().cloned().collect();

    Ok(CurrentAllocation {
        model_name,
        placement,
        runtime_backend,
        runtime_devices,
        offloaded_layers: stats.offloaded_layers,
        total_layers: stats.total_layers,
        server_running,
    })
}
