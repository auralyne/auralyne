//! Tauri commands for Auralyne Flow.
//!
//! The agent stack (agent/provision/overlay/state/history) is Windows-only.
//! On other platforms this module still registers the same command names as
//! stubs that return a clear "requires Windows" error, so the frontend never
//! hits an unknown-command failure.

#[cfg(windows)]
use anyhow::Result;
#[cfg(not(windows))]
use anyhow::Result;
use tauri::{AppHandle, State};

use crate::core::AppState;
#[cfg(windows)]
use crate::freefall::agent;
#[cfg(windows)]
use crate::freefall::overlay;
#[cfg(windows)]
use crate::freefall::provision;
#[cfg(windows)]
use crate::freefall::state::{FreefallManager, Phase, Status};

/// Current state for the overlay + marketplace card + main UI button.
/// Async on purpose: status() touches the filesystem and must never run
/// on the main thread.
#[cfg(windows)]
#[tauri::command]
pub async fn freefall_status(state: State<'_, AppState>) -> Result<Status, String> {
    let mut st = FreefallManager::global().status();
    // While idle, report the live vision verdict of the selected model so
    // the compose screen warns instantly — file-based detection, no
    // server wait. During a session the stored label describes the model
    // actually running, so it is left untouched.
    if st.phase == Phase::Idle {
        if let Some((label, vision_ok)) =
            provision::selected_model_vision(state.inner()).await
        {
            st.model_label = label;
            st.vision_ok = vision_ok;
        }
    }
    Ok(st)
}

/// One-shot provisioning check used by the Marketplace "check deps" button.
#[cfg(windows)]
#[tauri::command]
pub async fn freefall_check_runtime() -> Result<Status, String> {
    if !provision::is_installed_sync() {
        return Err("not_installed".into());
    }
    let mgr = FreefallManager::global();
    mgr.set_phase(Phase::Provisioning, "Checking the Auralyne Flow runtime…");
    let res = provision::ensure_provisioned(|msg| {
        mgr.set_phase(Phase::Provisioning, msg);
    })
    .await;
    match res {
        Ok(()) => {
            mgr.set_phase(Phase::Idle, "Ready");
            Ok(mgr.status())
        }
        Err(e) => {
            mgr.set_phase(Phase::Idle, "");
            Err(e.to_string())
        }
    }
}

/// Start a Auralyne Flow session. `task` is optional — when empty the overlay
/// stays on its consent/task screen and the session only begins after the
/// user submits the task from the overlay (`freefall_submit_task`).
/// `conversation_id` binds the session to an existing chat (Flow launched
/// from it): the recap lands there instead of a new conversation, and
/// `context` carries the recent messages to the brain as reference.
#[cfg(windows)]
#[tauri::command]
pub async fn freefall_start(
    app: AppHandle,
    state: State<'_, AppState>,
    task: Option<String>,
    conversation_id: Option<i64>,
    context: Option<String>,
) -> Result<(), String> {
    let mgr = FreefallManager::global();
    mgr.bind_app(&app);
    // Stash the binding for the compose -> submit path too: an empty task
    // only opens the overlay, the real start happens in submit_task.
    mgr.set_pending(conversation_id, context);
    let text = task.unwrap_or_default().trim().to_string();
    // An empty task still opens the overlay in "compose" mode — the real
    // task arrives via freefall_submit_task once the user confirms.
    if text.is_empty() {
        return overlay::show(&app).map_err(|e| e.to_string());
    }
    agent::start_session(app, state.inner(), text)
        .await
        .map_err(|e| e.to_string())
}

/// Submit the task typed in the overlay (consent screen → task input).
#[cfg(windows)]
#[tauri::command]
pub async fn freefall_submit_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task: String,
) -> Result<(), String> {
    let text = task.trim().to_string();
    if text.is_empty() {
        return Err("empty task".into());
    }
    agent::start_session(app, state.inner(), text)
        .await
        .map_err(|e| e.to_string())
}

/// Permanent STOP: kills the session, releases held input, hides the
/// overlay, restores the main window, writes history. Never resumes.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_stop(_app: AppHandle) -> Result<(), String> {
    let mgr = FreefallManager::global();
    if !mgr.is_active() {
        return Ok(());
    }
    mgr.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    mgr.set_phase(Phase::Stopping, "Stopping…");
    mgr.record("stop", serde_json::json!({ "reason": "user" }));
    // The session thread does the actual teardown; nudge it awake.
    mgr.answer_confirm(false);
    Ok(())
}

/// Answer a pending sensitive-action confirmation from the overlay.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_confirm(approved: bool) -> Result<bool, String> {
    Ok(FreefallManager::global().answer_confirm(approved))
}

/// Reopen the overlay for a running session (it may have been closed).
#[cfg(windows)]
#[tauri::command]
pub fn freefall_open_overlay(app: AppHandle) -> Result<(), String> {
    overlay::ensure(&app).map_err(|e| e.to_string())
}

/// Hide the overlay without stopping the session.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_hide_overlay(app: AppHandle) -> Result<(), String> {
    overlay::hide(&app);
    Ok(())
}

/// Expand a compacted (waiting) overlay — the slim bar's click target.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_expand_overlay(app: AppHandle) -> Result<(), String> {
    overlay::expand(&app);
    Ok(())
}

/// Resize the overlay height (compose input autogrow). Width untouched.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_overlay_resize(app: AppHandle, height: f64) -> Result<(), String> {
    overlay::resize_height(&app, height);
    Ok(())
}

/// Send a follow-up instruction to the live session: the brain stops any
/// running task and starts this one (input.text.append). Works both while
/// a task runs and after it finished — the session stays alive for chat.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_send_text(text: String) -> Result<bool, String> {
    let t = text.trim().to_string();
    if t.is_empty() {
        return Err("empty message".into());
    }
    if FreefallManager::global().send_user_text(t) {
        Ok(true)
    } else {
        Err("no active Auralyne Flow session".into())
    }
}

/// Session tunables from `freefall-settings.json` (screenshot cadence,
/// frame quality, idle timeout) — read by the Settings "Auralyne Flow"
/// section and written back on change; the next session picks them up.
#[cfg(windows)]
#[tauri::command]
pub fn freefall_settings_get() -> Result<serde_json::Value, String> {
    let s = agent::load_settings_pub();
    Ok(serde_json::json!({
        "screenshot_every_actions": s.screenshot_every_actions,
        "jpeg_quality": s.jpeg_quality,
        "idle_timeout_minutes": s.idle_timeout.as_secs() / 60,
        "auto_continue": s.auto_continue,
        "continue_prompts": s.continue_prompts,
    }))
}

#[cfg(windows)]
#[tauri::command]
pub fn freefall_settings_set(
    screenshot_every_actions: Option<u32>,
    jpeg_quality: Option<serde_json::Value>,
    auto_continue: Option<bool>,
    continue_prompts: Option<bool>,
) -> Result<serde_json::Value, String> {
    agent::save_settings_pub(screenshot_every_actions, jpeg_quality, auto_continue, continue_prompts)
        .map_err(|e| e.to_string())?;
    freefall_settings_get()
}

/// Marketplace uninstall hook: stop any live session, then remove the
/// extension directory. Called by the catalog "extension" kind. Runs on
/// every platform — off-Windows there is no live session to stop, but the
/// payload directory is still removed.
pub async fn uninstall_extension(id: &str) -> Result<()> {
    #[cfg(windows)]
    {
        if id != provision::EXTENSION_ID {
            anyhow::bail!("unknown extension {}", id);
        }
        let mgr = FreefallManager::global();
        if mgr.is_active() {
            mgr.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            // Give the thread a moment to release input before deleting files.
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        }
    }
    let dir = crate::plugins::PluginManager::global()
        .root()
        .join("extensions")
        .join(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    // Remember the user's choice: the bundled first-launch installer must
    // not silently bring Auralyne Flow back on the next start.
    #[cfg(windows)]
    if id == provision::EXTENSION_ID {
        let marker = crate::plugins::PluginManager::global()
            .root()
            .join(".auralyne-flow-removed");
        let _ = std::fs::write(marker, b"removed");
    }
    Ok(())
}

// ------------------------------------------------------------------
// Non-Windows stubs
// ------------------------------------------------------------------
// Auralyne Flow's agent stack only exists on Windows. Keeping these command
// names registered off-Windows lets the UI surface a clear error instead
// of an "unknown command" invoke failure.

#[cfg(not(windows))]
fn unsupported_error() -> String {
    "Auralyne Flow requires Windows".to_string()
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn freefall_status() -> serde_json::Value {
    serde_json::json!({
        "installed": false,
        "provisioned": false,
        "phase": "idle",
        "phase_detail": unsupported_error(),
        "task_title": "",
        "task_state": "",
        "label": "",
        "label_detail": "",
        "current_action": "",
        "last_say": "",
        "last_error": "",
        "resume_in": 0,
        "model_label": "",
        "vision_ok": false,
        "external_provider": false,
        "events_count": 0,
    })
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn freefall_check_runtime() -> Result<serde_json::Value, String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn freefall_start(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _task: Option<String>,
    _conversation_id: Option<i64>,
    _context: Option<String>,
) -> Result<(), String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn freefall_submit_task(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _task: String,
) -> Result<(), String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_stop(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_confirm(_approved: bool) -> Result<bool, String> {
    Ok(false)
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_open_overlay(_app: AppHandle) -> Result<(), String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_hide_overlay(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_expand_overlay(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_overlay_resize(_app: AppHandle, _height: f64) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_send_text(_text: String) -> Result<bool, String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_settings_get() -> Result<serde_json::Value, String> {
    Err(unsupported_error())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn freefall_settings_set(
    _screenshot_every_actions: Option<u32>,
    _jpeg_quality: Option<serde_json::Value>,
    _auto_continue: Option<bool>,
    _continue_prompts: Option<bool>,
) -> Result<serde_json::Value, String> {
    Err(unsupported_error())
}
