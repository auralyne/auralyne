// GPU Manager — shared types.
//
// Conventions:
// - Every dynamic metric is Option<T>: an unavailable value is NEVER
//   invented, it stays None and the UI displays "Indisponible".
// - `dxgi_index` identifies a physical adapter (matches
//   system::gpu::GpuInfo::index). `llama` describes how the same adapter
//   appears to llama.cpp backends (e.g. "Vulkan0").
use serde::{Deserialize, Serialize};

/// A compute backend exposed by llama.cpp (--list-devices).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlamaDevice {
    /// Backend device name as accepted by `--device` (e.g. "Vulkan0", "CUDA0").
    pub name: String,
    /// Human description reported by ggml (e.g. "AMD Radeon RX 9060 XT").
    pub description: String,
    /// Backend family: CUDA | Vulkan | ROCm | HIP | Metal | OpenCL | SYCL | BLAS | RPC | Other.
    pub backend: String,
    /// Total device memory reported by the backend, in bytes.
    pub total_memory_bytes: Option<u64>,
    /// Free device memory reported by the backend, in bytes.
    pub free_memory_bytes: Option<u64>,
}

/// Which llama.cpp runtimes can drive a physical GPU.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSupport {
    /// Canonical backend name: "CUDA" | "Vulkan" | "ROCm" | "Metal" | "CPU" | other.
    pub backend: String,
    /// Device name usable with `--device` (e.g. "Vulkan0"), None when the
    /// GPU is visible to DXGI but not to any llama.cpp backend.
    pub device_name: Option<String>,
    /// True when this backend can offload this GPU.
    pub supported: bool,
    /// Short human-readable detail (e.g. "via Vulkan backend").
    pub detail: String,
}

/// Static + dynamic view of one physical GPU.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuDevice {
    /// Stable identifier for this session: "dxgi:{index}".
    pub id: String,
    /// DXGI enumeration index — matches GpuInfo::index and the `index`
    /// used by GpuMemorySnapshot / nvidia-smi ordering is NOT guaranteed,
    /// so vendor metrics are matched by name.
    pub dxgi_index: u32,
    pub name: String,
    pub vendor: String,
    pub vendor_id: u32,
    pub device_id: u32,
    /// True for software rasterizers (Microsoft Basic Render Driver…).
    pub is_software: bool,
    /// Physical dedicated VRAM (DXGI descriptor).
    pub vram_total_bytes: u64,
    /// DXGI shared/dedicated system memory fallbacks.
    pub dedicated_system_memory_bytes: u64,
    pub shared_memory_bytes: u64,

    // ---- dynamic metrics (None = unavailable) ----
    /// VRAM currently used on this adapter (all processes).
    pub vram_used_bytes: Option<u64>,
    /// VRAM that can still be reserved (DXGI AvailableForReservation).
    pub vram_available_bytes: Option<u64>,
    /// Windows per-adapter budget (may exceed physical VRAM).
    pub vram_budget_bytes: Option<u64>,
    /// GPU temperature in °C (vendor tools only).
    pub temperature_celsius: Option<f64>,
    /// GPU utilization 0-100 % (vendor tools only).
    pub utilization_percent: Option<f64>,
    /// Power draw in watts (vendor tools only).
    pub power_watts: Option<f64>,
    /// Fan speed 0-100 % (vendor tools only).
    pub fan_percent: Option<u32>,
    /// Display driver version (vendor tools only).
    pub driver_version: Option<String>,

    /// llama.cpp backends that can see this GPU.
    pub runtimes: Vec<RuntimeSupport>,
    /// Overall state: "ready" | "busy" | "unavailable" | "software".
    pub status: String,
}

/// One-shot dynamic snapshot of every GPU (cheap, pollable).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStatsSnapshot {
    pub devices: Vec<GpuDynamicStats>,
    pub system_memory: Option<crate::system::SystemMemoryInfo>,
    pub collected_at_unix_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuDynamicStats {
    pub dxgi_index: u32,
    pub vram_used_bytes: Option<u64>,
    pub vram_available_bytes: Option<u64>,
    pub vram_budget_bytes: Option<u64>,
    pub temperature_celsius: Option<f64>,
    pub utilization_percent: Option<f64>,
    pub power_watts: Option<f64>,
    pub fan_percent: Option<u32>,
}

// ---------- Placement ----------

/// How the user wants the model distributed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementMode {
    /// Let llama.cpp --fit pick devices/layers automatically.
    Auto,
    /// Explicit list of DXGI GPU indices (ordered: main GPU first).
    Devices,
    /// Force CPU inference (--device none / ngl 0).
    CpuOnly,
}

/// llama.cpp --split-mode values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitMode {
    /// Single GPU only.
    None,
    /// Split layers + KV across GPUs (pipelined) — default, best compatibility.
    Layer,
    /// Split weights by rows (parallelized).
    Row,
    /// Split weights + KV across GPUs (parallelized, experimental).
    Tensor,
}

impl SplitMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SplitMode::None => "none",
            SplitMode::Layer => "layer",
            SplitMode::Row => "row",
            SplitMode::Tensor => "tensor",
        }
    }
}

/// Per-model hardware placement. Stored as JSON in the DB; every field has
/// a serde default so older/partial payloads stay valid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuPlacement {
    #[serde(default = "default_mode")]
    pub mode: PlacementMode,
    /// DXGI adapter indices, in priority order (first = preferred main GPU).
    #[serde(default)]
    pub devices: Vec<u32>,
    /// DXGI index of the main GPU; None = first entry of `devices`.
    #[serde(default)]
    pub main_gpu: Option<u32>,
    #[serde(default = "default_split_mode")]
    pub split_mode: SplitMode,
    /// Fractions of the model per device, aligned with `devices` order.
    /// Empty = llama.cpp default (even split).
    #[serde(default)]
    pub tensor_split: Vec<f64>,
    /// --n-gpu-layers: -1 = auto (all possible), 0 = CPU only, N = exact.
    #[serde(default = "default_gpu_layers")]
    pub gpu_layers: i32,
    /// Use llama.cpp --fit to auto-adjust unset args to device memory.
    #[serde(default = "default_true")]
    pub fit: bool,
    /// --fit-target margin per device, in MiB.
    #[serde(default = "default_fit_target")]
    pub fit_target_mib: u32,
    /// KV cache offload to GPU (-nkvo disables).
    #[serde(default = "default_true")]
    pub kv_offload: bool,
    /// Keep MoE expert weights on CPU (--cpu-moe).
    #[serde(default)]
    pub cpu_moe: bool,
    /// Keep the first N layers' MoE experts on CPU (-1 = off).
    #[serde(default = "default_minus_one")]
    pub n_cpu_moe: i32,
    /// Extra safety margin reserved on each GPU, percent of its usable
    /// memory (in addition to fit_target). Default 5 %.
    #[serde(default = "default_reserve_pct")]
    pub vram_reserve_pct: f64,
}

fn default_mode() -> PlacementMode { PlacementMode::Auto }
fn default_split_mode() -> SplitMode { SplitMode::Layer }
fn default_gpu_layers() -> i32 { -1 }
fn default_true() -> bool { true }
fn default_fit_target() -> u32 { 1024 }
fn default_minus_one() -> i32 { -1 }
fn default_reserve_pct() -> f64 { 5.0 }

impl Default for GpuPlacement {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            devices: Vec::new(),
            main_gpu: None,
            split_mode: default_split_mode(),
            tensor_split: Vec::new(),
            gpu_layers: default_gpu_layers(),
            fit: default_true(),
            fit_target_mib: default_fit_target(),
            kv_offload: default_true(),
            cpu_moe: false,
            n_cpu_moe: default_minus_one(),
            vram_reserve_pct: default_reserve_pct(),
        }
    }
}

impl GpuPlacement {
    /// Ordered DXGI indices actually used (devices for Devices mode,
    /// main_gpu fallback to first entry).
    pub fn effective_devices(&self) -> Vec<u32> {
        match self.mode {
            PlacementMode::CpuOnly => Vec::new(),
            PlacementMode::Auto => Vec::new(), // runtime picks
            PlacementMode::Devices => self.devices.clone(),
        }
    }
}

/// Result of validating a placement against current hardware + model size.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacementReport {
    /// True when the placement can plausibly load without OOM.
    pub feasible: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Per-device memory estimate in bytes (aligned with effective devices).
    pub per_device_estimate_bytes: Vec<u64>,
    /// Per-device usable capacity used for the check.
    pub per_device_capacity_bytes: Vec<u64>,
    /// Resolved llama.cpp device names (e.g. "Vulkan0") in --device order.
    pub resolved_device_names: Vec<String>,
    /// Estimated total GPU memory needed (weights share + KV + buffers).
    pub estimated_gpu_bytes: Option<u64>,
    /// Whether this is an automatic suggestion rather than user config.
    pub auto_suggested: bool,
}

/// A saved hardware profile (Performance, VRAM saver, Multi-GPU…).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuProfile {
    pub id: String,
    pub name: String,
    pub placement: GpuPlacement,
    /// True for built-in profiles (cannot be deleted).
    pub builtin: bool,
    pub updated_at: String,
}

/// Per-model persisted configuration: placement + optional profile link.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelGpuConfig {
    pub model_name: String,
    pub placement: GpuPlacement,
    /// Id of the profile this config was derived from, if any.
    pub profile_id: Option<String>,
    pub updated_at: String,
}

/// What the GPU Manager shows for the currently loaded model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentAllocation {
    pub model_name: String,
    pub placement: Option<GpuPlacement>,
    /// llama.cpp backend actually in use (from parsed server logs).
    pub runtime_backend: Option<String>,
    /// llama.cpp device names the server uses (matched to DXGI indices).
    pub runtime_devices: Vec<String>,
    pub offloaded_layers: Option<u32>,
    pub total_layers: Option<u32>,
    pub server_running: bool,
}
