//! Tauri commands for the media generation subsystem.
//!
//! Thin wrappers over `media::manager::MediaManager` — all heavy work
//! happens in spawned tasks inside the manager so the UI never blocks.

use crate::core::AppState;
use crate::media::api::ApiProviderConfig;
use crate::media::manager::MediaSettings;
use serde_json::Value;
use tauri::State;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Full status snapshot: hardware, engine/model install state,
/// settings, providers, active jobs, history count.
#[tauri::command]
pub async fn media_status(state: State<'_, AppState>) -> Result<Value, String> {
    Ok(state.media.status().await)
}

/// Recent generations (newest first) for the history UI.
#[tauri::command]
pub async fn media_history(state: State<'_, AppState>) -> Result<Value, String> {
    Ok(serde_json::to_value(state.media.history_public()).map_err(err)?)
}

/// Cancel a queued/running/waiting media job.
#[tauri::command]
pub async fn media_cancel_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    state.media.cancel_job(&job_id).await.map_err(|e| e.user_message)
}

/// User decision on an install proposal (`media_install_required` event).
#[tauri::command]
pub async fn media_decide_install(
    state: State<'_, AppState>,
    job_id: String,
    approve: bool,
) -> Result<(), String> {
    state
        .media
        .decide_install(&job_id, approve)
        .await
        .map_err(|e| e.user_message)
}

/// Uninstall a catalog media model (deletes its payload files, clears
/// any settings pin). Shared encoder/VAE files used by other catalog
/// models are preserved.
#[tauri::command]
pub async fn media_uninstall_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    state
        .media
        .uninstall_model(&model_id)
        .await
        .map_err(|e| e.user_message)
}

/// Read media settings (provider mode, preferred model, idle unload…).
#[tauri::command]
pub async fn media_get_settings(state: State<'_, AppState>) -> Result<MediaSettings, String> {
    Ok(state.media.settings())
}

#[tauri::command]
pub async fn media_set_settings(
    state: State<'_, AppState>,
    settings: MediaSettings,
) -> Result<(), String> {
    state.media.save_settings(&settings).map_err(|e| e.user_message)
}

// ---------------- external API providers ----------------

#[tauri::command]
pub async fn media_provider_list(state: State<'_, AppState>) -> Result<Value, String> {
    Ok(serde_json::to_value(state.media.providers().public_list()).map_err(err)?)
}

#[tauri::command]
pub async fn media_provider_save(
    state: State<'_, AppState>,
    mut provider: ApiProviderConfig,
) -> Result<(), String> {
    let store = state.media.providers();
    let mut all = store.load();
    if let Some(existing) = all.iter_mut().find(|p| p.id == provider.id) {
        // Keep the sealed key unless the caller explicitly replaced it.
        if provider.api_key_sealed.is_empty() {
            provider.api_key_sealed = existing.api_key_sealed.clone();
        }
        *existing = provider;
    } else {
        all.push(provider);
    }
    store.save(&all).map_err(|e| e.user_message)
}

#[tauri::command]
pub async fn media_provider_delete(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    let store = state.media.providers();
    let mut all = store.load();
    all.retain(|p| p.id != provider_id);
    store.save(&all).map_err(|e| e.user_message)
}

#[tauri::command]
pub async fn media_provider_set_key(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<(), String> {
    state
        .media
        .providers()
        .set_api_key(&provider_id, &api_key)
        .map_err(|e| e.user_message)
}

/// Data-URL for a generated media file (image or video) so the chat can
/// render it inline. Videos are served the same way — generated clips
/// are a few MB; the cap protects against pathological files.
#[tauri::command]
pub async fn media_file_data_url(file_path: String) -> Result<String, String> {
    let path = std::path::Path::new(&file_path);
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => return Err("unsupported media type".to_string()),
    };
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 200 * 1024 * 1024 {
        return Err("media unreadable or too large".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

/// Open a generated media file with the OS default application
/// (image viewer / video player) — distinct from media_reveal_file
/// which only selects it in the file manager.
#[tauri::command]
pub async fn media_open_file(file_path: String) -> Result<(), String> {
    let path = std::path::PathBuf::from(&file_path);
    if !path.is_file() {
        return Err("file not found".to_string());
    }
    #[cfg(windows)]
    {
        // `start` resolves the file association (Photos, Movies…).
        std::process::Command::new("cmd")
            .args(["/c", "start", "", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Reveal a generated file in the OS file manager.
#[tauri::command]
pub async fn media_reveal_file(file_path: String) -> Result<(), String> {
    let path = std::path::PathBuf::from(&file_path);
    if !path.is_file() {
        return Err("file not found".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = path.parent() {
            std::process::Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Probe a provider with a tiny request; returns a human summary.
#[tauri::command]
pub async fn media_provider_test(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<String, String> {
    let store = state.media.providers();
    let provider = store
        .load()
        .into_iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| "unknown provider".to_string())?;
    crate::media::api::test_provider(&provider)
        .await
        .map_err(|e| e.user_message)
}
