// Tauri commands exposing runtime status to the frontend.
use super::{manager, machine, RuntimeStatusInfo};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn runtime_get_status() -> Option<RuntimeStatusInfo> {
    manager().map(|m| m.status())
}

#[tauri::command]
pub fn runtime_check_now(app: AppHandle) -> Result<(), String> {
    let m = manager().ok_or("runtime manager not initialized")?;
    m.check_for_update(app);
    Ok(())
}

#[tauri::command]
pub fn runtime_effective_path() -> Option<String> {
    manager().map(|m| m.runtime_path().display().to_string())
}

#[tauri::command]
pub fn runtime_cancel_update(app: AppHandle) -> Result<(), String> {
    let m = manager().ok_or("runtime manager not initialized")?;
    m.cancel_update(&app);
    Ok(())
}

/// Persisted machine characteristics (OS, arch, GPU inventory, backend
/// preference) recorded in data/runtime/metadata/machine.json.
#[tauri::command]
pub fn runtime_machine_info() -> Option<machine::MachineInfo> {
    manager().and_then(|m| machine::load(m.paths()))
}

/// On-demand activation of a pending runtime (first-run setup).
/// Unlike the startup path, this also repoints the session's llama_path
/// so the next model load spawns the freshly activated runtime without
/// an app restart. Only meaningful while no llama-server is running
/// (no model loaded) — file locks make a mid-session swap fail anyway.
#[tauri::command]
pub async fn runtime_activate_now(app: AppHandle) -> Result<RuntimeStatusInfo, String> {
    let m = manager().ok_or("runtime manager not initialized")?;
    let activated = super::activate::activate_pending(m.paths()).map_err(|e| e.to_string())?;
    if activated {
        // switch_model reads state.llama_path fresh on every model load,
        // so repointing it here is enough for the next load to use the
        // new runtime. Async lock: any brief reader (device probe, model
        // switch) just delays us a tick instead of failing the repoint —
        // a failed repoint left llama-server lookups on the legacy dir.
        let active = m.paths().active.clone();
        let state = app.state::<crate::core::AppState>();
        *state.llama_path.lock().await = active;
    }
    // Refresh the snapshot either way: when activation is rejected
    // (smoke test, platform/backend mismatch) the pending dir is gone
    // and meta.last_error explains why — the frontend must see that
    // instead of a stale "up to date" that silently skips the runtime.
    m.mark_activated(Some(&app));
    Ok(m.status())
}
