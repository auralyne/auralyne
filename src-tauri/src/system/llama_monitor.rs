// llama.cpp runtime monitoring: parses llama-server stdout/stderr lines to
// extract the REAL runtime state (backend, device, offloaded layers, memory
// allocations) instead of trusting the requested configuration.
//
// The parser is deliberately tolerant: llama.cpp log formats vary between
// versions, so every field is Option and unknown values stay None.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferAllocation {
    /// Label as printed by llama.cpp (e.g. "KV buffer size", "model buffer size")
    pub label: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlamaRuntimeStats {
    /// PID of the llama-server child process (set by the spawner)
    pub server_pid: Option<u32>,
    /// GPU backend detected in logs: CUDA | Vulkan | ROCm | HIP | Metal
    pub gpu_backend: Option<String>,
    /// Whether a CPU backend was also loaded (llama.cpp always loads one)
    pub cpu_backend_detected: bool,
    /// Device name reported by the backend (e.g. "NVIDIA GeForce RTX 4070")
    pub device_name: Option<String>,
    /// Device ordinal reported by the backend (e.g. "Device 0:")
    pub device_index: Option<u32>,
    /// Number of compute devices seen by the backend
    pub gpu_count: Option<u32>,
    /// REAL number of layers offloaded to GPU after model load
    pub offloaded_layers: Option<u32>,
    /// Total layer count from the "N/M layers" log line
    pub total_layers: Option<u32>,
    /// Layers kept on CPU (total - offloaded), when both are known
    pub cpu_layers: Option<u32>,
    /// Percentage of layers offloaded (0-100)
    pub offload_percent: Option<f64>,
    /// GPU adapter index (DXGI) matched from device_name — set at report time
    pub matched_gpu_index: Option<u32>,
    /// True when device_name confidently matched a DXGI adapter
    pub gpu_match_confident: bool,
    /// Memory allocations printed by llama.cpp (model weights, KV cache, compute buffers…)
    pub allocations: Vec<BufferAllocation>,
}

impl LlamaRuntimeStats {
    /// Best-known inference backend. GPU backend wins; CPU only when no GPU
    /// backend was ever seen in the logs.
    pub fn resolved_backend(&self) -> String {
        if let Some(gpu) = &self.gpu_backend {
            return gpu.clone();
        }
        if self.cpu_backend_detected {
            return "CPU".to_string();
        }
        "Unknown".to_string()
    }

    /// Convenience accessors over `allocations` for common buffer kinds.
    #[cfg(test)]
    pub fn allocation_bytes(&self, needles: &[&str]) -> Option<u64> {
        self.allocations
            .iter()
            .filter(|a| {
                let label = a.label.to_lowercase();
                needles.iter().any(|n| label.contains(&n.to_lowercase()))
            })
            .map(|a| a.bytes)
            .max()
    }

    #[cfg(test)]
    pub fn model_buffer_bytes(&self) -> Option<u64> {
        self.allocation_bytes(&["model buffer", "weights buffer", "model size"])
    }

    #[cfg(test)]
    pub fn kv_cache_bytes(&self) -> Option<u64> {
        self.allocation_bytes(&["kv buffer", "kv cache", "kv_size", "kv size"])
    }

}


fn offload_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)offloaded\s+(\d+)\s*/\s*(\d+)\s+layers").unwrap())
}

fn device_count_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)found\s+(\d+)\s+(?:CUDA|Vulkan|ROCm|HIP|Metal|GPU)\s+devices?").unwrap()
    })
}

fn device_name_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bdevice\s+(\d+)\s*:\s*(.+?)\s*$").unwrap())
}

fn buffer_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)([A-Za-z][A-Za-z0-9 _().\-]*?(?:buffer|cache|size)[A-Za-z0-9 _().\-]*?)\s*=\s*([0-9]+(?:\.[0-9]+)?)\s*(B|KiB|MiB|GiB|TiB|KB|MB|GB|TB)\b")
            .unwrap()
    })
}

fn unit_to_bytes(value: f64, unit: &str) -> u64 {
    let multiplier = match unit.to_ascii_uppercase().as_str() {
        "B" => 1u64,
        "KIB" | "KB" => 1024,
        "MIB" | "MB" => 1024 * 1024,
        "GIB" | "GB" => 1024 * 1024 * 1024,
        "TIB" | "TB" => 1024 * 1024 * 1024 * 1024,
        _ => 1,
    };
    (value * multiplier as f64) as u64
}

/// Parse one llama-server log line and update `stats` in place.
/// Cheap enough to call on every stdout/stderr line.
pub fn parse_llama_log_line(stats: &mut LlamaRuntimeStats, line: &str) {
    // Cap allocations to avoid unbounded growth on verbose logs
    if stats.allocations.len() < 500 {
        if let Some(caps) = buffer_re().captures(line) {
            let label = caps[1].trim().to_string();
            let value: f64 = match caps[2].parse() {
                Ok(v) => v,
                Err(_) => f64::NAN,
            };
            let bytes = unit_to_bytes(value, &caps[3]);
            if bytes > 0 && !label.is_empty() {
                stats.allocations.push(BufferAllocation { label, bytes });
            }
        }
    }

    if let Some(caps) = offload_re().captures(line) {
        if let (Ok(off), Ok(total)) = (caps[1].parse::<u32>(), caps[2].parse::<u32>()) {
            stats.offloaded_layers = Some(off);
            stats.total_layers = Some(total);
            stats.cpu_layers = total.checked_sub(off);
            stats.offload_percent = Some((off as f64 / total.max(1) as f64) * 100.0);
        }
    }

    // Backend detection — GPU backends take priority over CPU.
    // llama.cpp loads a CPU backend even when a GPU backend is active,
    // so CPU detection is tracked separately.
    let lower = line.to_lowercase();
    if stats.gpu_backend.is_none() {
        let gpu_backend = if lower.contains("load_backend") && lower.contains("cuda") {
            Some("CUDA")
        } else if lower.contains("ggml_cuda") || lower.contains("cuda backend") {
            Some("CUDA")
        } else if lower.contains("ggml_vulkan") || lower.contains("vulkan backend") {
            Some("Vulkan")
        } else if lower.contains("ggml_hip")
            || lower.contains("rocm")
            || lower.contains("hip backend")
        {
            Some("ROCm")
        } else if lower.contains("ggml_metal") || lower.contains("metal backend") {
            Some("Metal")
        } else {
            None
        };
        if let Some(b) = gpu_backend {
            stats.gpu_backend = Some(b.to_string());
        }
    }
    if lower.contains("load_backend") && lower.contains("cpu backend") {
        stats.cpu_backend_detected = true;
    }

    if let Some(caps) = device_count_re().captures(line) {
        if let Ok(n) = caps[1].parse::<u32>() {
            stats.gpu_count = Some(n);
        }
    }

    // Device name: "Device 0: NVIDIA GeForce RTX 4070, ..." style lines.
    // Only accept plausible device descriptions (not arbitrary "Device" text).
    if stats.device_name.is_none() {
        if let Some(caps) = device_name_re().captures(line) {
            let idx = caps[1].parse::<u32>().unwrap_or(0);
            let raw = caps[2].trim().trim_end_matches(',').to_string();
            // Take the text up to the first comma-separated spec if too long
            let name = raw.split(',').next().unwrap_or(&raw).trim().to_string();
            if !name.is_empty() && name.len() <= 120 {
                stats.device_index = Some(idx);
                stats.device_name = Some(name);
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_offloaded_layers() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "llama_model_load: offloaded 28/33 layers to GPU");
        assert_eq!(s.offloaded_layers, Some(28));
        assert_eq!(s.total_layers, Some(33));
        assert_eq!(s.cpu_layers, Some(5));
        assert!((s.offload_percent.unwrap() - 84.85).abs() < 0.1);
    }

    #[test]
    fn parses_full_offload() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "offloaded 65/65 layers to GPU");
        assert_eq!(s.offloaded_layers, Some(65));
        assert_eq!(s.cpu_layers, Some(0));
        assert_eq!(s.offload_percent, Some(100.0));
    }

    #[test]
    fn parses_zero_offload() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "offloaded 0/33 layers to GPU");
        assert_eq!(s.offloaded_layers, Some(0));
        assert_eq!(s.cpu_layers, Some(33));
    }

    #[test]
    fn parses_backend_and_device() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(
            &mut s,
            "load_backend: loaded CUDA backend from ggml-cuda.dll",
        );
        parse_llama_log_line(&mut s, "load_backend: loaded CPU backend from ggml-cpu.dll");
        parse_llama_log_line(&mut s, "ggml_cuda_init: found 1 CUDA devices:");
        parse_llama_log_line(
            &mut s,
            "  Device 0: NVIDIA GeForce RTX 4070, compute capability 8.9",
        );
        assert_eq!(s.gpu_backend.as_deref(), Some("CUDA"));
        assert!(s.cpu_backend_detected);
        assert_eq!(s.gpu_count, Some(1));
        assert_eq!(s.device_name.as_deref(), Some("NVIDIA GeForce RTX 4070"));
        assert_eq!(s.device_index, Some(0));
        assert_eq!(s.resolved_backend(), "CUDA");
    }

    #[test]
    fn cpu_only_backend() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "load_backend: loaded CPU backend from ggml-cpu.dll");
        assert_eq!(s.resolved_backend(), "CPU");
    }

    #[test]
    fn parses_buffer_allocations() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "llama_kv_cache: CUDA0 KV buffer size =  512.50 MiB");
        parse_llama_log_line(&mut s, "llama_model_load: model buffer size =  8912.00 MiB");
        assert_eq!(s.kv_cache_bytes(), Some((512.5 * 1024.0 * 1024.0) as u64));
        assert_eq!(
            s.model_buffer_bytes(),
            Some((8912.0 * 1024.0 * 1024.0) as u64)
        );
    }

    #[test]
    fn unknown_stays_none() {
        let mut s = LlamaRuntimeStats::default();
        parse_llama_log_line(&mut s, "some unrelated log line");
        assert_eq!(s.offloaded_layers, None);
        assert_eq!(s.resolved_backend(), "Unknown");
        assert!(s.allocations.is_empty());
    }
}
