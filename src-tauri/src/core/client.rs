use super::*;

mod info;
pub(crate) mod monitored;
mod tools;
pub(crate) mod generate;

// --- Llama.cpp Client ---

use std::process::Stdio;
use tokio::process::{Child as TokioChild, Command as TokioCommand};

pub struct LlamaClient {
    pub client: Client,
    pub base_url: String,
    pub llama_path: PathBuf,
    pub model_path: PathBuf,
    pub server_process: Arc<TokioMutex<Option<TokioChild>>>,
    pub config: ModelConfig,
    pub params: InferenceParams,
    pub perf_config: PerformanceConfig,
    pub cpu_threads: usize,
    // gpu_layers: -1 = automatic fitting, >=0 manual value
    pub gpu_layers: i32,
    pub api_key: String,
    pub tool_registry: Arc<Mutex<ToolRegistry>>,
    pub generation_stats: Arc<TokioMutex<Option<GenerationStats>>>,
    /// Real runtime stats parsed from llama-server logs (backend, device,
    /// offloaded layers, memory allocations). Reset on each server start.
    pub runtime_stats: Arc<TokioMutex<crate::system::LlamaRuntimeStats>>,
    /// Last time an inference request touched the server — read by the idle
    /// watchdog to stop llama-server after a period of inactivity.
    pub last_activity: Arc<std::sync::Mutex<std::time::Instant>>,
    /// Number of in-flight generation requests; the idle watchdog never stops
    /// the server while this is > 0.
    pub in_flight: Arc<std::sync::atomic::AtomicUsize>,
    /// GPU Manager placement for this model. Resolved into llama-server
    /// arguments (--device/--split-mode/--tensor-split/--fit/…) at spawn
    /// time. None = llama.cpp defaults.
    pub gpu_placement: Option<crate::gpu::GpuPlacement>,
    /// Serializes the health-check → spawn sequence so a send racing a
    /// model load cannot kill an in-flight llama-server startup.
    pub server_start_lock: Arc<TokioMutex<()>>,
    /// User declined the auto-fit prompt for this model: bypass the
    /// Auralyne fit engine and let llama.cpp defaults (--fit) apply.
    pub fit_disabled: bool,
    /// User pinned a custom context size — the fit engine prefers it and
    /// only reduces it when no GPU offload plan fits at the request.
    pub fit_ctx_locked: bool,
    /// User pinned --n-gpu-layers manually (>= 0) — the fit engine
    /// respects it instead of computing the maximum offload.
    pub fit_ngl_locked: bool,
    /// Context actually passed to the last spawn. The fit engine may
    /// reduce it below config.context_length; server-compat checks must
    /// use this value, not the configured one.
    pub spawn_ctx_size: Arc<std::sync::atomic::AtomicUsize>,
    /// Fit plan computed for the most recent spawn (UI reporting).
    pub last_fit: Arc<TokioMutex<Option<crate::gpu::fit::FitComputation>>>,
    /// Fit budget scale (per-mille). Shrinks automatically when a spawn
    /// dies on GPU allocation failure; reset to 1000 on each new spawn.
    pub fit_budget_milli: Arc<std::sync::atomic::AtomicU32>,
    /// Learned ctx ceiling after a KV-cache OOM: llama-server sizes its
    /// KV buffers from --ctx-size, so a spawn that dies on "failed to
    /// allocate buffer for kv cache" retries at ~75% of the attempted
    /// ctx, ratcheting down until it fits. 0 = no cap learned yet.
    pub oom_ctx_cap: Arc<std::sync::atomic::AtomicUsize>,
    /// User toggle (model picker): when false, spawns skip --mmproj so
    /// vision-capable models run text-only.
    pub vision_enabled: bool,
    /// User toggle (model picker, off by default): when true and the
    /// loaded GGUF ships an MTP/NextN draft head or a dflash-* companion
    /// sits next to it, spawns add speculative-decoding args.
    pub mtp_enabled: bool,
    /// GGUF-embedded chat template, read lazily once per client. Drives
    /// thinking-effort kwargs (reasoning_effort) per request.
    pub chat_template: std::sync::OnceLock<Option<String>>,
    /// Cached /props-derived capabilities. get_server_capabilities used to
    /// refetch + reparse the whole /props payload (incl. the chat template)
    /// on EVERY generation — including every tool-loop iteration. Props are
    /// stable for a given server+model, so cache them; cleared on spawn.
    pub capabilities_cache: Arc<TokioMutex<Option<ModelCapabilitiesDetailed>>>,
    /// Canonical path of the model the tracked llama-server child was
    /// spawned for. Lets a retry ADOPT an in-flight spawn (health poll
    /// only) instead of killing a server that is still legitimately
    /// loading — critical for multi-GB models whose load outlives the
    /// readiness deadline.
    pub loading_target: Arc<TokioMutex<Option<String>>>,
    /// File-based vision detection (GGUF arch + mmproj candidates).
    /// detect_vision() reads GGUF headers and scans the models directory —
    /// far too expensive to run on every get_filtered_tools call (once
    /// per message AND once per generation). model_path never changes on
    /// a live client, so the result is cached until the next spawn.
    pub vision_cache: Arc<std::sync::Mutex<Option<crate::vision::VisionDetection>>>,
    /// Same for media (image/video/audio) capabilities: derived from the
    /// mmproj's clip encoder keys — cached alongside vision_cache.
    pub media_cache: Arc<std::sync::Mutex<Option<crate::vision::MediaCapabilities>>>,
}

/// Origins allowed to call llama-server cross-origin. Bare `localhost`
/// would enable llama.cpp's restrictive same-origin mode and reject the
/// dev frontend (http://localhost:1420) and the Tauri webview origins.
pub(crate) const LLAMA_CORS_ORIGINS: &str = "http://localhost:1420,http://127.0.0.1:1420,http://localhost,http://127.0.0.1,tauri://localhost,http://tauri.localhost,https://tauri.localhost";

/// llama.cpp args implementing an Auralyne fit plan: llama.cpp's own
/// --fit is disabled and explicit device/layer placement is pinned
/// instead, so Auralyne alone decides context size and GPU offload.
pub(crate) fn managed_fit_args(
    fit: &crate::gpu::fit::FitComputation,
    supports_moe_cache: bool,
    supports_moe_host: bool,
) -> Vec<String> {
    if fit.cpu_only {
        return Vec::new();
    }
    let mut a = vec!["--fit".to_string(), "off".to_string()];
    if !fit.device_names.is_empty() {
        a.push("--device".to_string());
        a.push(fit.device_names.join(","));
        a.push("--split-mode".to_string());
        a.push("layer".to_string());
        if fit.device_names.len() > 1 {
            a.push("--tensor-split".to_string());
            a.push(
                fit.tensor_split
                    .iter()
                    .map(|f| format!("{:.4}", f))
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
    }
    // MoE plan: the first N layers keep their expert weights in CPU RAM
    // (--n-cpu-moe), everything else follows the GPU layer offload.
    if fit.n_cpu_moe > 0 {
        a.push("--n-cpu-moe".to_string());
        a.push(fit.n_cpu_moe.to_string());
        if supports_moe_cache && fit.moe_cache_mib > 0 {
            a.push("--moe-cache-mib".to_string());
            a.push(fit.moe_cache_mib.to_string());
            if supports_moe_host && fit.moe_cache_host_mib > 0 {
                a.push("--moe-cache-host-mib".to_string());
                a.push(fit.moe_cache_host_mib.to_string());
            }
        }
    }
    a
}

/// Executable name of the llama.cpp server on this platform.
pub(crate) fn llama_server_binary_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// Locate the llama-server binary: directly in `llama_path` or in the
/// CMake output directories (`build/bin`, `build`). Returns `None` when
/// the binary is absent — callers must surface that as an explicit error.
pub(crate) fn find_llama_server(llama_path: &std::path::Path) -> Option<PathBuf> {
    let name = llama_server_binary_name();
    [
        llama_path.join(name),
        llama_path.join("build").join("bin").join(name),
        llama_path.join("build").join(name),
    ]
    .into_iter()
    .find(|p| p.is_file())
}






/// RAII guard that decrements `LlamaClient::in_flight` when the request
/// future completes, errors, or is dropped (including cancellation), so the
/// idle watchdog never stops llama-server mid-generation. Dropping also
/// refreshes `last_activity`: on slow machines a single request can run far
/// longer than the idle timeout, so without this the watchdog would see a
/// stale timestamp the moment `in_flight` reaches 0 between tool iterations
/// and kill the server in the middle of an agentic task.
pub(crate) struct InFlightGuard {
    pub counter: Arc<std::sync::atomic::AtomicUsize>,
    pub activity: Arc<std::sync::Mutex<std::time::Instant>>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.counter
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut last) = self.activity.lock() {
            *last = std::time::Instant::now();
        }
    }
}

impl LlamaClient {
    /// Record server activity for the idle watchdog.
    pub fn touch_activity(&self) {
        if let Ok(mut last) = self.last_activity.lock() {
            *last = std::time::Instant::now();
        }
    }

    /// Mark the start of an inference request: bumps the in-flight counter
    /// (kept until the returned guard drops) and refreshes last activity.
    /// Also used to pin the server for a whole agentic turn (tool calls,
    /// ask_user waits) via `send_message`/`regenerate_message`.
    pub(crate) fn begin_inference(&self) -> InFlightGuard {
        self.in_flight
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.touch_activity();
        InFlightGuard {
            counter: Arc::clone(&self.in_flight),
            activity: Arc::clone(&self.last_activity),
        }
    }


    /// Get the context length of the currently loaded model
    pub fn get_context_length(&self) -> usize {
        self.effective_ctx()
    }

    /// Context the running (or next) llama-server was actually spawned
    /// with. The fit engine may reduce it below the configured value, so
    /// every server-facing check must use this, not config.context_length.
    pub fn effective_ctx(&self) -> usize {
        self.spawn_ctx_size.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn new(
        host: String,
        port: u16,
        llama_path: PathBuf,
        model_path: PathBuf,
        config: ModelConfig,
        params: InferenceParams,
        _quantization: Quantization,
    ) -> Self {
        println!(
            "[TRACE CONTEXT] LlamaClient::new - received config.context_length = {}",
            config.context_length
        );
        // Generate a random API key for local security
        let api_key = format!(
            "auralyne_{}",
            uuid::Uuid::new_v4().to_string().replace("-", "")
        );
        println!("[LLAMA] Generated API key for local authentication");
        let perf_config = PerformanceConfig::auto_mode();
        println!("[PERF] Using performance mode: {:?}", perf_config.mode);
        println!("[PERF] GPU layers: {}", perf_config.n_gpu_layers);
        println!("[PERF] Batch size: {}", perf_config.batch_size);
        println!("[PERF] Flash Attention: {}", perf_config.flash_attn);
        let gpu_layers = perf_config.n_gpu_layers;
        let spawn_ctx = config.context_length;
        Self {
            client: Client::new(),
            base_url: format!("http://{}:{}", host, port),
            llama_path,
            model_path,
            server_process: Arc::new(TokioMutex::new(None)),
            config,
            params,
            perf_config,
            cpu_threads: detect_cpu_threads(),
            gpu_layers,
            api_key,
            tool_registry: Arc::new(Mutex::new(ToolRegistry::new())),
            generation_stats: Arc::new(TokioMutex::new(None)),
            runtime_stats: Arc::new(TokioMutex::new(crate::system::LlamaRuntimeStats::default())),
            last_activity: Arc::new(std::sync::Mutex::new(std::time::Instant::now())),
            in_flight: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            gpu_placement: None,
            server_start_lock: Arc::new(TokioMutex::new(())),
            fit_disabled: false,
            fit_ctx_locked: false,
            fit_ngl_locked: false,
            spawn_ctx_size: Arc::new(std::sync::atomic::AtomicUsize::new(spawn_ctx)),
            last_fit: Arc::new(TokioMutex::new(None)),
            fit_budget_milli: Arc::new(std::sync::atomic::AtomicU32::new(1000)),
            oom_ctx_cap: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            vision_enabled: true,
            mtp_enabled: false,
            chat_template: std::sync::OnceLock::new(),
            capabilities_cache: Arc::new(TokioMutex::new(None)),
            loading_target: Arc::new(TokioMutex::new(None)),
            vision_cache: Arc::new(std::sync::Mutex::new(None)),
            media_cache: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// Set the GPU placement applied the next time llama-server spawns.
    /// Pass None to restore llama.cpp defaults.
    pub fn set_gpu_placement(&mut self, placement: Option<crate::gpu::GpuPlacement>) {
        self.gpu_placement = placement;
    }

    /// Resolve the configured GPU placement against the GPUs currently
    /// visible to llama.cpp. Resolution issues are logged, not fatal —
    /// llama.cpp --fit / its own defaults remain the fallback.
    pub(crate) fn resolve_gpu_placement(&self) -> Option<crate::gpu::allocation::ResolvedPlacement> {
        let placement = self.gpu_placement.as_ref()?;
        let devices = crate::gpu::detection::detect_devices(Some(&self.llama_path));
        let (resolved, errors) = crate::gpu::allocation::resolve(placement, &devices);
        for e in &errors {
            println!("[GPU] placement issue: {}", e);
        }
        if resolved.device_names.is_empty() && placement.mode == crate::gpu::PlacementMode::Devices
        {
            println!("[GPU] no usable llama.cpp device for selected GPUs - falling back to auto");
        }
        Some(resolved)
    }

    /// Auralyne-managed GPU fit: compute our own context/layer plan
    /// instead of relying on llama.cpp --fit. Returns None when an
    /// explicit GPU placement is configured or the user declined
    /// auto-fit — llama.cpp defaults apply in both cases.
    pub(crate) fn compute_managed_fit(
        &self,
        model_path_abs: &std::path::Path,
        mmproj_sel: Option<&crate::vision::mmproj::MmprojCandidate>,
        draft_sel: Option<&crate::models::draft::DraftFile>,
    ) -> Option<crate::gpu::fit::FitComputation> {
        self.compute_managed_fit_for(&self.llama_path, model_path_abs, mmproj_sel, draft_sel)
    }

    /// Fit computed against a specific runtime dir — device detection
    /// probes that build's `--list-devices`, so per-model runtime
    /// selection (custom ROCm vs managed Vulkan) gets correct device
    /// names in the plan.
    pub(crate) fn compute_managed_fit_for(
        &self,
        llama_dir: &std::path::Path,
        model_path_abs: &std::path::Path,
        mmproj_sel: Option<&crate::vision::mmproj::MmprojCandidate>,
        draft_sel: Option<&crate::models::draft::DraftFile>,
    ) -> Option<crate::gpu::fit::FitComputation> {
        if self.gpu_placement.is_some() || self.fit_disabled {
            return None;
        }
        let devices = crate::gpu::detection::detect_devices(Some(llama_dir));
        Some(crate::gpu::fit::compute(&crate::gpu::fit::FitRequest {
            model_path: model_path_abs.to_path_buf(),
            mmproj_path: mmproj_sel.map(|m| m.path.clone()),
            draft_path: draft_sel.map(|d| d.path.clone()),
            requested_ctx: self.config.context_length,
            cache_type_k: self.perf_config.cache_type_k.clone(),
            cache_type_v: self.perf_config.cache_type_v.clone(),
            devices,
            ctx_locked: self.fit_ctx_locked,
            ngl_locked: if self.fit_ngl_locked && self.gpu_layers >= 0 {
                Some(self.gpu_layers)
            } else {
                None
            },
            budget_milli: self
                .fit_budget_milli
                .load(std::sync::atomic::Ordering::Relaxed),
        }))
    }

    /// Fit plan computed during the most recent spawn (None when the
    /// managed fit engine did not run or no spawn happened yet).
    pub async fn last_fit_report(&self) -> Option<crate::gpu::fit::FitComputation> {
        self.last_fit.lock().await.clone()
    }

    pub fn new_with_settings(
        host: String,
        port: u16,
        llama_path: PathBuf,
        model_path: PathBuf,
        config: ModelConfig,
        params: InferenceParams,
        quantization: Quantization,
        model_settings: Option<ModelSettings>,
    ) -> Self {
        let mut client = Self::new(
            host,
            port,
            llama_path,
            model_path,
            config,
            params,
            quantization,
        );

        // Apply model settings if provided
        if let Some(settings) = model_settings {
            client.apply_model_settings(&settings);
            // Manual settings take priority over the fit engine: a pinned
            // context or layer count is never auto-adjusted. gpu_layers
            // >= 90 is the "all layers" sentinel written by the marketplace
            // download path, not a manual pin.
            client.fit_ctx_locked = settings.context_size > 0;
            client.fit_ngl_locked = settings.gpu_layers >= 0 && settings.gpu_layers < 90;
            client.fit_disabled = settings.fit_disabled;
        }

        client.generation_stats = Arc::new(TokioMutex::new(None));
        client
    }

    pub fn update_config(&mut self, context_length: usize) {
        println!(
            "[LlamaClient] Updating internal config.context_length from {} to {}",
            self.config.context_length, context_length
        );
        self.config.context_length = context_length;
        self.perf_config.ctx_size = context_length;
        // context_length == 0 means Auto: the managed fit computes the
        // real n_ctx during the respawn below — keep reporting the
        // previous spawn's ctx until then instead of zeroing the budget.
        if context_length > 0 {
            self.spawn_ctx_size
                .store(context_length, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Apply a new context length and reload llama-server when it changed.
    /// Returns true when the server was reloaded.
    pub async fn apply_context_length(&mut self, context_length: usize) -> Result<bool> {
        let old = self.config.context_length;
        if old == context_length {
            return Ok(false);
        }
        println!(
            "[LlamaClient] Applying context length {} -> {}, reloading llama-server",
            old, context_length
        );
        self.update_config(context_length);
        self.stop_server().await?;
        let model_name = self
            .model_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        self.start_server_monitored(&model_name).await?;
        Ok(true)
    }

    pub(crate) fn apply_model_settings(&mut self, settings: &ModelSettings) {
        println!("[LlamaClient] Applying model settings: context_size={}, temp={}, top_p={}, top_k={}, min_p={}, repeat_penalty={}, gpu_layers={}, batch_size={}, micro_batch_size={}, flash_attention={}, threads={}",
            settings.context_size, settings.temperature, settings.top_p, settings.top_k, settings.min_p,
            settings.repeat_penalty, settings.gpu_layers, settings.batch_size, settings.micro_batch_size,
            settings.flash_attention, settings.threads);

        // Snapshot current values to log every change as old -> new
        macro_rules! diff {
            ($name:literal, $old:expr, $new:expr) => {
                if $old != $new {
                    println!("[SETTINGS] {}: {:?} -> {:?}", $name, $old, $new);
                }
            };
        }
        let old_params = self.params.clone();
        let old_perf = self.perf_config.clone();
        let old_ctx = self.config.context_length;
        let old_gpu_layers = self.gpu_layers;
        let old_cpu_threads = self.cpu_threads;

        if settings.context_size > 0 {
            self.config.context_length = settings.context_size as usize;
        } else {
            println!(
                "[LlamaClient] WARNING: invalid context_size {}, keeping {}",
                settings.context_size, self.config.context_length
            );
        }

        self.params.apply_model_settings(settings);
        self.perf_config.apply_model_settings(settings);
        self.gpu_layers = settings.gpu_layers;
        self.cpu_threads = if settings.threads > 0 {
            settings.threads as usize
        } else {
            detect_cpu_threads()
        };

        // Log each parameter that actually changed
        diff!(
            "temperature",
            old_params.temperature,
            self.params.temperature
        );
        diff!("top_p", old_params.top_p, self.params.top_p);
        diff!("top_k", old_params.top_k, self.params.top_k);
        diff!("min_p", old_params.min_p, self.params.min_p);
        diff!(
            "presence_penalty",
            old_params.presence_penalty,
            self.params.presence_penalty
        );
        diff!(
            "repeat_penalty",
            old_params.repeat_penalty,
            self.params.repeat_penalty
        );
        diff!(
            "repeat_last_n",
            old_params.repeat_last_n,
            self.params.repeat_last_n
        );
        diff!("max_tokens", old_params.max_tokens, self.params.max_tokens);
        diff!("seed", old_params.seed, self.params.seed);
        diff!(
            "stop_sequences",
            old_params.stop_sequences,
            self.params.stop_sequences
        );
        diff!("ctx_size", old_perf.ctx_size, self.perf_config.ctx_size);
        diff!(
            "n_gpu_layers",
            old_perf.n_gpu_layers,
            self.perf_config.n_gpu_layers
        );
        diff!(
            "batch_size",
            old_perf.batch_size,
            self.perf_config.batch_size
        );
        diff!(
            "ubatch_size",
            old_perf.ubatch_size,
            self.perf_config.ubatch_size
        );
        diff!("threads", old_perf.threads, self.perf_config.threads);
        diff!(
            "threads_batch",
            old_perf.threads_batch,
            self.perf_config.threads_batch
        );
        diff!(
            "flash_attn",
            old_perf.flash_attn,
            self.perf_config.flash_attn
        );
        diff!(
            "cache_type_k",
            old_perf.cache_type_k,
            self.perf_config.cache_type_k
        );
        diff!(
            "cache_type_v",
            old_perf.cache_type_v,
            self.perf_config.cache_type_v
        );
        diff!("gpu_layers", old_gpu_layers, self.gpu_layers);
        diff!("cpu_threads", old_cpu_threads, self.cpu_threads);
        diff!(
            "context_length (config)",
            old_ctx,
            self.config.context_length
        );
    }


    pub async fn update_runtime_settings(
        &mut self,
        settings: &ModelSettings,
        effective_ctx: Option<usize>,
    ) -> Result<bool> {
        println!(
            "[LlamaClient] Updating runtime settings: context_size={}, temp={}",
            settings.context_size, settings.temperature
        );

        let old_context_length = self.config.context_length;
        let old_gpu_layers = self.gpu_layers;
        let old_perf_config = self.perf_config.clone();

        self.apply_model_settings(settings);

        // context_size = 0 means "inherit global default": apply the resolved value
        if settings.context_size <= 0 {
            if let Some(ctx) = effective_ctx {
                self.config.context_length = ctx;
                self.perf_config.ctx_size = ctx;
            }
        }

        let reload_required = self.config.context_length != old_context_length
            || self.gpu_layers != old_gpu_layers
            || self.perf_config.ctx_size != old_perf_config.ctx_size
            || self.perf_config.n_gpu_layers != old_perf_config.n_gpu_layers
            || self.perf_config.batch_size != old_perf_config.batch_size
            || self.perf_config.ubatch_size != old_perf_config.ubatch_size
            || self.perf_config.threads != old_perf_config.threads
            || self.perf_config.threads_batch != old_perf_config.threads_batch
            || self.perf_config.flash_attn != old_perf_config.flash_attn
            || self.perf_config.cache_type_k != old_perf_config.cache_type_k
            || self.perf_config.cache_type_v != old_perf_config.cache_type_v;

        if reload_required {
            // llama-server boots lazily: if it is currently stopped, just keep
            // the new settings — the next ensure_server_running will spawn it
            // with this configuration. No need to wake it up now.
            if !self.health_check().await.unwrap_or(false) {
                println!(
                    "[LlamaClient] Server is stopped - settings updated, will apply on next lazy start"
                );
                return Ok(false);
            }
            println!("[LlamaClient] Server-affecting settings changed, reloading llama-server");
            self.stop_server().await?;
            let model_name = self
                .model_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
            self.start_server_monitored(&model_name).await?;
        } else {
            println!("[LlamaClient] Only generation params changed, no server reload required");
        }

        Ok(reload_required)
    }
}
