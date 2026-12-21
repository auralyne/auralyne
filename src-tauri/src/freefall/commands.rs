//! Tauri commands for Auralyne Free Fall.

use anyhow::{bail, Result};
use tauri::{AppHandle, State};

use crate::core::AppState;
use crate::freefall::agent;
use crate::freefall::overlay;
use crate::freefall::provision;
use crate::freefall::state::{FreefallManager, Phase, Status};

/// Current state for the overlay + marketplace card + main UI button.
#[tauri::command]
pub fn freefall_status() -> Status {
    FreefallManager::global().status()
}

/// One-shot provisioning check used by the Marketplace "check deps" button.
#[tauri::command]
pub async fn freefall_check_runtime() -> Result<Status, String> {
    if !provision::is_installed_sync() {
        return Err("not_installed".into());
    }
    let mgr = FreefallManager::global();
    mgr.set_phase(Phase::Provisioning, "Checking the Free Fall runtime…");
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

/// Start a Free Fall session. `task` is optional — when empty the overlay
/// stays on its consent/task screen and the session only begins after the
/// user submits the task from the overlay (`freefall_submit_task`).
#[tauri::command]
pub async fn freefall_start(
    app: AppHandle,
    state: State<'_, AppState>,
    task: Option<String>,
) -> Result<(), String> {
    let mgr = FreefallManager::global();
    mgr.bind_app(&app);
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
#[tauri::command]
pub fn freefall_confirm(approved: bool) -> Result<bool, String> {
    Ok(FreefallManager::global().answer_confirm(approved))
}

/// Reopen the overlay for a running session (it may have been closed).
#[tauri::command]
pub fn freefall_open_overlay(app: AppHandle) -> Result<(), String> {
    overlay::ensure(&app).map_err(|e| e.to_string())
}

/// Hide the overlay without stopping the session.
#[tauri::command]
pub fn freefall_hide_overlay(app: AppHandle) -> Result<(), String> {
    overlay::hide(&app);
    Ok(())
}

/// Marketplace uninstall hook: stop any live session, then remove the
/// extension directory. Called by the catalog "extension" kind.
pub async fn uninstall_extension(id: &str) -> Result<()> {
    if id != provision::EXTENSION_ID {
        bail!("unknown extension {}", id);
    }
    let mgr = FreefallManager::global();
    if mgr.is_active() {
        mgr.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        // Give the thread a moment to release input before deleting files.
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    }
    let dir = crate::plugins::PluginManager::global()
        .root()
        .join("extensions")
        .join(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}
