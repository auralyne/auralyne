use super::*;
use std::path::Path;

impl LlamaClient {

    /// Start server with process monitoring to detect early termination
    /// Serialized entry point — see [`Self::start_server`].
    pub async fn start_server_monitored(&self, model_name: &str) -> Result<()> {
        println!("[LLAMA] start_server_monitored enter model={}", model_name);
        let _guard = self.server_start_lock.lock().await;
        println!("[LLAMA] server_start_lock acquired model={}", model_name);
        self.fit_budget_milli
            .store(1000, std::sync::atomic::Ordering::Relaxed);
        self.start_server_monitored_inner(model_name, 0, None).await
    }

    pub(crate) async fn start_server_monitored_inner(
        &self,
        model_name: &str,
        oom_retries: u32,
        fallback_device_override: Option<String>,
    ) -> Result<()> {
        // Reset runtime stats: each server start is a new session
        {
            let mut stats = self.runtime_stats.lock().await;
            *stats = crate::system::LlamaRuntimeStats::default();
        }
        // /props-derived capabilities may differ across spawns (runtime
        // swap, mmproj attach) — drop the cached parse.
        *self.capabilities_cache.lock().await = None;
        // mmproj attach/detach also changes file-based vision/media
        // detection — drop those caches too.
        *self.vision_cache.lock().unwrap() = None;
        *self.media_cache.lock().unwrap() = None;

        let model_path_abs = crate::paths::fs_friendly(
            &std::fs::canonicalize(&self.model_path).unwrap_or_else(|_| self.model_path.clone()),
        );

        // Per-model runtime selection: a custom runtime override (e.g. a
        // self-built ROCm/HIP llama.cpp for GPUs ggml-org binaries don't
        // support) replaces the managed runtime for the whole session —
        // but ROCm builds cannot map host memory for the MoE expert
        // cache, so models whose fit plan keeps expert weights in CPU RAM
        // decode several times faster on the managed Vulkan runtime.
        // Probe the fit once against the custom build; when it plans MoE
        // CPU offload and a managed runtime exists, spawn that instead.
        let mut runtime_dir = self.llama_path.clone();
        if let Some(mdir) = crate::runtime::manager()
            .filter(|m| m.is_custom())
            .and_then(|m| m.managed_active_dir())
        {
            if mdir != runtime_dir {
                if let Some(pre) = self.compute_managed_fit_for(
                    &runtime_dir,
                    &model_path_abs,
                    None,
                    None,
                ) {
                    if pre.n_cpu_moe > 0 && pre.moe_cache_mib > 0 {
                        let msg = format!(
                            "[RUNTIME] model needs MoE CPU offload (n_cpu_moe={}, cache={}MiB) — using managed runtime {} instead of custom {}",
                            pre.n_cpu_moe,
                            pre.moe_cache_mib,
                            mdir.display(),
                            runtime_dir.display()
                        );
                        println!("{}", msg);
                        crate::logging::log_info_backend(&msg);
                        runtime_dir = mdir;
                    }
                }
            }
        }

        let mut server_path = find_llama_server(&runtime_dir).ok_or_else(|| {
            anyhow::anyhow!(
                "{} not found in {:?} (or build/bin, build)",
                llama_server_binary_name(),
                runtime_dir
            )
        })?;

        if !server_path.exists() {
            return Err(anyhow::anyhow!(
                "{} not found at {:?}",
                llama_server_binary_name(),
                server_path
            ));
        }

        let mut server_path_abs = crate::paths::fs_friendly(
            &std::fs::canonicalize(&server_path).unwrap_or_else(|_| server_path.clone()),
        );

        println!("[LLAMA] Starting model: {}", model_name);
        println!("[LLAMA] Executable: {}", server_path_abs.display());
        println!("[LLAMA] Model: {}", model_path_abs.display());

        // Readiness deadline scales with model size. A fixed 60 s cap used
        // to fail large GGUFs (e.g. a 30 GB sharded MoE on modest
        // hardware) while llama-server was still legitimately loading —
        // the process kept running in the background but the UI already
        // showed "Something went wrong". Budget ~80 MiB/s of effective
        // load (disk + dequant + offload), floored at 2 min and capped at
        // 15 min so a wedged server still fails instead of hanging forever.
        let model_bytes = crate::gpu::allocation::model_total_bytes(&model_path_abs);
        let ready_secs = ((model_bytes / (80 * 1024 * 1024)).max(120)).min(900);

        // Adopt an in-flight spawn for the SAME model instead of killing
        // it: after a readiness timeout the child keeps loading, and a
        // retry used to stop_server() it and restart from zero — minutes
        // of progress lost on every big-model load.
        let target_key = model_path_abs.display().to_string().to_lowercase();
        let adopt_loading = {
            let mut proc_guard = self.server_process.lock().await;
            let alive = match proc_guard.as_mut() {
                Some(c) => matches!(c.try_wait(), Ok(None)),
                None => false,
            };
            drop(proc_guard);
            alive
                && self
                    .loading_target
                    .lock()
                    .await
                    .as_deref()
                    .map(|t| t.eq_ignore_ascii_case(&target_key))
                    .unwrap_or(false)
        };
        if adopt_loading {
            println!(
                "[LLAMA] In-flight spawn for this model still running - waiting instead of restarting"
            );
            return self
                .wait_for_server_ready(
                    model_name,
                    ready_secs,
                    oom_retries,
                    false,
                    None,
                    None,
                    None,
                    Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    Arc::new(TokioMutex::new(false)),
                    Arc::new(TokioMutex::new(Vec::new())),
                    None,
                )
                .await;
        }

        // Fast kill any existing llama-server process — also frees VRAM so
        // the fit computation below sees the real free GPU memory.
        println!("[LLAMA] pre-spawn: stopping existing server");
        self.stop_server().await.ok();
        println!("[LLAMA] pre-spawn: stop done");

        let mut ctx_size = self.config.context_length;
        // Honor the model's own trained context: never spawn n_ctx above
        // the GGUF's n_ctx_train. The "max supported" tier sends a huge
        // sentinel (>= 1_000_000_000) which resolves to the model max;
        // smaller picks are clamped the same way (500k request on a
        // 128k model effectively runs 128k).
        let model_max_ctx = crate::models::gguf_meta::read_info(&model_path_abs)
            .and_then(|i| i.context_length)
            .map(|c| c as usize)
            .filter(|c| *c > 0);
        if let Some(model_max) = model_max_ctx {
            ctx_size = if ctx_size >= 1_000_000_000 {
                model_max
            } else {
                ctx_size.min(model_max)
            };
            if ctx_size != self.config.context_length {
                println!(
                    "[LLAMA] Context clamped to model max: requested {} -> {} (GGUF n_ctx_train)",
                    self.config.context_length, ctx_size
                );
            }
        }
        // context_length == 0 = Auto with no managed fit plan (manual GPU
        // placement or fit declined): fall back to the model max clamped
        // to the auto range instead of spawning --ctx-size 0.
        if ctx_size == 0 {
            ctx_size = model_max_ctx
                .unwrap_or(crate::gpu::fit::MAX_FIT_CTX)
                .clamp(
                    crate::gpu::fit::MIN_FIT_CTX,
                    crate::gpu::fit::MAX_FIT_CTX,
                );
            println!("[LLAMA] Auto context (no managed fit): using {}", ctx_size);
        }
        let gpu_layers_str = if self.gpu_layers == -1 {
            "all (auto)".to_string()
        } else {
            self.gpu_layers.to_string()
        };
        println!("[LLAMA] GPU layers setting: {}", gpu_layers_str);

        // GPU Manager: resolve the per-model placement into llama.cpp args.
        // effective_ngl overrides --n-gpu-layers (0 for CPU-only, explicit
        // layer count for manual device placements, -1 auto otherwise).
        let gpu_resolved = self.resolve_gpu_placement();
        let mut effective_ngl = gpu_resolved
            .as_ref()
            .map(|r| match r.mode {
                crate::gpu::PlacementMode::CpuOnly => 0,
                crate::gpu::PlacementMode::Devices => r.gpu_layers,
                crate::gpu::PlacementMode::Auto => self.gpu_layers,
            })
            .unwrap_or(self.gpu_layers);

        // mmproj selection feeds both the fit computation (its VRAM cost)
        // and the spawn args below. The picker "Vision" toggle disables
        // it: vision-capable models then spawn text-only.
        let mmproj_sel = if self.vision_enabled {
            crate::vision::mmproj::select_mmproj(&model_path_abs, None)
        } else {
            None
        };

        // Speculative decoding capability probe:
        //   1. Embedded NextN/MTP head (zero extra VRAM, exact verification).
        //   2. External draft head (dflash-*.gguf…) next to the model —
        //      only considered when no embedded MTP head is available, so a
        //      multi-GB external draft never steals VRAM from a model that
        //      already has built-in MTP.
        let has_embedded_mtp = self.mtp_enabled
            && crate::models::gguf_meta::read_nextn_predict_layers(&model_path_abs)
                .unwrap_or(0)
                > 0
            && server_supports_flags(&server_path_abs, &["--spec-type", "draft-mtp"]);
        let draft_sel = if self.mtp_enabled && !has_embedded_mtp {
            crate::models::draft::select_draft(&model_path_abs)
        } else {
            None
        };
        let mut draft_args = draft_sel
            .as_ref()
            .and_then(|d| d.launch_args(&server_path_abs));

        // Ordered runtime fallback: besides the incumbent runtime, other
        // usable builds are candidates — the managed active dir (when the
        // session runs a custom/legacy path) and self-contained third-party
        // builds auto-detected under ~/.unsloth (Unsloth ROCm ships the
        // full HIP runtime, unlike ggml-org win-rocm zips which need a
        // host ROCm install). Each candidate's fit plan is computed
        // against ITS OWN --list-devices, so a ROCm build that would
        // spill weights to CPU loses to a Vulkan build that fits — and
        // vice versa. The incumbent wins exact ties so a working setup
        // is never swapped for an equivalent one.
        let mut runtime_candidates: Vec<PathBuf> = vec![runtime_dir.clone()];
        {
            let mgr = crate::runtime::manager();
            if let Some(mdir) = mgr.and_then(|m| m.managed_active_dir()) {
                if !runtime_candidates.iter().any(|d| d == &mdir) {
                    runtime_candidates.push(mdir);
                }
            }
            for d in crate::runtime::unsloth::rocm_dirs() {
                if !runtime_candidates.iter().any(|x| x == d) {
                    runtime_candidates.push(d.clone());
                }
            }
        }
        // Fit plan produced by the execution planner for the CHOSEN
        // runtime — reused below instead of recomputing (its device
        // probes are per-binary and already paid for during scoring).
        let mut planned_fit: Option<crate::gpu::fit::FitComputation> = None;
        if runtime_candidates.len() > 1
            && self.gpu_placement.is_none()
            && !self.fit_disabled
        {
            // Execution planner: scores every candidate runtime by the
            // fit plan computed against ITS OWN devices, applies the
            // arch-aware family order and the incumbent displacement
            // margin, and returns the spawn runtime + its fit plan.
            let incumbent_dir = runtime_dir.clone();
            let base_order = crate::runtime::manager()
                .map(|m| m.preferred_backends().to_vec())
                .unwrap_or_else(|| vec!["vulkan".into(), "cpu".into()]);
            let draft_for_fit = draft_sel.as_ref().filter(|_| draft_args.is_some());
            if let Some(plan) = crate::gpu::planner::evaluate(
                &runtime_candidates,
                &incumbent_dir,
                &base_order,
                |d| {
                    self.compute_managed_fit_for(
                        d,
                        &model_path_abs,
                        mmproj_sel.as_ref(),
                        draft_for_fit,
                    )
                },
                |d| {
                    // Measured decode tok/s for this candidate's own
                    // (gpu, runtime binary, arch, size) triple — feeds
                    // tie-breaks and the >=25% displacement rule.
                    let devices = crate::gpu::detection::detect_devices(Some(d));
                    let weights =
                        crate::gpu::allocation::model_total_bytes(&model_path_abs);
                    let server = find_llama_server(d)?;
                    crate::gpu::perf_cache::key_for(
                        &devices,
                        &server,
                        &model_path_abs,
                        weights,
                    )
                    .and_then(|k| crate::gpu::perf_cache::lookup(&k))
                },
            ) {
                for line in &plan.candidate_trace {
                    crate::logging::log_info_backend(&format!("[RUNTIME] candidate {}", line));
                }
                if plan.runtime_dir != runtime_dir {
                    let msg = format!(
                        "[RUNTIME] fit-based runtime pick: {} -> {} (backend {})",
                        runtime_dir.display(),
                        plan.runtime_dir.display(),
                        plan.backend_family
                    );
                    println!("{}", msg);
                    crate::logging::log_info_backend(&msg);
                    runtime_dir = plan.runtime_dir;
                    server_path = find_llama_server(&runtime_dir).ok_or_else(|| {
                        anyhow::anyhow!("llama-server not found in {:?}", runtime_dir)
                    })?;
                    server_path_abs = crate::paths::fs_friendly(
                        &std::fs::canonicalize(&server_path)
                            .unwrap_or_else(|_| server_path.clone()),
                    );
                    // Spec-type support is per-binary — re-probe draft args
                    // against the newly chosen runtime.
                    draft_args = draft_sel
                        .as_ref()
                        .and_then(|d| d.launch_args(&server_path_abs));
                }
                planned_fit = Some(plan.fit);
            }
        }

        // If an external draft head is large enough to force partial CPU
        // offload (while the model itself could stay closer to full GPU),
        // drop the draft automatically so it doesn't destroy prompt/decode
        // speed on VRAM-constrained GPUs.
        if let Some(ref d) = draft_sel {
            if draft_args.is_some() {
                if let Some(fit_with_draft) = self.compute_managed_fit_for(
                    &runtime_dir,
                    &model_path_abs,
                    mmproj_sel.as_ref(),
                    Some(d),
                ) {
                    if fit_with_draft.partial_offload || fit_with_draft.n_cpu_moe > 0 {
                        if let Some(fit_without_draft) = self.compute_managed_fit_for(
                            &runtime_dir,
                            &model_path_abs,
                            mmproj_sel.as_ref(),
                            None,
                        ) {
                            if fit_without_draft.fits_on_gpu
                                || fit_without_draft.gpu_layers > fit_with_draft.gpu_layers
                            {
                                println!(
                                    "[MTP] Skipping external draft {} ({:.2} GiB): would force extra offload on this GPU",
                                    d.file_name,
                                    d.size_bytes as f64 / 1073741824.0
                                );
                                draft_args = None;
                            }
                        }
                    }
                }
            }
        }

        // Auralyne-managed fit: no explicit GPU placement and the user has
        // not declined auto-fit -> compute our own context/layer plan and
        // disable llama.cpp --fit.
        println!("[LLAMA] pre-spawn: computing managed fit");
        let mut fit_args: Vec<String> = Vec::new();
        let mut active_device: Option<String> = None;
        let mut moe_cpu_offload = false;
        let mut kv_type_k = self.perf_config.cache_type_k.clone();
        let mut kv_type_v = self.perf_config.cache_type_v.clone();
        if let Some(mut fit) = planned_fit.or_else(|| {
            self.compute_managed_fit_for(
                &runtime_dir,
                &model_path_abs,
                mmproj_sel.as_ref(),
                draft_sel.as_ref().filter(|_| draft_args.is_some()),
            )
        }) {
            if let Some(ref ov) = fallback_device_override {
                println!("[GPU] Applying backend fallback override: {}", ov);
                fit.device_names = vec![ov.clone()];
                fit.tensor_split.clear();
            }
            let fit_line = format!(
                "[FIT] ctx {} -> {}, gpu_layers {}, budget={:.1}GiB weights={:.1}GiB kv={:.1}GiB, fits_on_gpu={}, partial={}, cpu_moe_layers={}, moe_cache_mib={}, needs_fit={}",
                self.config.context_length,
                fit.ctx_size,
                fit.gpu_layers,
                fit.budget_bytes as f64 / 1073741824.0,
                (fit.weights_bytes + fit.mmproj_bytes) as f64 / 1073741824.0,
                fit.kv_bytes as f64 / 1073741824.0,
                fit.fits_on_gpu,
                fit.partial_offload,
                fit.n_cpu_moe,
                fit.moe_cache_mib,
                fit.needs_fit
            );
            println!("{}", fit_line);
            crate::logging::log_info_backend(&fit_line);
            if !fit.lever_trace.is_empty() {
                let trace_line = format!(
                    "[FIT] levers: {} | arch={} perf={}/{}",
                    fit.lever_trace.join(" | "),
                    fit.arch_class,
                    fit.perf_class,
                    fit.perf_note
                );
                println!("{}", trace_line);
                crate::logging::log_info_backend(&trace_line);
            }
            ctx_size = fit.ctx_size;
            effective_ngl = fit.gpu_layers;
            active_device = fit.device_names.first().cloned();
            let supports_moe_cache = fit.n_cpu_moe > 0
                && fit.moe_cache_mib > 0
                && server_supports_flags(&server_path_abs, &["--moe-cache-mib"]);
            let supports_moe_host = supports_moe_cache
                && fit.moe_cache_host_mib > 0
                && server_supports_flags(&server_path_abs, &["--moe-cache-host-mib"]);
            fit_args = managed_fit_args(&fit, supports_moe_cache, supports_moe_host);
            // KV cache type override from the fit plan (empty = inherit
            // perf_config): tight offload plans downshift to q4_0 so the
            // KV stays VRAM-resident instead of paging to host RAM.
            if !fit.cache_type_k.is_empty() {
                kv_type_k = fit.cache_type_k.clone();
                kv_type_v = fit.cache_type_v.clone();
                println!(
                    "[FIT] KV cache downshift: {} / {} (fit plan)",
                    kv_type_k, kv_type_v
                );
            }
            moe_cpu_offload = fit.n_cpu_moe > 0 && fit.moe_cache_mib > 0;
            *self.last_fit.lock().await = Some(fit);
        }
        println!("[LLAMA] pre-spawn: fit done");
        // Learned ceiling from a previous KV-cache OOM on this model: the
        // KV buffers scale with ctx, so retrying at the same size would
        // just fail again (and each failure costs a full model load).
        let ctx_cap = self.oom_ctx_cap.load(std::sync::atomic::Ordering::Relaxed);
        if ctx_cap > 0 && ctx_size > ctx_cap {
            println!(
                "[LLAMA] ctx capped at {} (learned from a KV-cache OOM; requested {})",
                ctx_cap, ctx_size
            );
            ctx_size = ctx_cap;
        }
        self.spawn_ctx_size
            .store(ctx_size, std::sync::atomic::Ordering::Relaxed);
        let ctx_size_arg = ctx_size.to_string();

        // MoE CPU-offload decode is bottlenecked by CPU expert matmuls:
        // on small-core CPUs oversubscribing ~1.5x the logical thread
        // count measurably beats the default (bench on a 6c/12t Ryzen:
        // 18-24 threads ~22 t/s vs 12 threads ~15 t/s). Only the untouched
        // default is boosted — an explicit user thread count always wins.
        let logical_threads = detect_cpu_threads();
        let boost_threads = |t: usize| {
            if moe_cpu_offload && t == logical_threads {
                (t * 3 / 2).min(32).max(t)
            } else {
                t
            }
        };
        let spawn_threads = boost_threads(self.perf_config.threads);
        let spawn_threads_batch = boost_threads(self.perf_config.threads_batch);
        if spawn_threads != self.perf_config.threads
            || spawn_threads_batch != self.perf_config.threads_batch
        {
            println!(
                "[FIT] MoE CPU offload: threads {} -> {}, threads-batch {} -> {}",
                self.perf_config.threads,
                spawn_threads,
                self.perf_config.threads_batch,
                spawn_threads_batch
            );
        }

        let args = vec![
            "--model".to_string(),
            model_path_abs.display().to_string(),
            "--host".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            "8080".to_string(),
            "--cors-origins".to_string(),
            LLAMA_CORS_ORIGINS.to_string(),
            "--api-key".to_string(),
            self.api_key.clone(),
            "--ctx-size".to_string(),
            ctx_size_arg,
            "--n-gpu-layers".to_string(),
            effective_ngl.to_string(),
            "--threads".to_string(),
            spawn_threads.to_string(),
            "--threads-batch".to_string(),
            spawn_threads_batch.to_string(),
            "--batch-size".to_string(),
            self.perf_config.batch_size.to_string(),
            "--ubatch-size".to_string(),
            self.perf_config.ubatch_size.to_string(),
            "--load-mode".to_string(),
            "mmap".to_string(),
            "--flash-attn".to_string(),
            self.perf_config.flash_attn.clone(),
            "--cache-type-k".to_string(),
            kv_type_k.clone(),
            "--cache-type-v".to_string(),
            kv_type_v.clone(),
            "--poll".to_string(),
            self.perf_config.poll.to_string(),
            // Single-user app: pin the slot count instead of llama-server's
            // "-1 = auto". Auto sizing allocates KV for several slots —
            // pure VRAM waste that can push layers back to CPU.
            "--parallel".to_string(),
            self.perf_config.n_slots.max(1).to_string(),
            // Let the server reuse KV chunks when the prompt prefix shifts
            // slightly (edited messages, injected date/context blocks,
            // tool-loop re-asks) instead of re-prefilling from scratch.
            "--cache-reuse".to_string(),
            "256".to_string(),
            "--reasoning-format".to_string(),
            // "auto" lets llama.cpp detect the reasoning format from the model's
            // chat template (deepseek/<think> for Qwen, harmony channels for gpt-oss).
            // Forcing "deepseek" leaves gpt-oss analysis-channel text in content.
            "auto".to_string(),
        ];

        let mut args = args;

        // Multimodal: attach the model's mmproj projector when one is
        // present and verified. llama-server has no runtime projector
        // loading — it must be passed at spawn. --no-mmproj-auto keeps
        // the server offline-deterministic (no surprise HF downloads).
        let has_mmproj = mmproj_sel.is_some();
        match mmproj_sel {
            Some(mm) => {
                println!(
                    "[VISION] Attaching mmproj: {} ({}, {} bytes, verified={})",
                    mm.file_name, mm.quant, mm.size_bytes, mm.verified
                );
                args.push("--mmproj".to_string());
                args.push(mm.path.display().to_string());
            }
            None => {
                args.push("--no-mmproj-auto".to_string());
            }
        }

        // Media staging dir for input_video/input_audio `file://` URLs.
        // --media-path only exists on recent llama.cpp builds — an
        // unknown flag would abort startup entirely, so probe --help
        // (cached: ~100 ms once per runtime) and omit it on older runtimes.
        // file:// parts then fail server-side with a clear error instead
        // of breaking the whole server.
        if server_supports_flags(&server_path_abs, &["--media-path"]) {
            let media_dir = crate::vision::media_dir();
            let _ = std::fs::create_dir_all(&media_dir);
            args.push("--media-path".to_string());
            args.push(media_dir.display().to_string());
        } else {
            println!("[VISION] llama-server lacks --media-path; file:// media disabled");
        }

        // Qwen4 family (GGUF arch "qwen4exp" — Qwen4-35B-A3B,
        // Qwen3.8-Flash-Next): ships a giant PLE n-gram embedding table
        // ("engram") plus an embedded MTP draft head.
        //   - Engram residency: pinned off the GPU layers by default
        //     (CPU = RAM page-cache or SSD streaming via --lazy-mode),
        //     but promoted to the GPU only on >=32 GiB VRAM machines
        //     when weights+table+overhead still fit — Q4-class quants
        //     never do, so they keep streaming.
        //   - --lazy-mode follows RAM: below 32 GB the engram table
        //     streams rows from the SSD on demand; at 32 GB+ it can
        //     live in the page cache instead.
        //   - draft-mtp enables the built-in MTP head when the GGUF
        //     actually carries nextn tensors (skipped otherwise so
        //     --no-mtp conversions still spawn cleanly).
        if let Some(arch) = crate::models::gguf_meta::read_architecture(&model_path_abs) {
            if arch.to_lowercase().starts_with("qwen4") {
                let (_, avail_ram_bytes) = crate::system::memory::get_memory_info();
                let avail_ram_gb = avail_ram_bytes / (1024 * 1024 * 1024);
                let lazy = if avail_ram_gb >= 24 { "off" } else { "on" };
                let engram_dev =
                    self.qwen4_engram_device(&model_path_abs, gpu_resolved.as_ref());
                println!(
                    "[QWEN4] arch={}, avail_RAM={}GB -> --lazy-mode {} (engram {}), engram device={}",
                    arch, avail_ram_gb, lazy,
                    if lazy == "off" { "RAM/page-cache" } else { "SSD streaming" },
                    engram_dev
                );
                args.push("--lazy-mode".to_string());
                args.push(lazy.to_string());
                args.push("-ot".to_string());
                args.push(format!("per_layer_token_embd={}", engram_dev));
            }
        }

        // Speculative decoding (gated by user_settings.mtp_enabled):
        //   1. Embedded NextN/MTP head (zero extra VRAM) takes priority.
        //   2. External draft head (dflash-*.gguf…) is used only when no
        //      embedded MTP head is present AND it does not force extra
        //      offload onto CPU RAM.
        if self.mtp_enabled {
            if has_embedded_mtp {
                println!("[MTP] nextn head detected -> --spec-type draft-mtp");
                args.push("--spec-type".to_string());
                args.push("draft-mtp".to_string());
                // n-max 3 measured faster than 2 on MoE-offload configs
                // (verified drafts amortize the extra pass): ~+15-20%
                // decode on Qwen4-35B-A3B / RX 9060 XT. Deeper drafts (4+)
                // lose on acceptance rate and cache pressure.
                args.push("--spec-draft-n-max".to_string());
                args.push("3".to_string());
            } else {
                match (&draft_sel, &draft_args) {
                    (Some(d), Some(dargs)) => {
                        let spec = dargs
                            .iter()
                            .position(|a| a == "--spec-type")
                            .and_then(|i| dargs.get(i + 1))
                            .cloned()
                            .unwrap_or_else(|| "?".to_string());
                        println!(
                            "[MTP] external draft head {} -> -md {} (--spec-type {})",
                            d.file_name,
                            d.path.display(),
                            spec
                        );
                        args.extend(dargs.clone());
                    }
                    (Some(d), None) => {
                        println!(
                            "[MTP] draft file {} skipped (unsupported or would force extra offload)",
                            d.file_name
                        );
                    }
                    _ => {}
                }
            }
        }

        // GPU placement args (--device/--split-mode/--tensor-split/--fit…).
        if let Some(resolved) = &gpu_resolved {
            if active_device.is_none() {
                active_device = resolved.device_names.first().cloned();
            }
            let before = args.len();
            crate::gpu::allocation::append_args(&mut args, resolved);
            if args.len() > before {
                println!(
                    "[GPU] placement args: {:?}",
                    &args[before..]
                );
            }
        }

        // Auralyne-managed fit args (--fit off + explicit --device…).
        let managed_fit_active = !fit_args.is_empty();
        if managed_fit_active {
            println!("[FIT] managed args: {:?}", fit_args);
            args.extend(fit_args);
        }

        // Redact the per-session API key everywhere args are printed or
        // logged: the key authenticates to the localhost inference server.
        // Mask the value after --api-key AND anything with our key prefix,
        // so a format change can't leak it.
        let mut redacted_args: Vec<String> = Vec::with_capacity(args.len());
        let mut skip_next = false;
        for a in &args {
            if skip_next {
                redacted_args.push("<redacted>".to_string());
                skip_next = false;
            } else if a == "--api-key" {
                redacted_args.push(a.clone());
                skip_next = true;
            } else if a.starts_with("auralyne_") {
                redacted_args.push("<redacted>".to_string());
            } else {
                redacted_args.push(a.clone());
            }
        }

        println!("[LLAMA] Spawning process...");
        println!("[LLAMA] arguments: {:?}", redacted_args);

        // Persistent diagnostic log (GUI exe has no console): rotate at
        // 4 MiB, then record the spawn header so a failed load can be
        // diagnosed after the fact.
        let log_path = llama_server_log_path(&model_path_abs);
        if let Some(lp) = &log_path {
            if let Some(dir) = lp.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::metadata(lp).map(|m| m.len() > 4 * 1024 * 1024).unwrap_or(false) {
                let _ = std::fs::rename(lp, lp.with_file_name("llama-server.old.log"));
            }
            llama_server_log_write(
                lp,
                &format!(
                    "=== spawn {} model={} ===\nargs: {:?}",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    model_path_abs.display(),
                    redacted_args
                ),
            );
        }

        let mut cmd = TokioCommand::new(&server_path);
        // Pin cwd to the llama-server binary directory so Windows loads
        // matching backend DLLs (e.g. ggml-hip.dll / ggml-vulkan.dll) from
        // the same build instead of accidentally picking up another build
        // from the host process working directory.
        if let Some(bin_dir) = server_path_abs.parent() {
            cmd.current_dir(bin_dir);
        }
        cmd.args(&args)
            // stdout is NOT piped: an unread pipe fills its OS buffer and
            // the child blocks forever on write (silent inference deadlock).
            // stderr stays piped — it is drained by the reader task below.
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // No console window for the inference server — pipes carry
        // stdout/stderr, a visible shell would just be noise.
        crate::core::shell::no_console(cmd.as_std_mut());

        // mtmd video decode shells out to ffprobe/ffmpeg resolved through
        // the child's PATH. A missing or ancient ffmpeg (e.g. a 2013 build
        // shipped by an old Python package) makes every video request fail
        // with an opaque 400 — prepend our bundled build when a projector
        // is attached so the pair is always compatible.
        if has_mmproj {
            if let Some(ffmpeg_dir) = crate::vision::ffmpeg::ensure_ffmpeg_dir().await {
                let current_path = std::env::vars()
                    .find(|(k, _)| k.eq_ignore_ascii_case("path"))
                    .map(|(_, v)| v)
                    .unwrap_or_default();
                cmd.env(
                    "PATH",
                    format!("{};{}", ffmpeg_dir.display(), current_path),
                );
            }
        }

        let mut child = cmd.spawn()?;

        let pid = child.id().unwrap_or(0);
        println!("[LLAMA] PID = {}", pid);
        {
            let mut stats = self.runtime_stats.lock().await;
            stats.server_pid = Some(pid);
        }

        // Capture stderr for error detection
        let stderr = child.stderr.take();
        let log_path_for_stderr = log_path.clone();
        let error_detected = Arc::new(TokioMutex::new(false));
        let error_detected_clone = error_detected.clone();
        // Keep the last error-looking stderr lines so a failed load can
        // surface the real cause (VRAM, corrupt file, bad flag…) instead
        // of the opaque "check stderr" message.
        let load_errors = Arc::new(TokioMutex::new(Vec::<String>::new()));
        let load_errors_clone = load_errors.clone();
        let oom_detected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let oom_detected_clone = oom_detected.clone();
        let runtime_stats_ref = self.runtime_stats.clone();

        if let Some(stderr) = stderr {
            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, BufReader};
                let reader = BufReader::new(stderr);
                let mut lines = reader.lines();

                while let Ok(Some(line)) = lines.next_line().await {
                    println!("[LLAMA STDERR] {}", line);
                    if let Some(lp) = &log_path_for_stderr {
                        llama_server_log_write(lp, &line);
                    }
                    {
                        let mut rt = runtime_stats_ref.lock().await;
                        crate::system::parse_llama_log_line(&mut rt, &line);
                    }

                    // Detect common error patterns
                    if line.contains("error loading model")
                        || line.contains("failed to load model")
                        || line.contains("model is corrupted")
                        || line.contains("not within the file bounds")
                        || line.contains("out of memory")
                        || line.contains("OOM")
                        || line.contains("failed to allocate")
                        || line.contains("VK_ERROR")
                        || line.contains("ROCm error")
                        || line.contains("HIP error")
                        || line.contains("hipStreamSynchronize")
                        || line.contains("Cannot allocate")
                    {
                        println!("[LLAMA] ERROR DETECTED IN STDERR: {}", line);
                        *error_detected_clone.lock().await = true;
                        {
                            let mut errs = load_errors_clone.lock().await;
                            if errs.len() >= 8 { errs.remove(0); }
                            errs.push(line.clone());
                        }
                    }

                    // GPU allocation failures specifically: these trigger
                    // an automatic retry with a reduced fit budget.
                    if line.contains("out of memory")
                        || line.contains("OOM")
                        || line.contains("failed to allocate")
                        || line.contains("VK_ERROR")
                        || line.contains("ROCm error")
                        || line.contains("HIP error")
                        || line.contains("hipStreamSynchronize")
                        || line.contains("Cannot allocate")
                    {
                        oom_detected_clone.store(true, std::sync::atomic::Ordering::Relaxed);
                    }

                    // Extract GPU offload information from stderr
                    if line.contains("ggml_cuda_init")
                        || line.contains("CUDA")
                        || line.contains("ROCm")
                        || line.contains("HIP")
                        || line.contains("Vulkan")
                        || line.contains("metal")
                    {
                        println!("[GPU] Backend detected in stderr: {}", line);
                    }
                    if line.contains("n_gpu_layers")
                        || line.contains("gpu layers")
                        || line.contains("total layers")
                    {
                        println!("[GPU] GPU layer info in stderr: {}", line);
                    }
                    if line.contains("offload") || line.contains("offloaded") {
                        println!("[GPU] Offload info in stderr: {}", line);
                    }

                    // Try to extract specific GPU layer counts
                    if line.contains("BLAS") {
                        if line.contains("CUDA") || line.contains("cuBLAS") {
                            println!("[GPU] CUDA backend confirmed");
                        } else if line.contains("metal") {
                            println!("[GPU] Metal backend confirmed");
                        } else if line.contains("Vulkan") {
                            println!("[GPU] Vulkan backend confirmed");
                        }
                    }

                    // Extract layer count information
                    if line.contains("BLAS") && line.contains("layers") {
                        // Extract number like "BLAS = 1, have 20 layers, using 20"
                        if let Some(idx) = line.find("using") {
                            let after_using = &line[idx + 5..];
                            if let Some(num) = after_using.split_whitespace().next() {
                                if let Ok(layer_count) = num.parse::<u64>() {
                                    println!(
                                        "[GPU] GPU layers in use: {} (from stderr)",
                                        layer_count
                                    );
                                }
                            }
                        }
                    }
                }
            });
        }

        *self.server_process.lock().await = Some(child);
        *self.loading_target.lock().await = Some(target_key);

        // Perf smoke probe: when this (gpu, runtime, arch, size) triple
        // has never been measured, run one tiny REAL generation after
        // readiness — a backend that merely loads is not validated, and
        // the measured tok/s feeds runtime-candidate ranking next time.
        let perf_probe = {
            let devices = crate::gpu::detection::detect_devices(Some(&runtime_dir));
            let weights = crate::gpu::allocation::model_total_bytes(&model_path_abs);
            crate::gpu::perf_cache::key_for(
                &devices,
                &server_path_abs,
                &model_path_abs,
                weights,
            )
            .filter(|k| crate::gpu::perf_cache::lookup(k).is_none())
        };

        self.wait_for_server_ready(
            model_name,
            ready_secs,
            oom_retries,
            managed_fit_active,
            active_device,
            fallback_device_override,
            log_path,
            oom_detected,
            error_detected,
            load_errors,
            perf_probe,
        )
        .await
    }

    /// Poll /health until llama-server answers, the child dies, or the
    /// size-scaled deadline expires. Shared by the spawn path and the
    /// adopt-in-flight-spawn path (which has no fresh stderr reader —
    /// error detection flags are simply inert there).
    #[allow(clippy::too_many_arguments)]
    async fn wait_for_server_ready(
        &self,
        model_name: &str,
        ready_secs: u64,
        oom_retries: u32,
        managed_fit_active: bool,
        active_device: Option<String>,
        fallback_device_override: Option<String>,
        log_path: Option<PathBuf>,
        oom_detected: Arc<std::sync::atomic::AtomicBool>,
        error_detected: Arc<TokioMutex<bool>>,
        load_errors: Arc<TokioMutex<Vec<String>>>,
        mut perf_probe: Option<crate::gpu::perf_cache::PerfKey>,
    ) -> Result<()> {
        println!("[LLAMA] Waiting for server to become ready...");
        println!(
            "[LLAMA] Readiness deadline: {}s",
            ready_secs
        );
        let ready_deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(ready_secs);
        let mut attempt: u32 = 0;

        // Wait for HTTP server with fast 100ms health check polling
        loop {
            attempt += 1;
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

            // Check if process exited early
            let is_exited = {
                let mut proc_guard = self.server_process.lock().await;
                if let Some(ref mut child) = *proc_guard {
                    matches!(child.try_wait(), Ok(Some(_)))
                } else {
                    true
                }
            };

            if is_exited {
                // GPU allocation failure: shrink and retry (bounded).
                // Estimates are best-effort; this makes borderline
                // full-offload attempts self-correcting instead of
                // failing the load. Two levers, picked by the stderr:
                //  - weights/activations OOM -> reduce the fit budget
                //    (fewer layers on GPU) when a managed fit is active;
                //  - KV-cache OOM ("buffer for kv cache") -> the buffers
                //    scale with --ctx-size, so ratchet the learned ctx
                //    cap down ~25% — this also covers spawns WITHOUT a
                //    managed fit, which used to die permanently here.
                if oom_detected.load(std::sync::atomic::Ordering::Relaxed)
                    && oom_retries < 3
                {
                    let errs = load_errors.lock().await.clone();
                    let kv_fail = errs
                        .iter()
                        .any(|l| l.to_lowercase().contains("kv"));
                    let mut retry_ctx: Option<usize> = None;
                    let mut retry_budget = false;
                    if !kv_fail && managed_fit_active {
                        let milli = self
                            .fit_budget_milli
                            .load(std::sync::atomic::Ordering::Relaxed);
                        let next = milli.saturating_sub(150).max(500);
                        if next < milli {
                            self.fit_budget_milli
                                .store(next, std::sync::atomic::Ordering::Relaxed);
                            retry_budget = true;
                        }
                    }
                    if !retry_budget {
                        let cur = self
                            .spawn_ctx_size
                            .load(std::sync::atomic::Ordering::Relaxed);
                        let next = (cur.saturating_mul(3) / 4).max(4096);
                        if next < cur {
                            self.oom_ctx_cap
                                .store(next, std::sync::atomic::Ordering::Relaxed);
                            retry_ctx = Some(next);
                        }
                    }
                    if retry_budget || retry_ctx.is_some() {
                        match retry_ctx {
                            Some(ctx) => println!(
                                "[LLAMA] KV allocation failed - retrying with ctx {} (was {})",
                                ctx,
                                self.spawn_ctx_size.load(std::sync::atomic::Ordering::Relaxed)
                            ),
                            None => println!(
                                "[FIT] GPU allocation failed - retrying with reduced budget ({} per-mille)",
                                self.fit_budget_milli.load(std::sync::atomic::Ordering::Relaxed)
                            ),
                        }
                        let _ = self.stop_server().await;
                        return Box::pin(
                            self.start_server_monitored_inner(
                                model_name,
                                oom_retries + 1,
                                fallback_device_override.clone(),
                            ),
                        )
                        .await;
                    }
                }
                // Automatic backend fallback (e.g. ROCm0 -> Vulkan0) when the
                // preferred GPU backend fails to initialize or crashes early.
                if fallback_device_override.is_none() {
                    if let Some(ref cur_dev) = active_device {
                        let devices = crate::gpu::detection::detect_devices(Some(&self.llama_path));
                        if let Some(next_dev) =
                            crate::gpu::compatibility::fallback_device_name(cur_dev, &devices)
                        {
                            let err_summary = {
                                let errs = load_errors.lock().await;
                                if errs.is_empty() {
                                    "process exited without matched error line".to_string()
                                } else {
                                    errs.join(" | ")
                                }
                            };
                            let msg = format!(
                                "[GPU] Backend {} failed to start ({}); falling back to {}",
                                cur_dev, err_summary, next_dev
                            );
                            println!("{}", msg);
                            crate::logging::log_info_backend(&msg);
                            if let Some(lp) = &log_path {
                                llama_server_log_write(lp, &msg);
                            }
                            let _ = self.stop_server().await;
                            return Box::pin(self.start_server_monitored_inner(
                                model_name,
                                oom_retries,
                                Some(next_dev),
                            ))
                            .await;
                        }
                    }
                }
                if *error_detected.lock().await {
                    let details = load_errors.lock().await.clone();
                    let detail = if details.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", details.join(" | "))
                    };
                    return Err(anyhow::anyhow!(
                        "Model load failed{}",
                        detail
                    ));
                }
                return Err(anyhow::anyhow!("llama-server process exited unexpectedly"));
            }

            // Fast HTTP health check
            if self.health_check().await.unwrap_or(false) {
                println!(
                    "[LLAMA] HTTP health check = OK (ready in {} ms)",
                    attempt * 100
                );

                // Query GPU information from the API after server is ready.
                // llama.cpp rounds --ctx-size up (e.g. 16000 -> 16128); sync
                // spawn_ctx_size with the server's real n_ctx so prompt-budget
                // checks use the truth instead of the requested value.
                if let Ok(info_str) = self.get_model_info().await {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&info_str) {
                        if let Some(n_ctx) = json["default_generation_settings"]["n_ctx"]
                            .as_u64()
                        {
                            let actual = n_ctx as usize;
                            let requested = self
                                .spawn_ctx_size
                                .load(std::sync::atomic::Ordering::Relaxed);
                            if actual > 0 && actual != requested {
                                println!(
                                    "[LLAMA] Server effective n_ctx={} (requested {})",
                                    actual, requested
                                );
                                self.spawn_ctx_size.store(
                                    actual,
                                    std::sync::atomic::Ordering::Relaxed,
                                );
                            }
                        }
                    }
                }

                // One real generation to measure decode tok/s for the
                // perf cache — only on first sight of this triple.
                if let Some(key) = perf_probe.take() {
                    self.perf_smoke_test(&key).await;
                }
                return Ok(());
            }

            if std::time::Instant::now() >= ready_deadline {
                break;
            }
        }

        // The child is intentionally LEFT RUNNING: llama-server may just
        // be slow on a huge model, and the next ensure_server_running()
        // health check will adopt it once /health answers. Killing it
        // here would throw away minutes of loading progress.
        Err(anyhow::anyhow!(
            "Model still loading after {}s — the server keeps loading in the background; send again shortly",
            ready_secs
        ))
    }

    /// One tiny real generation (~32 tokens) to measure decode tok/s
    /// for the perf cache. Runs once per (gpu, runtime, arch, size)
    /// triple; failures are logged and NEVER fail the spawn — a server
    /// that can't generate 32 tokens surfaces errors through the normal
    /// generation path anyway.
    async fn perf_smoke_test(&self, key: &crate::gpu::perf_cache::PerfKey) {
        let body = serde_json::json!({
            "messages": [{"role": "user", "content": "Reply with exactly: ok"}],
            "max_tokens": 32,
            "temperature": 0.0,
            "stream": false,
        });
        let started = std::time::Instant::now();
        let resp = self
            .client
            .post(format!("{}/v1/chat/completions", self.base_url))
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .timeout(std::time::Duration::from_secs(90))
            .send()
            .await;
        match resp {
            Ok(r) => match r.json::<serde_json::Value>().await {
                Ok(v) => {
                    if let Some(tps) = v["timings"]["predicted_per_second"].as_f64() {
                        crate::gpu::perf_cache::record(key, tps);
                        println!(
                            "[PERF] smoke {} -> {:.1} tok/s ({:.1}s)",
                            key.arch,
                            tps,
                            started.elapsed().as_secs_f64()
                        );
                    } else {
                        // Server answered but produced no generation
                        // timings — the backend loads yet cannot
                        // generate: mark known-bad for planning.
                        crate::gpu::perf_cache::record_failure(key);
                        println!("[PERF] smoke: no timings in response — marked failed (non-fatal)");
                    }
                }
                Err(e) => {
                    crate::gpu::perf_cache::record_failure(key);
                    println!("[PERF] smoke: bad response json — marked failed (non-fatal): {}", e);
                }
            },
            Err(e) => {
                crate::gpu::perf_cache::record_failure(key);
                println!("[PERF] smoke request failed — marked failed (non-fatal): {}", e);
            }
        }
    }

    /// Decide where the Qwen4 PLE "engram" table is placed.
    ///
    /// Returns a llama.cpp `-ot` device name. GPU is only chosen on
    /// machines with >=32 GiB of total dedicated VRAM AND when
    /// weights + table + overhead still fit — Q4-class quants never
    /// do (the ~11.5-21.8 GB table doesn't fit next to them), so they
    /// keep streaming from CPU RAM/SSD. Anything uncertain falls back
    /// to "CPU", the safe default.
    fn qwen4_engram_device(
        &self,
        model_path: &std::path::Path,
        gpu_resolved: Option<&crate::gpu::allocation::ResolvedPlacement>,
    ) -> String {
        const GIB: u64 = 1 << 30;
        let vram: u64 = crate::system::gpu::detect_gpus()
            .iter()
            .filter(|g| !g.is_software)
            .map(|g| g.dedicated_memory_bytes)
            .sum();
        if vram < 32 * GIB {
            return "CPU".to_string();
        }

        // Engram shard = sibling shard file next to the main GGUF
        // (Unsloth UD two-file layout). Single-file quants embed the
        // table inside the main file, so `weights` already includes it.
        let weights = std::fs::metadata(model_path).map(|m| m.len()).unwrap_or(0);
        let mut engram = 0u64;
        if let Some(dir) = model_path.parent() {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p == model_path {
                        continue;
                    }
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if name.ends_with(".gguf") && name.contains("-of-") {
                        engram = engram.max(e.metadata().map(|m| m.len()).unwrap_or(0));
                    }
                }
            }
        }
        let total = weights.saturating_add(engram);
        if total == 0 {
            return "CPU".to_string();
        }
        // Fit estimate: weights+table + ~14% buffers + KV/context headroom
        // + 0.5 GB misc, kept under ~92% of total VRAM.
        let need = total + total / 7 + 300_000_000 + 500_000_000;
        if need > vram * 92 / 100 {
            return "CPU".to_string();
        }

        // Honor the resolved placement's first device; otherwise ask
        // llama.cpp which backend device names are usable.
        if let Some(r) = gpu_resolved {
            if let Some(d) = r.device_names.first() {
                return d.clone();
            }
        }
        let devices = crate::gpu::detection::detect_devices(Some(&self.llama_path));
        if let Some((_, name)) =
            crate::gpu::compatibility::usable_devices(&devices).into_iter().next()
        {
            return name;
        }
        "CPU".to_string()
    }
}

/// Probe `llama-server --help` for a set of flags, cached per binary.
///
/// Every spawn used to pay TWO extra process launches (~30 DLL loads
/// each on Windows) just to check --media-path / -md support — hundreds
/// of milliseconds to seconds of pure overhead on every model load.
/// The answer only changes when the runtime binary changes, so cache it
/// keyed by (path, size, mtime): a runtime swap re-probes automatically.
pub(crate) fn server_supports_flags(server_path: &Path, flags: &[&str]) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let meta = std::fs::metadata(server_path).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = format!("{}|{}|{}|{}", server_path.display(), len, mtime, flags.join(","));
    if let Some(v) = cache.lock().unwrap().get(&key) {
        return *v;
    }

    let mut probe = std::process::Command::new(server_path);
    if let Some(bin_dir) = server_path.parent() {
        probe.current_dir(bin_dir);
    }
    probe.arg("--help");
    // llama-server.exe is a console-subsystem binary: without this flag
    // Windows pops a console window on EVERY probe — most visible as a
    // flashing cmd right after the idle watchdog restarts the server.
    crate::core::shell::no_console(&mut probe);
    let result = match probe.output() {
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            flags.iter().all(|f| text.contains(f))
        }
        Err(_) => false,
    };
    cache.lock().unwrap().insert(key, result);
    result
}

/// Persistent llama-server diagnostic log.
///
/// The release exe is a GUI-subsystem binary: all the `[LLAMA]` /
/// `[LLAMA STDERR]` println! diagnostics go nowhere, so a failed model
/// load leaves zero evidence. Mirror the spawn header and every stderr
/// line to `<data>/logs/llama-server.log` (rotated at 4 MiB per spawn).
fn llama_server_log_path(model_path_abs: &Path) -> Option<PathBuf> {
    // Models live under <data>/models/<slug>/file.gguf — walk up to the
    // "models" directory, then take its parent as the data dir.
    let mut dir = model_path_abs.parent()?;
    loop {
        if dir
            .file_name()
            .map(|n| n.eq_ignore_ascii_case("models"))
            .unwrap_or(false)
        {
            return Some(dir.parent()?.join("logs").join("llama-server.log"));
        }
        dir = dir.parent()?;
    }
}

fn llama_server_log_write(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", line);
    }
}
