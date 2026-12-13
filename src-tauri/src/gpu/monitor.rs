// GpuMonitoringService — periodic dynamic stats for every detected GPU.
//
// The backend owns all hardware access: the frontend receives `gpu-stats`
// Tauri events and never polls hardware itself. A device-set signature is
// tracked so hot-plug/remove transitions emit `gpu-devices-changed` and the
// UI refreshes its device list.
use crate::gpu::detection;
use crate::gpu::types::GpuStatsSnapshot;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const EVENT_STATS: &str = "gpu-stats";
const EVENT_DEVICES_CHANGED: &str = "gpu-devices-changed";
const INTERVAL: Duration = Duration::from_secs(2);

pub fn collect_snapshot() -> GpuStatsSnapshot {
    GpuStatsSnapshot {
        devices: detection::dynamic_stats(),
        system_memory: crate::system::memory::system_memory(),
        collected_at_unix_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    }
}

/// Signature of the physical device set (ids + names + total VRAM).
/// Changes when a GPU is added, removed or re-enumerated. Uses the cheap
/// DXGI/sysfs enumeration only — no vendor CLI spawns.
fn device_signature() -> u64 {
    let mut gpus = crate::system::gpu::detect_gpus();
    gpus.sort_by_key(|g| g.index);
    let mut h = DefaultHasher::new();
    for g in &gpus {
        g.index.hash(&mut h);
        g.name.hash(&mut h);
        g.dedicated_memory_bytes.hash(&mut h);
        g.is_software.hash(&mut h);
    }
    h.finish()
}

/// Spawn the background monitor. Runs until the app exits; emits:
///   - `gpu-stats`        every INTERVAL with per-GPU dynamic metrics
///   - `gpu-devices-changed` when the physical GPU set changes
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_sig = device_signature();
        let mut ticker = tokio::time::interval(INTERVAL);
        loop {
            ticker.tick().await;

            let sig = tauri::async_runtime::spawn_blocking(device_signature)
                .await
                .unwrap_or(last_sig);
            if sig != last_sig {
                last_sig = sig;
                let _ = app.emit_all(EVENT_DEVICES_CHANGED, ());
                println!("[GPU] Device set changed - notifying frontend");
            }

            let snapshot = tauri::async_runtime::spawn_blocking(collect_snapshot)
                .await
                .unwrap_or_else(|_| GpuStatsSnapshot {
                    devices: Vec::new(),
                    system_memory: None,
                    collected_at_unix_ms: 0,
                });
            let _ = app.emit_all(EVENT_STATS, snapshot);
        }
    });
}

