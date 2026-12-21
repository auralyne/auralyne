// System commands - Tauri command handlers for system operations
use crate::core::AppState;
use tauri::State;

/// Host OS family ("windows" | "macos" | "linux"). Used by the frontend to
/// gate platform-specific UI (e.g. the Free Fall nav entry is Windows-only).
#[tauri::command]
pub fn os_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "linux"
    }
    #[cfg(not(any(windows, target_os = "macos", unix)))]
    {
        "unknown"
    }
}

/// OS light/dark mode. Windows reads the personalization registry
/// (WebView2's `prefers-color-scheme` does not always track the app-mode
/// toggle). Other platforms return "" so the frontend keeps its
/// `prefers-color-scheme` media-query guess — GTK/Qt webviews do track
/// the OS theme there.
#[tauri::command]
pub fn os_theme() -> String {
    #[cfg(target_os = "windows")]
    {
        for value in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
            let mut cmd = std::process::Command::new("reg");
            cmd.args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                value,
            ]);
            crate::core::shell::no_console(&mut cmd);
            if let Ok(out) = cmd.output() {
                let s = String::from_utf8_lossy(&out.stdout);
                if s.contains("0x1") {
                    return "light".to_string();
                }
                if s.contains("0x0") {
                    return "dark".to_string();
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        String::new()
    }
    #[cfg(target_os = "windows")]
    {
        "dark".to_string()
    }
}

/// OS display language as a BCP-47 tag (e.g. "fr-FR", "zh-CN"), read from
/// the Windows international settings. The frontend maps it to a
/// supported UI locale; navigator.language is the fallback.
#[tauri::command]
pub fn os_lang() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("reg");
        cmd.args([
            "query",
            r"HKCU\Control Panel\International",
            "/v",
            "LocaleName",
        ]);
        crate::core::shell::no_console(&mut cmd);
        if let Ok(out) = cmd.output() {
            let s = String::from_utf8_lossy(&out.stdout);
            // reg output: "    LocaleName    REG_SZ    fr-FR"
            if let Some(pos) = s.rfind("REG_SZ") {
                let tag = s[pos + 6..].trim();
                if !tag.is_empty() {
                    return tag.to_string();
                }
            }
        }
    }
    String::new()
}

/// Maximize/restore toggle for the custom title-bar button. The JS-side
/// `isMaximized` is not covered by the v1 window allowlist, so the state
/// check happens here where it is unrestricted.
#[tauri::command]
pub async fn toggle_maximize(window: tauri::Window) -> Result<(), String> {
    if window.is_maximized().map_err(|e| e.to_string())? {
        window.unmaximize().map_err(|e| e.to_string())
    } else {
        window.maximize().map_err(|e| e.to_string())
    }
}

/// Minimize the main window — custom title-bar button. Routed through a
/// Rust command because the JS window plugin surface is unreliable here.
#[tauri::command]
pub async fn window_minimize(window: tauri::Window) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

/// Close the main window — custom title-bar button.
#[tauri::command]
pub async fn window_close(window: tauri::Window) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_system_info(
    _state: State<'_, AppState>,
) -> Result<crate::core::SystemInfo, String> {
    let hardware = crate::system::hardware::detect_hardware();

    Ok(crate::core::SystemInfo {
        cpu: hardware.cpu_name,
        gpu: hardware
            .gpus
            .iter()
            .map(|g| g.name.clone())
            .collect::<Vec<_>>()
            .join(", "),
        ram_gb: hardware.total_ram_bytes / (1024 * 1024 * 1024),
        os: hardware.os,
        compatible_models: vec![], // Simplified for now
    })
}

#[tauri::command]
pub async fn get_system_profile(state: State<'_, AppState>) -> Result<String, String> {
    let config = state.current_config.lock().await;
    Ok(config.name.clone())
}

/// Metadata for a filesystem path. Used by drag & drop: the OS drop events
/// only deliver raw path strings, so the UI needs this to tell files from
/// directories and to fill the attachment tray (name, size, extension).
#[tauri::command]
pub async fn path_metadata(path: String) -> Result<serde_json::Value, String> {
    let p = std::path::Path::new(&path);
    let md = std::fs::metadata(p).map_err(|e| format!("Cannot access path: {}", e))?;
    Ok(serde_json::json!({
        "path": path,
        "is_dir": md.is_dir(),
        "is_file": md.is_file(),
        "size": md.len(),
        "name": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "extension": p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase(),
    }))
}

/// Full hardware report: DXGI GPUs + memory budgets + system RAM +
/// llama.cpp session stats parsed from server logs.
/// Cheap enough to be polled periodically by the frontend for dynamic stats.
#[tauri::command]
pub async fn get_hardware_report(
    state: State<'_, AppState>,
) -> Result<crate::system::HardwareReport, String> {
    let llama = state.llama.lock().await;
    let stats = llama.runtime_stats.lock().await.clone();
    // A default (untouched) session means the server never started
    let stats = if stats.server_pid.is_none()
        && stats.gpu_backend.is_none()
        && stats.offloaded_layers.is_none()
        && stats.allocations.is_empty()
    {
        None
    } else {
        Some(stats)
    };
    drop(llama);

    Ok(crate::system::collect_hardware_report(stats))
}
