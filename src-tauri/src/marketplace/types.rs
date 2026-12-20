// Marketplace — shared, serializable types.
// These are the contract between the Rust backend and the JS frontend.
// External data (GitHub catalog, Hugging Face) is validated into these
// structures before reaching the UI.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    /// Entry from the official Auralyne catalog (GitHub releases).
    Catalog,
    /// Discovered through the Hugging Face explorer.
    HuggingFace,
    /// Already present in the local models directory.
    Local,
}

impl Default for ModelSource {
    fn default() -> Self {
        ModelSource::Catalog
    }
}

/// A single downloadable file belonging to a quantization group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantFile {
    pub filename: String,
    pub url: String,
    pub size_bytes: u64,
    /// HF resolve revision (commit sha or branch) — "main" when unknown.
    pub revision: String,
    pub sha256: Option<String>,
    /// True for GGUF shard fragments (-00001-of-00003).
    pub is_shard: bool,
    /// True for mmproj / projector files (vision companion).
    pub is_mmproj: bool,
    /// True for speculative-decoding draft models (dflash/dspark/eagle…)
    /// shipped next to the main GGUF. Downloaded alongside, passed to
    /// llama-server via -md/--model-draft when MTP is enabled.
    #[serde(default)]
    pub is_draft: bool,
    /// True for lazily-streamed auxiliary tensors shipped as a separate
    /// shard (e.g. Qwen4's 20B-param PLE n-gram "engram" table). The file
    /// is still downloaded, but llama.cpp reads it on demand from disk —
    /// it is NOT a hard RAM/VRAM requirement and is excluded from
    /// compatibility weight estimates.
    #[serde(default)]
    pub is_engram: bool,
}

/// One quantization of a model (possibly a group of shard files).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantInfo {
    /// Canonical quant label, e.g. "Q4_K_M", "F16", "IQ4_XS", "unknown".
    pub name: String,
    /// Total size across all shard files.
    pub total_bytes: u64,
    pub files: Vec<QuantFile>,
    /// Whether the catalog/HF metadata recommends this quant.
    pub recommended: bool,
    /// Catalog-provided sha256 for the primary file, when available.
    pub sha256: Option<String>,
    /// Bytes of companion files always installed next to this quant and
    /// loaded into memory at runtime: the mmproj projector (vision) and
    /// the speculative-decoding draft head (dflash…). Resolved live from
    /// the HF repo for HF-source models, or baked into the catalog entry
    /// (`companion_bytes`) for catalog models. Counted in weight_bytes()
    /// so compatibility estimates reflect the real memory footprint.
    #[serde(default)]
    pub companion_bytes: u64,
    /// Compatibility verdict computed against the user's hardware.
    pub compatibility: Option<CompatVerdict>,
}

impl QuantInfo {
    /// Bytes that must actually reside in RAM/VRAM: total size minus
    /// lazily-streamed engram shards (is_engram), plus companion files
    /// (mmproj projector + draft head) always installed and loaded
    /// next to the weights. Falls back to `total_bytes` semantics
    /// when nothing is flagged.
    pub fn weight_bytes(&self) -> u64 {
        let engram: u64 = self.files.iter()
            .filter(|f| f.is_engram)
            .map(|f| f.size_bytes)
            .sum();
        self.total_bytes
            .saturating_sub(engram)
            .saturating_add(self.companion_bytes)
    }
}

/// Hardware compatibility verdict levels.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CompatLevel {
    Excellent,
    Compatible,
    Limited,
    Discouraged,
    Incompatible,
    Unknown,
}

impl Default for CompatLevel {
    fn default() -> Self {
        CompatLevel::Unknown
    }
}

/// Result of the compatibility engine for one quantization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatVerdict {
    pub level: CompatLevel,
    /// Human-readable explanation (French UI strings are produced
    /// frontend-side from structured fields where possible).
    pub reasons: Vec<String>,
    /// "measured" | "estimated" | "unknown" — never claim measurements
    /// we did not take.
    pub confidence: String,
    /// Estimated memory breakdown.
    pub estimate: MemoryEstimate,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryEstimate {
    pub weights_bytes: u64,
    pub kv_cache_bytes: u64,
    pub overhead_bytes: u64,
    pub total_vram_needed_bytes: u64,
    pub total_ram_needed_bytes: u64,
    /// Best achievable scenario:
    /// "gpu_full" | "gpu_partial" | "cpu" | "none"
    pub best_scenario: String,
    /// Estimated tokens/s — only present when we have a measured basis.
    /// Currently always None: we never invent performance numbers.
    pub est_tokens_per_sec: Option<f64>,
}

/// Unified model card used by every marketplace view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceModel {
    /// Stable id: "catalog:<slug>" or "hf:<owner>/<repo>" (+ optional quant key).
    pub id: String,
    pub source: ModelSource,
    pub name: String,
    pub publisher: String,
    pub description: String,
    /// HF repo id "owner/name" when the model is downloadable from HF.
    pub repo_id: Option<String>,
    pub categories: Vec<String>,
    pub architecture: Option<String>,
    pub total_params_b: Option<f64>,
    pub active_params_b: Option<f64>,
    /// Mixture-of-Experts architecture (from catalog metadata).
    #[serde(default)]
    pub is_moe: bool,
    pub context_length: Option<u64>,
    pub quantizations: Vec<QuantInfo>,
    pub recommended_quant: Option<String>,
    pub vision: bool,
    pub tool_calling: Option<bool>,
    pub license: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub last_modified: Option<String>,
    pub tags: Vec<String>,
    pub recommended: bool,
    pub is_new: bool,
    /// Catalog-provided official site / docs links.
    pub website: Option<String>,
    pub documentation: Option<String>,
    /// Card artwork: repo-relative media path or absolute https URL.
    #[serde(default)]
    pub logo: Option<String>,
    /// Optional wide cover image (same reference rules as `logo`).
    #[serde(default)]
    pub cover: Option<String>,
    /// Benchmark entries provided by the catalog (measured data only).
    pub benchmarks: Vec<BenchmarkEntry>,
    /// Free-form extra catalog metadata (capabilities, notes…).
    #[serde(default)]
    pub extra: serde_json::Value,
    /// Set when the model is already installed locally (filename match).
    pub installed_file: Option<String>,
    /// When several catalog entries describe the same base model
    /// (official repo + community re-uploads), losers carry the id of
    /// the canonical entry here. Browsing commands hide them; the
    /// detail command still resolves them so favorites/installs keep
    /// working.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkEntry {
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub source: String,
    pub hardware: Option<String>,
}

/// A Hugging Face repository search result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HfRepoSummary {
    pub id: String,
    pub author: String,
    pub name: String,
    pub description: String,
    pub downloads: u64,
    pub likes: u64,
    pub last_modified: Option<String>,
    pub tags: Vec<String>,
    pub license: Option<String>,
    pub pipeline_tag: Option<String>,
}

/// Full analysis of an HF repository: metadata + GGUF quant groups.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HfRepoDetail {
    pub summary: HfRepoSummary,
    /// GGUF quantization groups detected in the repo.
    pub quantizations: Vec<QuantInfo>,
    /// Non-GGUF notable files (safetensors index, readme…) for the Files tab.
    pub other_files: Vec<RepoFile>,
    /// mmproj files detected (vision companions).
    pub mmproj_files: Vec<QuantFile>,
    /// Speculative-decoding draft heads detected (dflash/dspark/eagle…).
    /// Downloaded next to the main weights and passed via -md/--model-draft
    /// when MTP speculative decoding is enabled.
    #[serde(default)]
    pub draft_files: Vec<QuantFile>,
    pub revision: String,
    pub gated: bool,
    pub private: bool,
    /// True when the repo contains at least one GGUF.
    pub has_gguf: bool,
    /// Human-readable warnings (e.g. "repo requires auth").
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoFile {
    pub filename: String,
    pub size_bytes: u64,
    pub file_type: String,
}

/// Hardware snapshot consumed by the compatibility engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub os: String,
    pub arch: String,
    pub cpu_name: Option<String>,
    pub cpu_threads: usize,
    pub total_ram_bytes: u64,
    pub available_ram_bytes: u64,
    pub gpus: Vec<GpuInfo>,
    /// Whether a CUDA/Metal/Vulkan-capable backend is expected.
    /// "unknown" when detection is impossible — UI must say so.
    pub gpu_backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub dedicated_vram_bytes: u64,
    pub shared_memory_bytes: u64,
    /// VRAM usable for inference. Equals dedicated VRAM for discrete
    /// GPUs; for iGPUs/APUs (Radeon 8060S, Iris Xe…) it folds in the
    /// shared system memory the GPU can actually address. 0 = unknown,
    /// callers should fall back to dedicated_vram_bytes.
    #[serde(default)]
    pub usable_vram_bytes: u64,
}

impl GpuInfo {
    /// VRAM the compatibility engine should budget against.
    pub fn effective_vram_bytes(&self) -> u64 {
        if self.usable_vram_bytes > 0 {
            self.usable_vram_bytes
        } else {
            self.dedicated_vram_bytes
        }
    }
}

/// Catalog synchronization status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogStatus {
    /// "remote" | "cache" | "fallback" | "empty"
    pub source: String,
    pub version: Option<String>,
    pub last_sync: Option<String>,
    pub model_count: usize,
    pub error: Option<String>,
    /// Whether auto-sync is enabled in settings.
    pub auto_sync: bool,
}

/// Active/completed marketplace download record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceDownload {
    pub id: String,
    /// "downloading" | "verifying" | "completed" | "failed" | "cancelled"
    pub status: String,
    pub model_id: String,
    pub model_name: String,
    pub file_label: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: Option<f64>,
    pub eta_seconds: Option<f64>,
    pub error: Option<String>,
    /// Non-fatal post-install warning (e.g. GGUF architecture probably
    /// unsupported by the bundled llama.cpp).
    #[serde(default)]
    pub warning: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

/// Result of `mp_download_model` — starts a background download.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadStartResult {
    pub download_id: String,
    pub files: Vec<String>,
}
