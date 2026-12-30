// Auralyne GPU Fit engine — replaces llama.cpp's own --fit for models the
// user has not manually configured.
//
// Given the model file (+ optional mmproj), the requested context and the
// VRAM reservable RIGHT NOW, it computes:
//   1. the largest context (never below MIN_FIT_CTX) at which weights +
//      mmproj + KV + compute buffers still fit on the GPUs,
//   2. otherwise the maximum layer offload (rest stays on CPU — the GPU
//      still does all the work it can).
//
// Estimates are conservative and labelled as such; they mirror
// allocation::estimate_model but are evaluated per candidate context.
use crate::gpu::allocation;
use crate::gpu::compatibility;
use crate::gpu::types::GpuDevice;
use serde::Serialize;
use std::path::PathBuf;

/// Hard floor for context auto-reduction, per product requirement: coding
/// sessions need enough room for the system prompt, all tool definitions
/// and a working history — below ~12k the model starts hallucinating tool
/// calls, so the engine prefers partial/MoE offload over a smaller ctx.
pub const MIN_FIT_CTX: usize = 12_000;

/// Ceiling for automatic context sizing: with no user-pinned context the
/// engine explores the whole product range and keeps the largest size
/// whose weights + mmproj + draft + KV + buffers fit the budget.
pub const MAX_FIT_CTX: usize = 128_000;

/// VRAM kept free on top of the per-device estimate: a percentage plus a
/// fixed margin for OS/desktop peaks and allocator overhead.
const RESERVE_PCT: f64 = 0.03;
const RESERVE_FIXED: u64 = 256 * 1024 * 1024;
/// Conservative KV bytes/token when GGUF metadata is unreadable.
const KV_FALLBACK_BYTES_PER_TOKEN: u64 = 20_000;

#[derive(Debug, Clone)]
pub struct FitRequest {
    pub model_path: PathBuf,
    pub mmproj_path: Option<PathBuf>,
    /// Speculative-decoding draft head (-md) when MTP is enabled — its
    /// weights also occupy VRAM/RAM at runtime.
    pub draft_path: Option<PathBuf>,
    pub requested_ctx: usize,
    pub cache_type_k: String,
    pub cache_type_v: String,
    /// GPUs currently visible (already probed by the caller).
    pub devices: Vec<GpuDevice>,
    /// True when the user pinned a custom context — preferred, but the
    /// engine may still reduce it when no GPU offload plan fits at the
    /// requested size.
    pub ctx_locked: bool,
    /// Manual --n-gpu-layers (>= 0). None = let the engine decide.
    pub ngl_locked: Option<i32>,
    /// Budget scale in per-mille (1000 = full). Reduced automatically
    /// when llama-server hits a GPU allocation failure and retries.
    pub budget_milli: u32,
}

/// Result of the fit computation. Serialized to the frontend for the
/// "model too big" confirmation popup.
#[derive(Debug, Clone, Serialize)]
pub struct FitComputation {
    /// Context size to spawn with (<= requested_ctx).
    pub ctx_size: usize,
    /// Context the user/config asked for, before any reduction.
    pub requested_ctx: usize,
    /// --n-gpu-layers to spawn with: -1 = all layers, N = partial offload.
    pub gpu_layers: i32,
    /// llama.cpp device names to pass via --device (empty = llama default).
    pub device_names: Vec<String>,
    /// Capacity-proportional fractions aligned with device_names.
    pub tensor_split: Vec<f64>,
    pub weights_bytes: u64,
    pub mmproj_bytes: u64,
    /// Speculative draft head (-md) bytes, 0 when MTP is off or absent.
    pub draft_bytes: u64,
    pub kv_bytes: u64,
    pub compute_bytes: u64,
    pub budget_bytes: u64,
    pub total_layers: Option<u64>,
    /// Context had to be reduced below the request.
    pub ctx_reduced: bool,
    /// Some layers stay on CPU (weights do not fully fit).
    pub partial_offload: bool,
    /// MoE plan: number of leading layers whose expert weights stay in
    /// CPU RAM (--n-cpu-moe N). -1 = no MoE offload. All other tensors —
    /// including the remaining layers' experts — go to the GPU.
    pub n_cpu_moe: i32,
    /// Optional GPU LRU cache in MiB for CPU-resident MoE experts
    /// (--moe-cache-mib). 0 = disabled (or unsupported by the runtime).
    pub moe_cache_mib: u32,
    /// Optional host-RAM tier in MiB between the GPU MoE cache and the
    /// model files (--moe-cache-host-mib), for CPU-resident experts when
    /// they do not fit in RAM. Without it the OS page cache is the only
    /// tier and hot experts get evicted under pressure — measured ~7x
    /// slower decode on a 16 GB RAM machine. 0 = disabled.
    pub moe_cache_host_mib: u32,
    /// KV cache type override recommended by the fit plan. Empty = keep
    /// the user's perf_config types. Tight offload plans downshift to
    /// q4_0 once the KV cache exceeds ~256 MiB: the freed VRAM keeps KV
    /// resident on-GPU instead of silently paging it to host RAM —
    /// measured ~+18% decode on MoE-offload configs (RX 9060 XT 16 GB +
    /// Qwen4-35B-A3B, llama.cpp b138xx).
    pub cache_type_k: String,
    pub cache_type_v: String,
    /// True when anything differs from "all layers + requested ctx on GPU".
    pub needs_fit: bool,
    /// Everything (weights + mmproj + KV + buffers) fits on the GPUs.
    pub fits_on_gpu: bool,
    /// No usable GPU — inference stays on CPU.
    pub cpu_only: bool,
    /// Estimated bytes that must stay in CPU RAM for this plan: weights
    /// not offloaded to the GPU (CPU-MoE experts, partial layer
    /// offload). The VRAM budget says nothing about system RAM — on a
    /// 16 GB machine a "fitting" VRAM plan can still demand 20+ GB of
    /// RAM and degenerate into paging (multi-minute loads, stalls).
    pub cpu_bytes_estimate: u64,
    /// cpu_bytes_estimate exceeds usable RAM (avail − OS/app headroom).
    /// Load will page heavily — surfaced to the user, not blocked.
    pub ram_exceeded: bool,
    /// Ordered record of which lever produced this plan, e.g.
    /// "phase_a ctx=65536 kv=q8_0", "phase_a2 n_cpu_moe=20 kv=q4_0",
    /// "phase_b layers=38/40 ctx=16384". Surfaced for diagnostics —
    /// explains WHY a context size was chosen.
    pub lever_trace: Vec<String>,
    /// Architecture class driving the perf heuristics:
    /// "dense" | "moe" | "hybrid" | "unknown".
    pub arch_class: String,
    /// Expected decode-speed class for this plan:
    /// "good" | "ok" | "degraded" | "slow" | "very_slow". Calibrated on
    /// measured tok/s (RX 9060 XT 16 GB): full-GPU Q4 dense ~23 t/s at
    /// 27B, MoE expert-offload ~40 t/s, CPU-only or RAM-paging plans
    /// drop under ~10 t/s.
    pub perf_class: String,
    /// Machine-readable reason behind perf_class ("" when "good"):
    /// "cpu_only" | "ram_exceeded" | "partial_offload" |
    /// "moe_cpu_experts" | "moe_expert_offload" | "borderline_vram" |
    /// "full_gpu".
    pub perf_note: String,
}

/// Usable GPUs with a llama.cpp backend, in priority order.
fn usable_gpus(devices: &[GpuDevice]) -> Vec<(&GpuDevice, String)> {
    devices
        .iter()
        .filter(|d| !d.is_software)
        .filter_map(|d| compatibility::preferred_device_name(d).map(|n| (d, n)))
        .collect()
}

/// Context candidates, largest first. A locked context yields a single
/// entry (floored at MIN_FIT_CTX — the product minimum is 12k, not the
/// configured value). An unlocked context explores the full auto range
/// MAX_FIT_CTX → MIN_FIT_CTX in ~8k steps: KV bytes are linear in ctx, so
/// the solver lands within a few percent of the real memory ceiling
/// instead of stopping at whatever default the user happened to set.
fn ctx_candidates(requested: usize, locked: bool) -> Vec<usize> {
    if locked {
        return vec![requested.max(MIN_FIT_CTX).max(1)];
    }
    // Unlocked = Auto: the ladder runs from a ceiling down to MIN_FIT_CTX.
    // requested == 0 means "no ceiling" (the global default is on Auto);
    // a positive requested caps the ladder — it is the global default
    // context applied to models that stay on Auto.
    let ceiling = if requested == 0 || requested >= MAX_FIT_CTX {
        MAX_FIT_CTX
    } else {
        requested.max(MIN_FIT_CTX)
    };
    let mut v: Vec<usize> = (MIN_FIT_CTX..=ceiling).step_by(8_192).collect();
    if !v.contains(&ceiling) {
        v.push(ceiling);
    }
    if !v.contains(&MIN_FIT_CTX) {
        v.push(MIN_FIT_CTX);
    }
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}

/// GPU-resident weight bytes for a MoE model under `--cpu-moe`: expert
/// tensors stay in CPU RAM, everything else (attention, routers, dense or
/// shared FFN, embeddings, output head) still lands on the GPU.
/// Returns None for dense models or missing geometry. The dense share is
/// deliberately overestimated — undercharging the GPU budget would produce
/// a spawn that OOMs instead of falling back to layer offload.
fn moe_gpu_weights_bytes(
    dims: &crate::models::gguf_meta::GgufDims,
    weights_bytes: u64,
) -> Option<u64> {
    let layers = dims.block_count?;
    let embd = dims.embedding_length?;
    let experts = dims.expert_count.filter(|e| *e > 1)?;
    let d_ff_exp = dims.expert_feed_forward_length?;
    if layers == 0 || embd == 0 || d_ff_exp == 0 {
        return None;
    }

    // Params per expert per layer ≈ gate/up/down × embd × d_ff_exp.
    let expert_params =
        layers as f64 * experts as f64 * 3.0 * embd as f64 * d_ff_exp as f64;

    // Dense side per layer: attention projections (q+o at full width, k/v
    // scaled by the GQA ratio) + dense/shared FFN when declared.
    let heads = dims.head_count.unwrap_or(0);
    let kv_heads = dims.head_count_kv.unwrap_or(heads);
    let kv_ratio = if heads > 0 {
        (kv_heads as f64 / heads as f64).min(1.0)
    } else {
        1.0
    };
    let attn = embd as f64 * embd as f64 * (2.0 + 2.0 * kv_ratio);
    let dense_ffn = dims
        .feed_forward_length
        .map(|f| embd as f64 * f as f64 * 3.0)
        .unwrap_or(0.0);
    // +25% margin on the dense estimate plus a flat allowance for
    // embeddings/output head — keeps the GPU charge conservative.
    let dense_params = layers as f64 * (attn + dense_ffn) * 1.25 + embd as f64 * 262_144.0;

    let total = expert_params + dense_params;
    if total <= 0.0 {
        return None;
    }
    let dense_share = dense_params / total;
    // Sanity clamp: experts must dominate a real MoE; if the geometry
    // says otherwise the dims are probably misread — don't trust it.
    if dense_share > 0.6 {
        return None;
    }
    Some((weights_bytes as f64 * dense_share) as u64)
}

/// Architecture class from GGUF dims + arch name. Hybrid = recurrent
/// SSM layers mixed with periodic full attention (qwen35/qwen3next):
/// cheap fixed-size state means KV barely grows with ctx, but the
/// weight bytes still behave like a dense model for offload purposes.
fn arch_class(dims: Option<&crate::models::gguf_meta::GgufDims>, arch: &str) -> &'static str {
    if let Some(d) = dims {
        if d.expert_count.map(|e| e > 1).unwrap_or(false) {
            return "moe";
        }
        if d.ssm_inner_size.is_some()
            || d.ssm_state_size.is_some()
            || d.full_attention_interval.is_some()
            || arch.contains("qwen35")
            || arch.contains("qwen3next")
        {
            return "hybrid";
        }
        if d.block_count.is_some() {
            return "dense";
        }
    }
    if arch.contains("qwen35") || arch.contains("qwen3next") {
        return "hybrid";
    }
    "unknown"
}

/// Perf classification for a finished plan — the "decision table" that
/// warns about configs measured to be slow before the user commits:
///
///   full GPU fit            → good
///   borderline VRAM (~3%)   → ok     (OOM retry self-corrects)
///   MoE expert offload      → ok/degraded (GPU LRU cache decides)
///   dense/hybrid partial    → slow   (per-token PCIe sync per CPU layer)
///   RAM exceeded            → very_slow (paging dominates decode)
///   CPU-only                → very_slow
fn classify_perf(f: &FitComputation) -> (&'static str, &'static str) {
    if f.cpu_only {
        return ("very_slow", "cpu_only");
    }
    if f.ram_exceeded {
        return ("very_slow", "ram_exceeded");
    }
    if f.partial_offload {
        return ("slow", "partial_offload");
    }
    if f.n_cpu_moe > 0 {
        return if f.moe_cache_mib > 0 {
            ("ok", "moe_expert_offload")
        } else {
            ("degraded", "moe_cpu_experts")
        };
    }
    if f.fits_on_gpu {
        ("good", "full_gpu")
    } else if !f.needs_fit {
        // Borderline oversubscription (~3%): the spawn retries once with
        // a shrunken budget, so it self-corrects — mildly optimistic.
        ("ok", "borderline_vram")
    } else {
        ("ok", "full_gpu")
    }
}

/// Stamp arch_class/perf_class/perf_note on a completed plan.
fn finalize_fit(
    mut f: FitComputation,
    dims: Option<&crate::models::gguf_meta::GgufDims>,
    arch: &str,
) -> FitComputation {
    f.arch_class = arch_class(dims, arch).to_string();
    let (pc, pn) = classify_perf(&f);
    f.perf_class = pc.to_string();
    f.perf_note = pn.to_string();
    f
}

pub fn compute(req: &FitRequest) -> FitComputation {
    let model_path = req.model_path.clone();
    let total_weights_bytes = allocation::model_total_bytes(&model_path);
    // Qwen4 PLE "engram" table: shipped as a sibling -of- shard and kept
    // OFF the GPU tensors (-ot per_layer_token_embd=CPU) while
    // --lazy-mode streams its rows from the SSD/page-cache. It must not
    // consume the VRAM budget — only transformer weights do. Without
    // this exclusion a 28 GiB UD pack looks like 28 GiB of GPU weights
    // and the engine wrongly offloads experts to CPU RAM.
    let arch = crate::models::gguf_meta::read_architecture(&model_path)
        .unwrap_or_default()
        .to_lowercase();
    let is_qwen4 = arch.starts_with("qwen4");
    let mut engram_bytes = 0u64;
    if is_qwen4 {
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
                        engram_bytes =
                            engram_bytes.max(e.metadata().map(|m| m.len()).unwrap_or(0));
                    }
                }
            }
        }
    }
    let weights_bytes = total_weights_bytes.saturating_sub(engram_bytes);
    let mmproj_bytes = req
        .mmproj_path
        .as_ref()
        .and_then(|p| std::fs::metadata(crate::paths::fs_friendly(p)).ok())
        .map(|m| m.len())
        .unwrap_or(0);
    let draft_bytes = req
        .draft_path
        .as_ref()
        .and_then(|p| std::fs::metadata(crate::paths::fs_friendly(p)).ok())
        .map(|m| m.len())
        .unwrap_or(0);
    // Companion bytes charged against the GPU budget everywhere
    // mmproj_bytes is — the draft head loads next to the weights when
    // speculative decoding is active.
    let companion_bytes = mmproj_bytes.saturating_add(draft_bytes);
    let dims = crate::models::gguf_meta::read_dims(&model_path);
    let total_layers = dims.as_ref().and_then(|d| d.block_count);
    // Compute/graph buffers scale with the batch, not the weights: on a
    // 27B model ~0.5 GiB is realistic, weights/12 (~1.1 GiB) was ~2x over.
    let compute_bytes = (weights_bytes / 24).clamp(256 * 1024 * 1024, 512 * 1024 * 1024);

    // requested_ctx == 0 means "Auto": the unlocked ladder explores up to
    // MAX_FIT_CTX. The "max supported" sentinel (>= 1e9) resolves to the
    // GGUF's own n_ctx_train here so every consumer below sees a real
    // number instead of an absurd ctx.
    let requested_ctx = if req.requested_ctx >= 1_000_000_000 {
        crate::models::gguf_meta::read_info(&model_path)
            .and_then(|i| i.context_length)
            .map(|c| c as usize)
            .filter(|c| *c > 0)
            .unwrap_or(MAX_FIT_CTX)
    } else {
        req.requested_ctx
    };
    // Auto on a GPU-less machine still needs a concrete spawn ctx: floor
    // at the product minimum rather than passing 0 to llama-server.
    let cpu_ctx = if requested_ctx == 0 {
        MIN_FIT_CTX
    } else {
        requested_ctx
    };

    let kv_at_t = |ctx: usize, kt: &str, vt: &str| -> u64 {
        dims.as_ref()
            .and_then(|d| allocation::estimate_kv_bytes(d, ctx, kt, vt))
            .unwrap_or((ctx as u64).saturating_mul(KV_FALLBACK_BYTES_PER_TOKEN))
    };
    let kv_at = |ctx: usize| -> u64 {
        kv_at_t(ctx, &req.cache_type_k, &req.cache_type_v)
    };
    // KV cache type ladder, evaluated mildest-first: the user's types,
    // then q8_0, then q4_0 — each rung only when it actually shrinks the
    // KV budget. Context is NEVER sacrificed while a milder KV rung still
    // fits: quantized KV costs a little quality, a halved context costs
    // usable memory for the whole session. Returns (k, v, bytes) triples
    // in preference order for a given ctx.
    let kv_options = |ctx: usize| -> Vec<(String, String, u64)> {
        let mut v = vec![(
            req.cache_type_k.clone(),
            req.cache_type_v.clone(),
            kv_at(ctx),
        )];
        for (k, vt) in [("q8_0", "q8_0"), ("q4_0", "q4_0")] {
            if k == req.cache_type_k && vt == req.cache_type_v {
                continue;
            }
            let b = kv_at_t(ctx, k, vt);
            if b < v.last().map(|x| x.2).unwrap_or(u64::MAX) {
                v.push((k.to_string(), vt.to_string(), b));
            }
        }
        v
    };
    // Cheapest rung — used where maximum VRAM headroom is needed for
    // sizing (Phase A2 dense stack, Phase B layer math).
    let kv_cheapest = |ctx: usize| -> (String, String, u64) {
        kv_options(ctx).pop().unwrap_or_else(|| {
            (req.cache_type_k.clone(), req.cache_type_v.clone(), kv_at(ctx))
        })
    };

    // ---- GPU budget: sum of per-device usable capacity minus reserve ----
    let gpus = usable_gpus(&req.devices);
    let mut budget = 0u64;
    let mut device_names = Vec::new();
    let mut fractions = Vec::new();
    for (gpu, name) in &gpus {
        let cap = allocation::usable_capacity(gpu).unwrap_or(0);
        let usable = cap.saturating_sub((cap as f64 * RESERVE_PCT) as u64 + RESERVE_FIXED);
        if usable == 0 {
            continue;
        }
        budget += usable;
        device_names.push(name.clone());
        fractions.push(usable as f64);
    }
    let total_cap: f64 = fractions.iter().sum();
    if total_cap > 0.0 {
        fractions = fractions.iter().map(|f| f / total_cap).collect();
    }
    // OOM-retry hook: a previous spawn may have failed on VRAM allocation,
    // in which case the caller shrinks the budget and recomputes.
    let budget = budget
        .saturating_mul(req.budget_milli.max(1) as u64)
        / 1000;

    // Usable system RAM (available − OS/app headroom) — needed by every
    // plan's CPU-resident estimate, including the cpu_only early return.
    let (_, avail_ram) = crate::system::memory::get_memory_info();
    let ram_usable = avail_ram.saturating_sub(3 * 1024 * 1024 * 1024);

    if gpus.is_empty() || budget == 0 {
        // No usable GPU: nothing to fit — llama.cpp runs on CPU anyway.
        // Every weight byte then lives in RAM: report it honestly.
        let cpu_bytes = weights_bytes.saturating_add(kv_at(cpu_ctx));
        return finalize_fit(
            FitComputation {
            ctx_size: cpu_ctx,
            requested_ctx: requested_ctx,
            gpu_layers: -1,
            device_names: Vec::new(),
            tensor_split: Vec::new(),
            weights_bytes: total_weights_bytes,
            mmproj_bytes,
            draft_bytes,
            kv_bytes: kv_at(cpu_ctx),
            compute_bytes,
            budget_bytes: 0,
            total_layers,
            ctx_reduced: false,
            partial_offload: false,
            n_cpu_moe: -1,
            moe_cache_mib: 0,
            moe_cache_host_mib: 0,
            cache_type_k: String::new(),
            cache_type_v: String::new(),
            needs_fit: false,
            fits_on_gpu: false,
            cpu_only: true,
            cpu_bytes_estimate: cpu_bytes,
            ram_exceeded: cpu_bytes > ram_usable,
            arch_class: String::new(),
            perf_class: String::new(),
            perf_note: String::new(),
            lever_trace: vec!["cpu_only".to_string()],
            },
            dims.as_ref(),
            &arch,
        );
    }

    // Phase solver over a context-candidate ladder (largest first):
    // A = everything on GPU, A2 = MoE expert offload, B = partial layer
    // offload at the smallest candidate.
    let solve = |candidates: &[usize]| -> FitComputation {
    // ---- Phase A: everything on GPU, largest fitting context first ----
    // With a manually pinned layer count only that fraction of the weights
    // actually lands on the GPU — budget accordingly.
    let gpu_weights = match (req.ngl_locked, total_layers) {
        (Some(n), Some(tl)) if tl > 0 && n >= 0 => {
            weights_bytes.saturating_mul(n as u64) / tl as u64
        }
        _ => weights_bytes,
    };
    // Lever 1+5 interleaved: walk the context ladder largest-first and,
    // at each size, try the KV rungs mildest-first. The first (ctx, kv)
    // pair that fits wins — context is only reduced after EVERY KV rung
    // has failed at the larger sizes. phase_a_kv carries the winning
    // cache types when they differ from the user's.
    let mut phase_a: Option<(usize, String, String)> = None;
    'phase_a: for &ctx in candidates {
        for (k, v, kvb) in kv_options(ctx) {
            let need = gpu_weights
                .saturating_add(companion_bytes)
                .saturating_add(kvb)
                .saturating_add(compute_bytes);
            if need <= budget {
                phase_a = Some((ctx, k, v));
                break 'phase_a;
            }
        }
    }
    let phase_a_ctx = phase_a.as_ref().map(|(c, _, _)| *c);
    let phase_a_kv_override = phase_a.and_then(|(_, k, v)| {
        if k == req.cache_type_k && v == req.cache_type_v {
            None
        } else {
            Some((k, v))
        }
    });

    // ---- Phase A2: MoE models — fill VRAM with expert layers + LRU cache ----
    // When no context fits ALL weights, --n-cpu-moe beats layer-splitting
    // for MoE: every layer's attention/router/dense FFN still runs on the
    // GPU, and only a PREFIX of layers keeps its expert FFN weights in CPU
    // RAM. When the runtime supports --moe-cache-mib, reserve a bounded
    // GPU LRU cache inside the VRAM budget so hot CPU-resident experts run
    // on the GPU instead of hammering single-channel system RAM.
    //
    // Qwen4 is NO LONGER exempt: keeping Qwen4 inside real dedicated VRAM
    // + system RAM prevents silent shared-VRAM spilling (15 tok/s).
    if phase_a_ctx.is_none() && req.ngl_locked.is_none() {
        if let Some(dense_gpu) =
            dims.as_ref().and_then(|d| moe_gpu_weights_bytes(d, weights_bytes))
        {
            if let (Some(layers), Some(expert_total)) = (
                total_layers,
                weights_bytes.checked_sub(dense_gpu),
            ) {
                if layers > 0 && expert_total > 0 {
                    // Per-layer expert bytes: embeddings/output head live in
                    // the dense estimate, so this slightly overstates each
                    // layer's experts — conservative for VRAM sizing.
                    let per_layer_expert = expert_total / layers;
                    for &ctx in candidates {
                        // KV ladder mildest-first: the first rung whose
                        // fixed stack fits gets the whole MoE plan computed
                        // against ITS bytes — expert placement and KV type
                        // stay consistent instead of sizing on q4_0 then
                        // silently spawning q8_0.
                        for (kv_k, kv_v, kv_ctx) in kv_options(ctx) {
                        let kv_override = if kv_k == req.cache_type_k && kv_v == req.cache_type_v {
                            None
                        } else {
                            Some((kv_k.clone(), kv_v.clone()))
                        };
                        let fixed = dense_gpu
                            .saturating_add(companion_bytes)
                            .saturating_add(kv_ctx)
                            .saturating_add(compute_bytes);
                        if fixed > budget {
                            continue; // even the dense stack doesn't fit — Phase B
                        }
                        // Reserve ~10% safety margin on remaining VRAM, then
                        // split headroom between static GPU expert layers and
                        // a bounded LRU cache (--moe-cache-mib) when experts
                        // spill to CPU RAM.
                        let avail = budget.saturating_sub(fixed) * 9 / 10;
                        let max_static_layers = (avail / per_layer_expert).min(layers);
                        let (gpu_expert_layers, moe_cache_mib) = if max_static_layers < layers {
                            // Keep a realistic LRU cache slice (20–30% of
                            // remaining VRAM, 512–4096 MiB) for hot experts
                            // in the CPU-resident prefix.
                            let target_cache = (avail / 4)
                                .clamp(512 * 1024 * 1024, 4096 * 1024 * 1024)
                                .min(avail);
                            let static_budget = avail.saturating_sub(target_cache);
                            let static_layers = (static_budget / per_layer_expert).min(layers);
                            let leftover = avail.saturating_sub(static_layers * per_layer_expert);
                            let cache_mib = ((leftover / (1024 * 1024)) / 256 * 256)
                                .min(12288) as u32;
                            (static_layers, cache_mib)
                        } else {
                            (max_static_layers, 0)
                        };
                        let n_cpu = layers.saturating_sub(gpu_expert_layers) as i32;
                        // Host RAM tier: only when the CPU-resident experts
                        // exceed usable RAM — below that the OS page cache
                        // already keeps them resident and a dedicated tier
                        // would just steal memory from the weights.
                        let cpu_expert_bytes =
                            per_layer_expert.saturating_mul(n_cpu.max(0) as u64);
                        let moe_cache_host_mib = if n_cpu > 0
                            && moe_cache_mib > 0
                            && cpu_expert_bytes > ram_usable
                            // The tier is pinned through the GPU driver's
                            // host-memory path: on RAM-tight machines even
                            // ~1 GiB of pinned memory starves the pageable
                            // weight pages. Require real headroom first.
                            && avail_ram >= 6 * 1024 * 1024 * 1024
                        {
                            // ~75% of currently-free RAM, bounded: enough to
                            // pin the hot expert working set without starving
                            // the pageable weight pages. Hard-capped at 4 GiB:
                            // the tier is allocated through the GPU driver's
                            // pinned-memory path and multi-GiB tiers crash
                            // amdvlk under prompt-eval pressure (verified on
                            // RX 7900 XTX + 16 GB RAM).
                            ((avail_ram / 4 * 3) / (1024 * 1024))
                                .clamp(1024, 4096) as u32
                        } else {
                            0
                        };
                        println!(
                            "[FIT] MoE plan: {:.1}GiB dense + {} expert layers on GPU, {} layers' experts on CPU, moe_cache={} MiB, host_tier={} MiB",
                            dense_gpu as f64 / 1073741824.0,
                            gpu_expert_layers,
                            n_cpu,
                            moe_cache_mib,
                            moe_cache_host_mib,
                        );
                        return FitComputation {
                            ctx_size: ctx,
                            requested_ctx: requested_ctx,
                            gpu_layers: -1,
                            device_names: device_names.clone(),
                            tensor_split: fractions.clone(),
                            weights_bytes: total_weights_bytes,
                            mmproj_bytes,
                            draft_bytes,
                            kv_bytes: kv_ctx,
                            compute_bytes,
                            budget_bytes: budget,
                            total_layers,
                            ctx_reduced: ctx < requested_ctx,
                            partial_offload: false,
                            n_cpu_moe: n_cpu,
                            moe_cache_mib,
                            moe_cache_host_mib,
                            cache_type_k: kv_override
                                .as_ref()
                                .map(|(k, _)| k.clone())
                                .unwrap_or_default(),
                            cache_type_v: kv_override
                                .map(|(_, v)| v)
                                .unwrap_or_default(),
                            needs_fit: true,
                            fits_on_gpu: false,
                            cpu_only: false,
                            cpu_bytes_estimate: 0,
                            ram_exceeded: false,
                            arch_class: String::new(),
                            perf_class: String::new(),
                            perf_note: String::new(),
                            lever_trace: vec![format!(
                                "phase_a2_moe ctx={} kv={}/{} n_cpu_moe={} gpu_expert_layers={} moe_cache_mib={}",
                                ctx, kv_k, kv_v, n_cpu, gpu_expert_layers, moe_cache_mib
                            )],
                        };
                        }
                    }
                }
            }
        }
    }

    // ---- Phase B: partial layer offload ----
    // KV grows with ctx, so a larger window buys fewer GPU layers.
    // Score every candidate and keep the LARGEST ctx whose layer count
    // stays within a small slack of the best achievable at the smallest
    // ctx — context and offload trade off through KV size. (Previously
    // this always collapsed to MIN_FIT_CTX with max layers, which is why
    // near-miss models spawned at 12k even when 40k+ fit fine.)
    let per_layer = total_layers
        .and_then(|tl| weights_bytes.checked_div(tl))
        .filter(|pl| *pl > 0);
    let layers_fitting = |ctx: usize| -> Option<i64> {
        let pl = per_layer?;
        let avail = budget.saturating_sub(
            companion_bytes
                .saturating_add(kv_cheapest(ctx).2)
                .saturating_add(compute_bytes),
        );
        Some((avail / pl) as i64)
    };

    // Mildest KV rung that still fits a given GPU weight footprint —
    // context and layer counts are sized on the CHEAPEST rung for max
    // headroom, then the spawn gets the mildest types that keep the
    // plan inside budget (+slack for borderline oversubscription).
    let pick_kv = |ctx: usize, gpu_w: u64, slack: u64| -> (String, String, u64) {
        for (k, v, b) in kv_options(ctx) {
            let need = gpu_w
                .saturating_add(companion_bytes)
                .saturating_add(b)
                .saturating_add(compute_bytes);
            if need <= budget.saturating_add(slack) {
                return (k, v, b);
            }
        }
        kv_cheapest(ctx)
    };

    // Borderline full-offload: KV only grows with ctx, so walk the ladder
    // largest-first and keep the LARGEST ctx whose oversubscription stays
    // inside the band. Probing only the smallest candidate collapsed every
    // near-miss to 12k even when the same absolute overshoot bought a far
    // bigger window — a 3% miss at 12k is still a 3% miss at 60k.
    let borderline_ctx = if req.ngl_locked.is_none() {
        candidates.iter().copied().find(|&ctx| {
            let avail = budget.saturating_sub(
                companion_bytes
                    .saturating_add(kv_cheapest(ctx).2)
                    .saturating_add(compute_bytes),
            );
            let overshoot = gpu_weights.saturating_sub(avail);
            // ~3% of the weight footprint: covers estimator slop (compute
            // buffers, allocator granularity) without turning borderline
            // plans into silent shared-VRAM spilling (even for Qwen4).
            overshoot <= weights_bytes / 33
        })
    } else {
        None
    };
    crate::logging::log_info_backend(&format!(
        "[FIT-DBG] phase_a={:?} borderline={:?} budget={:.2}GiB weights={:.2}GiB compute={:.2}GiB companion={:.2}GiB",
        phase_a_ctx,
        borderline_ctx,
        budget as f64 / 1073741824.0,
        weights_bytes as f64 / 1073741824.0,
        compute_bytes as f64 / 1073741824.0,
        companion_bytes as f64 / 1073741824.0,
    ));
    // chosen = (ctx, exact_fit, kv_override). The KV override carries the
    // explicit winning cache types — Phase A already picked its rung,
    // borderline re-picks the mildest rung inside the oversubscription
    // band so a near-miss doesn't pay q4_0 when q8_0 still fits.
    let borderline_band = weights_bytes / 33;
    let chosen = match (phase_a_ctx, borderline_ctx) {
        (Some(a), Some(b)) if b >= a.saturating_mul(2) => Some((b, false)),
        (Some(a), _) => Some((a, true)),
        (None, b) => b.map(|c| (c, false)),
    };
    if let Some((ctx_final, exact)) = chosen {
        let (kv_k, kv_v, kv_final) = if exact {
            match &phase_a_kv_override {
                Some((k, v)) => {
                    let b = kv_at_t(ctx_final, k, v);
                    (k.clone(), v.clone(), b)
                }
                None => (
                    req.cache_type_k.clone(),
                    req.cache_type_v.clone(),
                    kv_at(ctx_final),
                ),
            }
        } else {
            pick_kv(ctx_final, gpu_weights, borderline_band)
        };
        let kv_ov = if kv_k == req.cache_type_k && kv_v == req.cache_type_v {
            None
        } else {
            Some((kv_k.clone(), kv_v.clone()))
        };
        return FitComputation {
            ctx_size: ctx_final,
            requested_ctx: requested_ctx,
            gpu_layers: req.ngl_locked.unwrap_or(-1),
            device_names: device_names.clone(),
            tensor_split: fractions.clone(),
            weights_bytes: total_weights_bytes,
            mmproj_bytes,
            draft_bytes,
            kv_bytes: kv_final,
            compute_bytes,
            budget_bytes: budget,
            total_layers,
            ctx_reduced: ctx_final < requested_ctx,
            partial_offload: false,
            n_cpu_moe: -1,
            moe_cache_mib: 0,
            moe_cache_host_mib: 0,
            cache_type_k: kv_ov
                .as_ref()
                .map(|(k, _)| k.clone())
                .unwrap_or_default(),
            cache_type_v: kv_ov
                .map(|(_, v)| v)
                .unwrap_or_default(),
            needs_fit: ctx_final < requested_ctx,
            fits_on_gpu: exact,
            cpu_only: false,
            cpu_bytes_estimate: 0,
            ram_exceeded: false,
            arch_class: String::new(),
            perf_class: String::new(),
            perf_note: String::new(),
            lever_trace: vec![format!(
                "{} ctx={} kv={}/{}",
                if exact { "phase_a_full_gpu" } else { "phase_a_borderline" },
                ctx_final,
                kv_k,
                kv_v
            )],
        };
    }

    // Largest ctx keeping >= (best_layers - slack) layers on the GPU.
    // slack ~6% of the layer count: a few CPU layers cost far less than
    // the context they unlock.
    let (ctx_final, gpu_layers) = match (total_layers, per_layer) {
        (Some(tl), Some(_)) if tl > 0 => {
            if let Some(n) = req.ngl_locked {
                // Pinned layer count: largest ctx that still fits it.
                let want = (n.max(0) as i64).min(tl as i64);
                let mut pick = *candidates.last().unwrap_or(&cpu_ctx);
                for &ctx in candidates {
                    if layers_fitting(ctx).unwrap_or(0) >= want {
                        pick = ctx;
                        break;
                    }
                }
                (pick, n)
            } else {
                let best = candidates
                    .iter()
                    .filter_map(|&c| layers_fitting(c))
                    .max()
                    .unwrap_or(0);
                let slack = (tl as i64 / 16).max(1);
                let floor = (best - slack).max(1);
                let mut pick = None;
                for &ctx in candidates {
                    if let Some(l) = layers_fitting(ctx) {
                        if l >= floor {
                            pick = Some((ctx, l.min(tl as i64) as i32));
                            break;
                        }
                    }
                }
                pick.unwrap_or_else(|| {
                    let ctx = *candidates.last().unwrap_or(&cpu_ctx);
                    let l = layers_fitting(ctx).unwrap_or(0).clamp(0, tl as i64) as i32;
                    (ctx, l)
                })
            }
        }
        _ => (
            *candidates.last().unwrap_or(&cpu_ctx),
            req.ngl_locked.unwrap_or(-1),
        ),
    };
    // Mildest KV rung that still fits THIS plan's GPU footprint — the
    // layer count was sized on the cheapest rung, so a milder type may
    // not fit and the ladder falls through to q4_0 as needed.
    let gpu_w_final = match (total_layers, gpu_layers) {
        (Some(tl), l) if tl > 0 && l >= 0 => {
            weights_bytes.saturating_mul(l as u64) / tl as u64
        }
        _ => weights_bytes,
    };
    let (kv_k, kv_v, kv_final) = pick_kv(ctx_final, gpu_w_final, 0);
    let kv_override = if kv_k == req.cache_type_k && kv_v == req.cache_type_v {
        None
    } else {
        Some((kv_k.clone(), kv_v.clone()))
    };
    let partial = gpu_layers >= 0
        && total_layers.map(|tl| gpu_layers < tl as i32).unwrap_or(true);
    let ctx_reduced = ctx_final < requested_ctx;

    FitComputation {
        ctx_size: ctx_final,
        requested_ctx: requested_ctx,
        gpu_layers,
        device_names: device_names.clone(),
        tensor_split: fractions.clone(),
        weights_bytes: total_weights_bytes,
        mmproj_bytes,
        draft_bytes,
        kv_bytes: kv_final,
        compute_bytes,
        budget_bytes: budget,
        total_layers,
        ctx_reduced,
        partial_offload: partial,
        n_cpu_moe: -1,
        moe_cache_mib: 0,
        moe_cache_host_mib: 0,
        cache_type_k: kv_override
            .as_ref()
            .map(|(k, _)| k.clone())
            .unwrap_or_default(),
        cache_type_v: kv_override
            .map(|(_, v)| v)
            .unwrap_or_default(),
        needs_fit: ctx_reduced || partial,
        fits_on_gpu: false,
        cpu_only: false,
        cpu_bytes_estimate: 0,
        ram_exceeded: false,
        arch_class: String::new(),
        perf_class: String::new(),
        perf_note: String::new(),
        lever_trace: vec![format!(
            "phase_b_partial ctx={} gpu_layers={}/{} kv={}/{}",
            ctx_final,
            gpu_layers,
            total_layers.map(|t| t.to_string()).unwrap_or_else(|| "?".into()),
            kv_k,
            kv_v
        )],
    }
    };

    let locked_candidates = ctx_candidates(requested_ctx, req.ctx_locked);
    let mut out = solve(&locked_candidates);

    // A pinned context is a preference, not a hard floor: it is only kept
    // while some GPU offload plan still works at the requested size. When
    // the locked plan leaves zero layers on the GPU the model does not
    // fit there at all — retry with the full reduction ladder so the
    // context can shrink (down to MIN_FIT_CTX) instead of falling back to
    // pure CPU inference.
    if req.ctx_locked && out.gpu_layers == 0 {
        let open_candidates = ctx_candidates(requested_ctx, false);
        out = solve(&open_candidates);
    }

    // CPU-resident weight estimate: the VRAM budget ignores system RAM,
    // but CPU-offloaded tensors (MoE experts, partial layers, CPU-only)
    // must live in RAM — or page from disk, which is brutally slow.
    // Compare against CURRENTLY available RAM minus headroom for the OS
    // and the app itself; exceeding it does not block the plan (Windows
    // pagefile may absorb it) but is reported so the UI can warn.
    let cpu_bytes = if out.cpu_only {
        weights_bytes.saturating_add(out.kv_bytes)
    } else if out.n_cpu_moe > 0 {
        // Expert bytes of the first n_cpu_moe layers stay in RAM.
        match (
            total_layers,
            dims.as_ref().and_then(|d| moe_gpu_weights_bytes(d, weights_bytes)),
        ) {
            (Some(layers), Some(dense_gpu)) if layers > 0 => {
                let per_layer_expert = weights_bytes.saturating_sub(dense_gpu) / layers;
                per_layer_expert.saturating_mul(out.n_cpu_moe as u64)
            }
            _ => 0,
        }
    } else if out.partial_offload && out.gpu_layers >= 0 {
        match total_layers {
            Some(tl) if tl > 0 => {
                let cpu_layers = (tl as i64 - out.gpu_layers as i64).max(0) as u64;
                weights_bytes.saturating_mul(cpu_layers) / tl as u64
            }
            _ => weights_bytes / 2,
        }
    } else {
        0
    };
    out.cpu_bytes_estimate = cpu_bytes;
    out.ram_exceeded = cpu_bytes > 0 && cpu_bytes > ram_usable;
    if out.ram_exceeded {
        println!(
            "[FIT] WARNING: plan needs ~{:.1} GiB in CPU RAM but only ~{:.1} GiB usable — expect heavy paging",
            cpu_bytes as f64 / 1073741824.0,
            ram_usable as f64 / 1073741824.0
        );
    }
    let (pc, pn) = classify_perf(&out);
    if pc != "good" {
        println!(
            "[FIT] perf={} note={} arch={} partial={} n_cpu_moe={} fits_gpu={}",
            pc, pn, out.arch_class, out.partial_offload, out.n_cpu_moe, out.fits_on_gpu
        );
    }
    finalize_fit(out, dims.as_ref(), &arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_fit() -> FitComputation {
        FitComputation {
            ctx_size: 32_000,
            requested_ctx: 32_000,
            gpu_layers: -1,
            device_names: vec![],
            tensor_split: vec![],
            weights_bytes: 0,
            mmproj_bytes: 0,
            draft_bytes: 0,
            kv_bytes: 0,
            compute_bytes: 0,
            budget_bytes: 0,
            total_layers: None,
            ctx_reduced: false,
            partial_offload: false,
            n_cpu_moe: -1,
            moe_cache_mib: 0,
            moe_cache_host_mib: 0,
            cache_type_k: String::new(),
            cache_type_v: String::new(),
            needs_fit: false,
            fits_on_gpu: true,
            cpu_only: false,
            cpu_bytes_estimate: 0,
            ram_exceeded: false,
            arch_class: String::new(),
            perf_class: String::new(),
            perf_note: String::new(),
            lever_trace: Vec::new(),
        }
    }

    #[test]
    fn perf_full_gpu_is_good() {
        let (pc, pn) = classify_perf(&base_fit());
        assert_eq!((pc, pn), ("good", "full_gpu"));
    }

    #[test]
    fn perf_cpu_only_is_very_slow() {
        let mut f = base_fit();
        f.cpu_only = true;
        f.fits_on_gpu = false;
        let (pc, pn) = classify_perf(&f);
        assert_eq!((pc, pn), ("very_slow", "cpu_only"));
    }

    #[test]
    fn perf_ram_exceeded_beats_partial() {
        let mut f = base_fit();
        f.partial_offload = true;
        f.fits_on_gpu = false;
        f.ram_exceeded = true;
        let (pc, pn) = classify_perf(&f);
        assert_eq!((pc, pn), ("very_slow", "ram_exceeded"));
    }

    #[test]
    fn perf_dense_partial_is_slow() {
        let mut f = base_fit();
        f.partial_offload = true;
        f.fits_on_gpu = false;
        let (pc, pn) = classify_perf(&f);
        assert_eq!((pc, pn), ("slow", "partial_offload"));
    }

    #[test]
    fn perf_moe_expert_offload_depends_on_cache() {
        let mut f = base_fit();
        f.fits_on_gpu = false;
        f.n_cpu_moe = 20;
        f.moe_cache_mib = 2048;
        assert_eq!(classify_perf(&f), ("ok", "moe_expert_offload"));
        f.moe_cache_mib = 0;
        assert_eq!(classify_perf(&f), ("degraded", "moe_cpu_experts"));
    }

    #[test]
    fn perf_borderline_is_ok() {
        let mut f = base_fit();
        f.fits_on_gpu = false; // borderline overshoot: needs_fit stays false
        f.needs_fit = false;
        assert_eq!(classify_perf(&f), ("ok", "borderline_vram"));
    }

    #[test]
    fn arch_class_detection() {
        use crate::models::gguf_meta::GgufDims;
        let dims = |expert, ssm, interval| GgufDims {
            block_count: Some(40),
            embedding_length: None,
            head_count: None,
            head_count_kv: None,
            full_attention_interval: interval,
            ssm_inner_size: ssm,
            ssm_state_size: ssm,
            expert_count: expert,
            expert_feed_forward_length: None,
            feed_forward_length: None,
            sliding_window: None,
            sliding_window_pattern: None,
            key_length: None,
            value_length: None,
        };
        assert_eq!(arch_class(Some(&dims(Some(128), None, None)), "qwen3moe"), "moe");
        assert_eq!(arch_class(Some(&dims(None, Some(4096), Some(4))), "qwen35"), "hybrid");
        assert_eq!(arch_class(Some(&dims(None, None, None)), "qwen3"), "dense");
        assert_eq!(arch_class(None, "qwen35"), "hybrid");
        assert_eq!(arch_class(None, "llama"), "unknown");
    }
}
