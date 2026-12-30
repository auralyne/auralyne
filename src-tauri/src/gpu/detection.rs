// HardwareDetectionService — enumerates physical GPUs and merges every
// source of truth available on the machine:
//   1. DXGI (Windows) / sysfs+sysctl (Linux/macOS) via system::gpu
//   2. DXGI per-adapter memory budgets via IDXGIAdapter3
//   3. Vendor telemetry (nvidia-smi) for NVIDIA GPUs
//   4. llama.cpp --list-devices for runtime/backend visibility
//
// Rule: a metric that cannot be read stays None — never guessed.
use crate::gpu::types::{GpuDevice, RuntimeSupport};
use crate::gpu::LlamaDevice;
use crate::system::gpu::{detect_gpus, match_gpu_by_name, query_gpu_memory, GpuInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Locate the llama-server binary next to a llama.cpp directory.
pub fn find_llama_server(llama_dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    [
        llama_dir.join(name),
        llama_dir.join("build").join("bin").join(name),
        llama_dir.join("build").join(name),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Parse `llama-server --list-devices` output:
///   "Available devices:\n  Vulkan0: AMD Radeon RX 9060 XT (16304 MiB, 15443 MiB free)"
pub fn parse_list_devices(output: &str) -> Vec<LlamaDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Available devices") {
            continue;
        }
        // "<Backend><N>: <description> (<total> MiB, <free> MiB free)"
        let Some((head, rest)) = line.split_once(':') else { continue };
        let name = head.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let backend = name
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect::<String>();
        let backend = if backend.is_empty() {
            "Other".to_string()
        } else {
            backend
        };
        // description is the text before the parenthesized memory info
        let desc = rest.split('(').next().unwrap_or("").trim().to_string();
        let (total, free) = parse_mib_pair(rest);
        devices.push(LlamaDevice {
            name,
            description: desc,
            backend,
            total_memory_bytes: total,
            free_memory_bytes: free,
        });
    }
    devices
}

fn parse_mib_pair(s: &str) -> (Option<u64>, Option<u64>) {
    // "(16304 MiB, 15443 MiB free)" or "(16304 MiB)"
    let mib = |part: &str| -> Option<u64> {
        part.split_whitespace()
            .next()?
            .replace(',', "")
            .parse::<u64>()
            .ok()
            .map(|v| v * 1024 * 1024)
    };
    if let Some(open) = s.find('(') {
        if let Some(close) = s[open..].find(')') {
            let inner = &s[open + 1..open + close];
            let mut it = inner.split(',');
            let total = it.next().and_then(mib);
            let free = it.next().and_then(mib);
            return (total, free);
        }
    }
    (None, None)
}

/// Run `llama-server --list-devices` and parse the result.
/// Returns an empty vec when the binary is missing or the flag is unsupported.
///
/// Cached per binary (path+size+mtime): detect_devices() runs on every
/// model spawn, and each call used to pay a full llama-server process
/// launch (~30 DLL loads on Windows) for an answer that only changes
/// when the runtime itself changes.
pub fn query_llama_devices(server_path: &Path) -> Vec<LlamaDevice> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, Vec<LlamaDevice>>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));

    let meta = std::fs::metadata(server_path).ok();
    let key = format!(
        "{}|{}|{}",
        server_path.display(),
        meta.as_ref().map(|m| m.len()).unwrap_or(0),
        meta.and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    if let Some(v) = cache.lock().unwrap().get(&key) {
        return v.clone();
    }

    let mut cmd = std::process::Command::new(server_path);
    // Pin cwd to the llama-server binary directory so Windows loads
    // matching backend DLLs from the same build during --list-devices.
    if let Some(bin_dir) = server_path.parent() {
        cmd.current_dir(bin_dir);
    }
    cmd.arg("--list-devices");
    crate::core::shell::no_console(&mut cmd);
    let output = cmd.output();
    let devices = match output {
        Ok(o) if o.status.success() => {
            parse_list_devices(&String::from_utf8_lossy(&o.stdout))
        }
        _ => Vec::new(),
    };
    cache.lock().unwrap().insert(key, devices.clone());
    devices
}

/// nvidia-smi per-GPU telemetry. Returns rows keyed by GPU name (lowercased)
/// with a per-name occurrence counter for multi-GPU matching.
#[derive(Default, Clone)]
struct NvidiaRow {
    name: String,
    utilization_percent: Option<f64>,
    temperature_celsius: Option<f64>,
    power_watts: Option<f64>,
    fan_percent: Option<u32>,
    memory_used_bytes: Option<u64>,
    driver_version: Option<String>,
}

fn parse_f64_maybe(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("n/a") || t == "[N/A]" {
        return None;
    }
    t.parse::<f64>().ok()
}

fn parse_u64_maybe(s: &str) -> Option<u64> {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("n/a") || t == "[N/A]" {
        return None;
    }
    t.replace(',', "").parse::<u64>().ok()
}

/// Query nvidia-smi for all NVIDIA GPUs. `nounits` gives raw numbers
/// (MiB for memory, % for util, W for power, °C for temp).
fn query_nvidia_smi() -> Vec<NvidiaRow> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,utilization.gpu,temperature.gpu,power.draw,fan.speed,memory.used,memory.total,driver_version",
        "--format=csv,noheader,nounits",
    ]);
    crate::core::shell::no_console(&mut cmd);
    let output = cmd.output();
    let Ok(o) = output else { return Vec::new() };
    if !o.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&o.stdout);
    let mut rows = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() < 8 {
            continue;
        }
        let mib = |s: &str| parse_u64_maybe(s).map(|v| v * 1024 * 1024);
        rows.push(NvidiaRow {
            name: cols[0].trim().to_string(),
            utilization_percent: parse_f64_maybe(cols[1]),
            temperature_celsius: parse_f64_maybe(cols[2]),
            power_watts: parse_f64_maybe(cols[3]),
            fan_percent: parse_f64_maybe(cols[4]).map(|v| v as u32),
            memory_used_bytes: mib(cols[5]),
            driver_version: {
                let d = cols[7].trim();
                if d.is_empty() || d.eq_ignore_ascii_case("n/a") {
                    None
                } else {
                    Some(d.to_string())
                }
            },
        });
    }
    rows
}

/// Match an nvidia-smi row to a DXGI GPU index. Rows arrive in nvidia-smi
/// order; identical GPU names are disambiguated by per-name occurrence.
fn match_nvidia_rows(gpus: &[GpuInfo], rows: &[NvidiaRow]) -> HashMap<u32, NvidiaRow> {
    let mut out = HashMap::new();
    let mut name_cursor: HashMap<String, usize> = HashMap::new();
    let mut used_dxgi: Vec<bool> = vec![false; gpus.len()];

    for row in rows {
        let key = row.name.to_lowercase();
        let nth = *name_cursor.get(&key).unwrap_or(&0);
        name_cursor.insert(key, nth + 1);

        // Exact-name candidates in DXGI order; take the nth still-unused one.
        let mut seen = 0usize;
        let mut picked: Option<usize> = None;
        for (i, gpu) in gpus.iter().enumerate() {
            if used_dxgi[i] || gpu.is_software {
                continue;
            }
            if gpu.name.trim().eq_ignore_ascii_case(&row.name) {
                if seen == nth {
                    picked = Some(i);
                    break;
                }
                seen += 1;
            }
        }
        // Fallback: token-based match against any unused GPU.
        if picked.is_none() {
            if let Some(idx) = match_gpu_by_name(&row.name, gpus) {
                if let Some(pos) = gpus.iter().position(|g| g.index == idx) {
                    if !used_dxgi[pos] {
                        picked = Some(pos);
                    }
                }
            }
        }
        if let Some(pos) = picked {
            used_dxgi[pos] = true;
            out.insert(gpus[pos].index, row.clone());
        }
    }
    out
}

/// Map each LlamaDevice to a DXGI GPU index (name-based, best effort).
///
/// Tracks usage *per backend family* (e.g. `("rocm", 0)` vs `("vulkan", 0)`)
/// so a single physical GPU exposed by multiple backends (e.g. both `ROCm0`
/// and `Vulkan0` on AMD) keeps every backend entry for selection & fallback,
/// while duplicate GPUs within the same backend still map 1:1.
fn match_llama_devices(gpus: &[GpuInfo], llama_devs: &[LlamaDevice]) -> Vec<Option<u32>> {
    let mut used_per_backend: std::collections::HashSet<(String, usize)> =
        std::collections::HashSet::new();
    llama_devs
        .iter()
        .map(|dev| {
            let backend_key = dev.backend.to_lowercase();
            // llama description first, then the device name itself
            let name = if dev.description.is_empty() {
                dev.name.clone()
            } else {
                dev.description.clone()
            };
            if let Some(idx) = match_gpu_by_name(&name, gpus) {
                if let Some(pos) = gpus.iter().position(|g| g.index == idx) {
                    if used_per_backend.insert((backend_key.clone(), pos)) {
                        return Some(idx);
                    }
                }
            }
            // Fuzzy fallback: token containment both ways
            let needle = name.to_lowercase();
            let mut best: Option<usize> = None;
            for (i, gpu) in gpus.iter().enumerate() {
                if gpu.is_software || used_per_backend.contains(&(backend_key.clone(), i)) {
                    continue;
                }
                let hay = gpu.name.to_lowercase();
                if hay.contains(&needle) || needle.contains(&hay) {
                    best = Some(i);
                    break;
                }
            }
            best.map(|i| {
                used_per_backend.insert((backend_key, i));
                gpus[i].index
            })
        })
        .collect()
}

/// Build the RuntimeSupport list for one DXGI GPU from the llama devices
/// matched to it.
fn runtimes_for_gpu(
    gpu: &GpuInfo,
    llama_devs: &[LlamaDevice],
    matches: &[Option<u32>],
) -> Vec<RuntimeSupport> {
    let mut out = Vec::new();
    // CPU is always available for offload-free inference
    out.push(RuntimeSupport {
        backend: "CPU".to_string(),
        device_name: None,
        supported: true,
        detail: "Always available (system RAM)".to_string(),
    });
    for (dev, m) in llama_devs.iter().zip(matches.iter()) {
        if *m == Some(gpu.index) {
            out.push(RuntimeSupport {
                backend: dev.backend.clone(),
                device_name: Some(dev.name.clone()),
                supported: true,
                detail: format!("llama.cpp {} backend", dev.backend),
            });
        }
    }
    // Honest capability hints: vendor suggests which backends COULD work,
    // marked unsupported when llama.cpp does not list the device.
    let vendor_lower = gpu.vendor.to_lowercase();
    let supported_backend = |b: &str| {
        out.iter().any(|r| r.supported && r.backend.eq_ignore_ascii_case(b))
    };
    let (has_cuda, has_vulkan, has_rocm, has_sycl) = (
        supported_backend("CUDA"),
        supported_backend("Vulkan"),
        supported_backend("ROCm"),
        supported_backend("SYCL"),
    );
    if vendor_lower.contains("nvidia") && !has_cuda && !has_vulkan {
        out.push(RuntimeSupport {
            backend: "CUDA".to_string(),
            device_name: None,
            supported: false,
            detail: "NVIDIA GPU — CUDA build not detected in llama.cpp".to_string(),
        });
    }
    if (vendor_lower.contains("amd") || vendor_lower.contains("advanced micro"))
        && !has_vulkan
        && !has_rocm
    {
        out.push(RuntimeSupport {
            backend: "Vulkan".to_string(),
            device_name: None,
            supported: false,
            detail: "AMD GPU — no Vulkan/ROCm device listed by llama.cpp".to_string(),
        });
    }
    if vendor_lower.contains("intel") && !has_vulkan && !has_sycl {
        out.push(RuntimeSupport {
            backend: "Vulkan".to_string(),
            device_name: None,
            supported: false,
            detail: "Intel GPU — no Vulkan/SYCL device listed by llama.cpp".to_string(),
        });
    }
    out
}

fn gpu_status(gpu: &GpuDevice) -> String {
    if gpu.is_software {
        "software".to_string()
    } else if gpu.vram_available_bytes == Some(0) {
        "unavailable".to_string()
    } else {
        "ready".to_string()
    }
}

/// Backend family a runtime directory can serve, probed through its own
/// `llama-server --list-devices` (cached per binary). Used by the
/// spawn-time runtime candidate ranking: "rocm" | "cuda" | "vulkan" |
/// "metal" | "cpu" (also the fallback when the binary is missing or
/// exposes no GPU devices).
pub fn runtime_backend_family(llama_dir: &Path) -> String {
    let Some(server) = find_llama_server(llama_dir) else {
        return "cpu".to_string();
    };
    let devs = query_llama_devices(&server);
    for d in &devs {
        match d.backend.to_lowercase().as_str() {
            "rocm" | "hip" => return "rocm".to_string(),
            "cuda" => return "cuda".to_string(),
            "vulkan" => return "vulkan".to_string(),
            "metal" => return "metal".to_string(),
            _ => {}
        }
    }
    "cpu".to_string()
}

/// Full hardware detection. `llama_dir` is the llama.cpp directory used to
/// locate llama-server for --list-devices; pass None to skip runtime probing.
pub fn detect_devices(llama_dir: Option<&Path>) -> Vec<GpuDevice> {
    let gpus = detect_gpus();
    let memory = query_gpu_memory();
    let mem_by_index: HashMap<u32, _> = memory
        .into_iter()
        .map(|s| (s.gpu_index, s))
        .collect();

    let llama_devs = llama_dir
        .and_then(find_llama_server)
        .map(|p| query_llama_devices(&p))
        .unwrap_or_default();
    let llama_matches = match_llama_devices(&gpus, &llama_devs);

    let nvidia_rows = query_nvidia_smi();
    let nvidia_by_dxgi = match_nvidia_rows(&gpus, &nvidia_rows);

    gpus.iter()
        .filter(|gpu| {
            // Software rasterizers (Microsoft Basic Render Driver / WARP)
            // and zero-memory virtual adapters ("CPU" entries exposed by
            // some virtual-display drivers) are never usable inference
            // targets — listing them as GPU cards is just noise.
            if gpu.is_software {
                return false;
            }
            let total = gpu.dedicated_memory_bytes
                + gpu.dedicated_system_memory_bytes
                + gpu.shared_memory_bytes;
            total > 0
        })
        .map(|gpu| {
            let mem = mem_by_index.get(&gpu.index);
            let nvidia = nvidia_by_dxgi.get(&gpu.index);

            let vram_used = mem
                .and_then(|m| m.current_usage_bytes)
                .or_else(|| nvidia.and_then(|r| r.memory_used_bytes));
            let vram_available = mem.and_then(|m| m.available_for_reservation_bytes);
            let vram_budget = mem.and_then(|m| m.budget_bytes);

            let mut device = GpuDevice {
                id: format!("dxgi:{}", gpu.index),
                dxgi_index: gpu.index,
                name: gpu.name.clone(),
                vendor: gpu.vendor.clone(),
                vendor_id: gpu.vendor_id,
                device_id: gpu.device_id,
                is_software: gpu.is_software,
                vram_total_bytes: gpu.dedicated_memory_bytes,
                dedicated_system_memory_bytes: gpu.dedicated_system_memory_bytes,
                shared_memory_bytes: gpu.shared_memory_bytes,
                vram_used_bytes: vram_used,
                vram_available_bytes: vram_available,
                vram_budget_bytes: vram_budget,
                temperature_celsius: nvidia.and_then(|r| r.temperature_celsius),
                utilization_percent: nvidia.and_then(|r| r.utilization_percent),
                power_watts: nvidia.and_then(|r| r.power_watts),
                fan_percent: nvidia.and_then(|r| r.fan_percent),
                driver_version: nvidia.and_then(|r| r.driver_version.clone()),
                runtimes: Vec::new(),
                status: String::new(),
            };
            device.runtimes = runtimes_for_gpu(gpu, &llama_devs, &llama_matches);
            device.status = gpu_status(&device);
            device
        })
        .collect()
}

/// Cheap dynamic-only snapshot (no process spawns except nvidia-smi).
pub fn dynamic_stats() -> Vec<crate::gpu::types::GpuDynamicStats> {
    let memory = query_gpu_memory();
    let nvidia = query_nvidia_smi();
    let gpus = detect_gpus();
    let nvidia_by_dxgi = match_nvidia_rows(&gpus, &nvidia);

    memory
        .into_iter()
        .map(|m| {
            let nv = nvidia_by_dxgi.get(&m.gpu_index);
            crate::gpu::types::GpuDynamicStats {
                dxgi_index: m.gpu_index,
                vram_used_bytes: m
                    .current_usage_bytes
                    .or_else(|| nv.and_then(|r| r.memory_used_bytes)),
                vram_available_bytes: m.available_for_reservation_bytes,
                vram_budget_bytes: m.budget_bytes,
                temperature_celsius: nv.and_then(|r| r.temperature_celsius),
                utilization_percent: nv.and_then(|r| r.utilization_percent),
                power_watts: nv.and_then(|r| r.power_watts),
                fan_percent: nv.and_then(|r| r.fan_percent),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_list_devices_handles_rocm_and_vulkan() {
        let out = "Available devices:\n  ROCm0: AMD Radeon RX 9060 XT (16304 MiB, 16154 MiB free)\n  Vulkan0: AMD Radeon RX 9060 XT (16304 MiB, 15443 MiB free)\n";
        let devs = parse_list_devices(out);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].name, "ROCm0");
        assert_eq!(devs[0].backend, "ROCm");
        assert_eq!(devs[1].name, "Vulkan0");
        assert_eq!(devs[1].backend, "Vulkan");
    }

    #[test]
    fn match_llama_devices_keeps_multiple_backends_for_same_gpu() {
        let gpus = vec![GpuInfo {
            index: 0,
            name: "AMD Radeon RX 9060 XT".into(),
            vendor: "AMD".into(),
            vendor_id: 0x1002,
            device_id: 0,
            is_software: false,
            dedicated_memory_bytes: 16 * 1024 * 1024 * 1024,
            dedicated_system_memory_bytes: 0,
            shared_memory_bytes: 0,
        }];
        let llama_devs = vec![
            LlamaDevice {
                name: "ROCm0".into(),
                description: "AMD Radeon RX 9060 XT".into(),
                backend: "ROCm".into(),
                total_memory_bytes: Some(16304 * 1024 * 1024),
                free_memory_bytes: Some(16154 * 1024 * 1024),
            },
            LlamaDevice {
                name: "Vulkan0".into(),
                description: "AMD Radeon RX 9060 XT".into(),
                backend: "Vulkan".into(),
                total_memory_bytes: Some(16304 * 1024 * 1024),
                free_memory_bytes: Some(15443 * 1024 * 1024),
            },
        ];
        let matches = match_llama_devices(&gpus, &llama_devs);
        assert_eq!(matches, vec![Some(0), Some(0)]);
    }
}
