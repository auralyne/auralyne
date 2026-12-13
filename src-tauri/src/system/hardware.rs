// Hardware detection module
use super::gpu::{detect_gpus, match_gpu_by_name, query_gpu_memory, GpuInfo, GpuMemorySnapshot};
use super::llama_monitor::LlamaRuntimeStats;
use super::memory::{get_memory_info, process_memory_bytes, system_memory, SystemMemoryInfo};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub os: String,
    pub arch: String,
    pub cpu_name: String,
    pub cpu_threads: u32,
    pub total_ram_bytes: u64,
    pub available_ram_bytes: u64,
    pub gpus: Vec<GpuInfo>,
}

/// CPU marketing name on Linux from /proc/cpuinfo. Prefers "model
/// name" (x86), falls back to "Processor"/"Hardware" (ARM — e.g.
/// NVIDIA Grace on DGX Spark reports its part there). Returns None on
/// non-Linux (no /proc/cpuinfo) — callers only invoke it on unix.
fn linux_cpu_name() -> Option<String> {
    let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let mut hardware = None;
    let mut processor = None;
    for line in info.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("model name") {
            if let Some(rest) = v.trim_start().strip_prefix(':') {
                let s = rest.trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        } else if let Some(v) = l.strip_prefix("Hardware") {
            if let Some(rest) = v.trim_start().strip_prefix(':') {
                hardware = Some(rest.trim().to_string());
            }
        } else if let Some(v) = l.strip_prefix("Processor") {
            if let Some(rest) = v.trim_start().strip_prefix(':') {
                processor = Some(rest.trim().to_string());
            }
        }
    }
    hardware.or(processor).filter(|s| !s.is_empty())
}

pub fn detect_hardware() -> HardwareProfile {
    let (total_ram, available_ram) = get_memory_info();
    let gpus = detect_gpus();

    // Get CPU information — on macOS the env var does not exist, ask
    // sysctl for the Apple Silicon marketing name instead. On Linux
    // (incl. DGX Spark aarch64) read /proc/cpuinfo.
    let cpu_name = if std::env::consts::OS == "macos" {
        std::process::Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output().ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Apple Silicon".to_string())
    } else if cfg!(unix) {
        linux_cpu_name().unwrap_or_else(|| "Unknown CPU".to_string())
    } else {
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unknown CPU".to_string())
    };

    let cpu_threads = num_cpus::get() as u32;

    // Get OS and architecture
    let os = std::env::consts::OS.to_string();
    let arch = std::env::consts::ARCH.to_string();

    HardwareProfile {
        os,
        arch,
        cpu_name,
        cpu_threads,
        total_ram_bytes: total_ram,
        available_ram_bytes: available_ram,
        gpus,
    }
}

// --- Full hardware report (static + dynamic) ---

/// Runtime stats of the llama-server session, enriched with process memory
/// and the DXGI GPU match resolved at collection time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlamaSessionReport {
    #[serde(flatten)]
    pub stats: LlamaRuntimeStats,
    /// Backend actually used: resolved from logs (GPU backend wins over CPU)
    pub backend: String,
    /// Resident memory (RSS) of the llama-server process, in bytes
    pub process_memory_bytes: Option<u64>,
    /// Name of the DXGI GPU matched from the device name reported by llama.cpp
    pub matched_gpu_name: Option<String>,
}

/// Complete hardware snapshot: static GPU/RAM info + dynamic memory budgets
/// + llama.cpp session stats. Cheap enough to be polled by the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareReport {
    pub gpus: Vec<GpuInfo>,
    pub system_memory: Option<SystemMemoryInfo>,
    /// Per-adapter memory budgets (DXGI QueryVideoMemoryInfo)
    pub gpu_memory: Vec<GpuMemorySnapshot>,
    /// llama.cpp session stats; None when the server never started
    pub llama: Option<LlamaSessionReport>,
    /// Collected-at timestamp (unix seconds)
    pub collected_at_unix: u64,
}

/// Assemble a full report. `llama_stats` is the current session's parsed
/// runtime stats (already stored in the LlamaClient); pass None when the
/// server was never started.
pub fn collect_hardware_report(llama_stats: Option<LlamaRuntimeStats>) -> HardwareReport {
    let gpus = detect_gpus();
    let gpu_memory = query_gpu_memory();
    let system_memory = system_memory();

    let llama = llama_stats.map(|mut stats| {
        // Resolve the DXGI GPU matching the device name reported by llama.cpp
        if let Some(device_name) = stats.device_name.clone() {
            if let Some(idx) = match_gpu_by_name(&device_name, &gpus) {
                stats.matched_gpu_index = Some(idx);
                stats.gpu_match_confident = true;
            } else {
                stats.gpu_match_confident = false;
            }
        }

        let process_memory_bytes = stats.server_pid.and_then(process_memory_bytes);
        let matched_gpu_name = stats
            .matched_gpu_index
            .and_then(|idx| gpus.iter().find(|g| g.index == idx))
            .map(|g| g.name.clone());

        LlamaSessionReport {
            backend: stats.resolved_backend(),
            stats,
            process_memory_bytes,
            matched_gpu_name,
        }
    });

    HardwareReport {
        gpus,
        system_memory,
        gpu_memory,
        llama,
        collected_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    }
}
