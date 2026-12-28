// GpuAllocationService — turns a user-facing GpuPlacement into:
//   1. a feasibility report (per-device VRAM estimates, never a naive
//      "sum of VRAM" check — weights are split by tensor fractions, KV by
//      split mode, and each device keeps its own headroom),
//   2. concrete llama-server arguments (--device/--split-mode/
//      --tensor-split/--main-gpu/--fit/-nkvo/-cmoe).
//
// Honest constraints honoured here:
//   - VRAM "available" comes from DXGI AvailableForReservation (what Windows
//     will actually let us reserve), falling back to budget-used.
//   - Estimates are conservative and labelled as estimates; llama.cpp's own
//     --fit remains the final authority at load time.
use crate::gpu::compatibility;
use crate::gpu::types::{
    GpuDevice, GpuPlacement, PlacementMode, PlacementReport, SplitMode,
};
use std::path::Path;

const MIB: u64 = 1024 * 1024;

/// Resolved, ready-to-emit llama.cpp arguments for one placement.
#[derive(Debug, Clone)]
pub struct ResolvedPlacement {
    /// Original placement mode (Auto | Devices | CpuOnly).
    pub mode: PlacementMode,
    /// --device names in emission order.
    pub device_names: Vec<String>,
    /// Position of the main GPU inside device_names (--main-gpu value).
    pub main_pos: Option<usize>,
    /// Effective --n-gpu-layers value (-1 auto, 0 CPU, N layers).
    pub gpu_layers: i32,
    pub split_mode: SplitMode,
    /// Fractions aligned with device_names (empty = llama.cpp default).
    pub tensor_split: Vec<f64>,
    pub fit: bool,
    pub fit_target_mib: u32,
    pub kv_offload: bool,
    pub cpu_moe: bool,
    pub n_cpu_moe: i32,
}

/// Estimated memory footprint of a model.
#[derive(Debug, Clone, Default)]
pub struct ModelEstimate {
    /// Total GGUF payload bytes (weights + metadata), all shards included.
    pub weights_bytes: u64,
    /// Estimated KV cache bytes for the requested context, if metadata known.
    pub kv_cache_bytes: Option<u64>,
    /// Estimated compute/graph buffer bytes.
    pub compute_bytes: u64,
    /// Total layers from GGUF metadata (for CPU-offload estimates).
    pub total_layers: Option<u64>,
    /// True when GGUF dims were unavailable and KV is a heuristic.
    pub kv_is_heuristic: bool,
}

/// Bytes per KV-cache element for each supported cache type (approximate,
/// including quantization scales).
fn kv_element_size(cache_type: &str) -> f64 {
    match cache_type.to_lowercase().as_str() {
        "f32" => 4.0,
        "f16" | "bf16" => 2.0,
        "q8_0" => 1.0625,
        "q5_0" | "q5_1" => 0.75,
        "q4_0" | "q4_1" | "iq4_nl" => 0.6,
        _ => 2.0,
    }
}

/// Sum the size of a GGUF file plus its sibling shards
/// (`name-00001-of-00003.gguf` pattern in the same directory).
pub fn model_total_bytes(model_path: &Path) -> u64 {
    // canonicalize() yields \\?\ verbatim paths that std::fs rejects here.
    let model_path = &crate::paths::fs_friendly(model_path);
    let mut total = std::fs::metadata(model_path)
        .map(|m| m.len())
        .unwrap_or(0);
    if let (Some(dir), Some(name)) = (model_path.parent(), model_path.file_name()) {
        let name = name.to_string_lossy();
        // Shard stem: strip the full trailing "-0000N-of-0000M" suffix.
        // rfind("-of-") alone leaves the shard index ("...-00001") in the
        // stem, so siblings ("...-00002-...") never match the prefix
        // check below and split GGUFs were undercounted by ~half — which
        // shrank the readiness deadline and corrupted fit weight
        // estimates for every sharded model.
        let stem = if let Some(pos) = name.rfind("-of-") {
            let head = &name[..pos];
            let tail = &name[pos + 4..];
            let tail_is_digits = tail
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .map(|d| !d.is_empty())
                .unwrap_or(false);
            match head.rfind('-') {
                Some(dash)
                    if tail_is_digits
                        && head[dash + 1..].chars().all(|c| c.is_ascii_digit()) =>
                {
                    head[..dash].to_string()
                }
                _ => head.to_string(),
            }
        } else {
            name.trim_end_matches(".gguf").to_string()
        };
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if fname == name {
                    continue;
                }
                // sibling shard: same stem prefix + "-NNNNN-of-" pattern
                if fname.starts_with(&format!("{}-", stem)) && fname.contains("-of-") {
                    total += e.metadata().map(|m| m.len()).unwrap_or(0);
                }
            }
        }
    }
    total
}

/// Estimate KV cache bytes: K+V × layers × kv_dim × ctx × elem_size.
/// kv_dim = head_count_kv × per-head K (or V) length. Explicit GGUF
/// `attention.key_length`/`value_length` win over the embd/head_count
/// fallback — GQA models can declare a smaller KV head dim (e.g.
/// muse-glimmer: 128 vs the 208 the fallback assumes).
///
/// Sliding-window layers (`attention.sliding_window` + the per-layer
/// `sliding_window_pattern` bool array, true = SWA) keep at most
/// `window` tokens of KV per sequence — on hybrid SWA models this is
/// the difference between ~0.5 GiB and ~4 GiB at large contexts.
pub(crate) fn estimate_kv_bytes(
    dims: &crate::models::gguf_meta::GgufDims,
    ctx_size: usize,
    cache_type_k: &str,
    cache_type_v: &str,
) -> Option<u64> {
    let layers = dims.block_count?;
    let embd = dims.embedding_length?;
    let heads = dims.head_count.unwrap_or(0);
    let kv_heads = dims.head_count_kv.unwrap_or(heads).max(1);
    if layers == 0 || embd == 0 || ctx_size == 0 {
        return None;
    }
    let head_dim = if heads > 0 { embd / heads } else { embd };
    let kv_dim_k = dims
        .key_length
        .map(|k| k * kv_heads)
        .unwrap_or(head_dim * kv_heads);
    let kv_dim_v = dims
        .value_length
        .map(|v| v * kv_heads)
        .unwrap_or(head_dim * kv_heads);
    if kv_dim_k == 0 || kv_dim_v == 0 {
        return None;
    }
    let bytes_k = kv_element_size(cache_type_k);
    let bytes_v = kv_element_size(cache_type_v);

    // Hybrid architectures (qwen3next, qwen35, …) keep a per-token KV
    // cache only on their full-attention layers (`full_attention_interval`).
    // The remaining recurrent layers hold a fixed-size state per sequence
    // instead of ctx-proportional KV — counting them as KV overestimates
    // memory by ~4x on those models.
    let interval = dims.full_attention_interval.unwrap_or(0);
    let attn_layers = if interval > 1 {
        layers.div_ceil(interval)
    } else {
        layers
    };
    let recr_layers = layers.saturating_sub(attn_layers);
    let recr_state_bytes = match (dims.ssm_inner_size, dims.ssm_state_size) {
        (Some(i), Some(s)) if i > 0 && s > 0 => recr_layers
            .saturating_mul(i)
            .saturating_mul(s)
            .saturating_mul(4),
        // Fallback when SSM dims are unreadable: ~1 KiB per embd element.
        _ => recr_layers.saturating_mul(embd).saturating_mul(1024),
    };

    // Sliding-window attention: flagged layers retain at most `window`
    // tokens of KV. The per-layer bool pattern is the only reliable
    // source; a declared window WITHOUT a pattern stays conservative
    // (every attention layer treated as full-context).
    let window = dims.sliding_window.unwrap_or(0);
    let (full_attn, swa_attn) = match (&dims.sliding_window_pattern, window) {
        (Some(pat), w) if w > 0 => {
            let swa = pat
                .iter()
                .take(layers as usize)
                .filter(|b| **b)
                .count()
                .min(attn_layers as usize) as u64;
            (attn_layers.saturating_sub(swa), swa)
        }
        _ => (attn_layers, 0),
    };
    let window = window.max(1) as u64;
    let eff_layer_tokens = full_attn.saturating_mul(ctx_size as u64)
        + swa_attn.saturating_mul((ctx_size as u64).min(window));

    // K and V may use different types/dims: size each side separately.
    let per_layer_token = kv_dim_k as f64 * bytes_k + kv_dim_v as f64 * bytes_v;
    Some((eff_layer_tokens as f64 * per_layer_token) as u64 + recr_state_bytes)
}

/// Build a memory estimate for a GGUF model file.
pub fn estimate_model(model_path: &Path, ctx_size: usize, cache_k: &str, cache_v: &str) -> ModelEstimate {
    let weights_bytes = model_total_bytes(model_path);
    let dims = crate::models::gguf_meta::read_dims(model_path);
    let (kv, heuristic, layers) = match &dims {
        Some(d) => {
            let est = estimate_kv_bytes(d, ctx_size, cache_k, cache_v);
            match est {
                Some(b) => (Some(b), false, d.block_count),
                None => (None, true, d.block_count),
            }
        }
        None => (None, true, None),
    };
    // Compute/graph buffer: llama.cpp allocates workspace proportional to
    // batch × model width. 8 % of weights + 256 MiB floor is a safe guess.
    let compute_bytes = (weights_bytes / 12).max(256 * MIB);
    ModelEstimate {
        weights_bytes,
        kv_cache_bytes: kv,
        compute_bytes,
        total_layers: layers,
        kv_is_heuristic: heuristic,
    }
}

/// Usable capacity of one GPU for OUR allocations: dedicated total minus
/// current usage is the honest free VRAM. Budget/AvailableForReservation
/// figures are reservation caps and can be far more conservative than
/// what the driver will actually grant (WDDM, consumer cards) — they are
/// only a fallback when real usage is unknown.
pub(crate) fn usable_capacity(gpu: &GpuDevice) -> Option<u64> {
    if let Some(used) = gpu.vram_used_bytes {
        return Some(gpu.vram_total_bytes.saturating_sub(used));
    }
    if let (Some(budget), Some(used)) = (gpu.vram_budget_bytes, gpu.vram_used_bytes) {
        return Some(budget.saturating_sub(used));
    }
    gpu.vram_available_bytes.or(Some(gpu.vram_total_bytes))
}

/// Distribute `total` bytes across `weights` fractions (normalized).
fn split_by_fractions(total: u64, fractions: &[f64]) -> Vec<u64> {
    if fractions.is_empty() {
        return vec![total];
    }
    let sum: f64 = fractions.iter().sum();
    if sum <= 0.0 {
        let n = fractions.len().max(1) as u64;
        return vec![total / n; fractions.len()];
    }
    let mut out: Vec<u64> = fractions
        .iter()
        .map(|f| (total as f64 * (f / sum)) as u64)
        .collect();
    // assign remainder to the last device to avoid drift
    let assigned: u64 = out.iter().sum();
    if let Some(last) = out.last_mut() {
        *last = last.saturating_add(total.saturating_sub(assigned));
    }
    out
}

/// Normalize tensor_split fractions to the device count (pad/truncate).
fn normalized_fractions(placement: &GpuPlacement, n: usize) -> Vec<f64> {
    if placement.tensor_split.is_empty() || n == 0 {
        return Vec::new();
    }
    let mut f: Vec<f64> = placement
        .tensor_split
        .iter()
        .take(n)
        .cloned()
        .collect();
    while f.len() < n {
        f.push(0.0);
    }
    f
}

/// Resolve a placement into concrete llama.cpp arguments.
/// `devices` is the current GPU list (for DXGI→llama name resolution).
pub fn resolve(placement: &GpuPlacement, devices: &[GpuDevice]) -> (ResolvedPlacement, Vec<String>) {
    let mut errors = Vec::new();

    match placement.mode {
        PlacementMode::CpuOnly => {
            return (
                ResolvedPlacement {
                    mode: PlacementMode::CpuOnly,
                    device_names: Vec::new(),
                    main_pos: None,
                    gpu_layers: 0,
                    split_mode: SplitMode::None,
                    tensor_split: Vec::new(),
                    fit: false,
                    fit_target_mib: placement.fit_target_mib,
                    kv_offload: false,
                    cpu_moe: false,
                    n_cpu_moe: -1,
                },
                errors,
            );
        }
        PlacementMode::Auto => {
            return (
                ResolvedPlacement {
                    mode: PlacementMode::Auto,
                    device_names: Vec::new(), // llama.cpp picks all devices
                    main_pos: None,
                    gpu_layers: placement.gpu_layers,
                    split_mode: SplitMode::Layer,
                    tensor_split: Vec::new(),
                    fit: placement.fit,
                    fit_target_mib: placement.fit_target_mib,
                    kv_offload: placement.kv_offload,
                    cpu_moe: placement.cpu_moe,
                    n_cpu_moe: placement.n_cpu_moe,
                },
                errors,
            );
        }
        PlacementMode::Devices => {}
    }

    let (names, main_pos, resolve_errors) = compatibility::resolve_devices(placement, devices);
    errors.extend(resolve_errors);

    let gpu_layers = if placement.gpu_layers == -2 {
        -1 // "all" normalised to auto
    } else {
        placement.gpu_layers
    };

    let fractions = normalized_fractions(placement, names.len());
    let split_mode = if names.len() <= 1 {
        SplitMode::None
    } else {
        placement.split_mode
    };

    (
        ResolvedPlacement {
            mode: PlacementMode::Devices,
            device_names: names,
            main_pos,
            gpu_layers,
            split_mode,
            tensor_split: fractions,
            fit: placement.fit,
            fit_target_mib: placement.fit_target_mib,
            kv_offload: placement.kv_offload,
            cpu_moe: placement.cpu_moe,
            n_cpu_moe: placement.n_cpu_moe,
        },
        errors,
    )
}

/// Validate a placement against current hardware and an optional model
/// estimate (built by the caller via `estimate_model` when needed).
pub fn validate(
    placement: &GpuPlacement,
    devices: &[GpuDevice],
    estimate: Option<ModelEstimate>,
) -> PlacementReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let (resolved, resolve_errors) = resolve(placement, devices);
    errors.extend(resolve_errors);

    // ---- CPU-only path ----
    if placement.mode == PlacementMode::CpuOnly {
        if let Some(est) = estimate {
            // weights must fit in RAM with headroom; KV too when not offloaded
            let need = est.weights_bytes + est.kv_cache_bytes.unwrap_or(0) + est.compute_bytes;
            let avail = crate::system::memory::system_memory()
                .map(|m| m.avail_phys_bytes)
                .unwrap_or(0);
            if need > avail {
                errors.push(format!(
                    "CPU-only needs ~{} but only {} RAM available",
                    fmt_bytes(need),
                    fmt_bytes(avail)
                ));
            }
        }
        return PlacementReport {
            feasible: errors.is_empty(),
            errors,
            warnings,
            per_device_estimate_bytes: Vec::new(),
            per_device_capacity_bytes: Vec::new(),
            resolved_device_names: Vec::new(),
            estimated_gpu_bytes: None,
            auto_suggested: false,
        };
    }

    // ---- Auto mode: always "feasible" thanks to --fit, but warn honestly ----
    if placement.mode == PlacementMode::Auto {
        if !placement.fit {
            warnings.push(
                "Auto placement without --fit may OOM on small GPUs; llama.cpp will use its defaults"
                    .to_string(),
            );
        }
        let usable = compatibility::usable_devices(devices);
        if usable.is_empty() {
            warnings.push(
                "No GPU visible to llama.cpp — model will run on CPU".to_string(),
            );
        }
        return PlacementReport {
            feasible: true,
            errors,
            warnings,
            per_device_estimate_bytes: Vec::new(),
            per_device_capacity_bytes: Vec::new(),
            resolved_device_names: usable.iter().map(|(_, n)| n.clone()).collect(),
            estimated_gpu_bytes: estimate.map(|e| e.weights_bytes + e.kv_cache_bytes.unwrap_or(0) + e.compute_bytes),
            auto_suggested: true,
        };
    }

    // ---- Devices mode: per-device VRAM accounting ----
    if resolved.device_names.is_empty() && errors.is_empty() {
        errors.push("No usable GPU selected".to_string());
    }

    let n = resolved.device_names.len();
    let fractions = if resolved.tensor_split.is_empty() {
        vec![1.0 / n.max(1) as f64; n]
    } else {
        resolved.tensor_split.clone()
    };

    // GPU objects in --device order
    let mut gpus_in_order: Vec<&GpuDevice> = Vec::new();
    for name in &resolved.device_names {
        // find the DXGI gpu that produced this llama device name
        let gpu = devices.iter().find(|d| {
            compatibility::preferred_device_name(d).as_deref() == Some(name.as_str())
        });
        match gpu {
            Some(g) => gpus_in_order.push(g),
            None => errors.push(format!("Cannot map llama device {} back to a GPU", name)),
        }
    }

    let est = estimate.unwrap_or_default();
    let kv_bytes = if placement.kv_offload {
        est.kv_cache_bytes.unwrap_or(0)
    } else {
        0
    };
    if est.kv_is_heuristic && placement.kv_offload {
        warnings.push(
            "KV cache size estimated (GGUF metadata incomplete) — actual usage may differ".to_string(),
        );
    }
    let gpu_total = est.weights_bytes + kv_bytes + est.compute_bytes;

    let mut per_device_est = Vec::new();
    let mut per_device_cap = Vec::new();

    // weights split follows tensor fractions (llama.cpp semantics);
    // KV follows the same split for layer/row/tensor modes.
    let weight_shares = split_by_fractions(est.weights_bytes, &fractions);
    let kv_shares = split_by_fractions(kv_bytes, &fractions);
    let compute_shares = split_by_fractions(est.compute_bytes, &fractions);

    for (i, gpu) in gpus_in_order.iter().enumerate() {
        let cap = usable_capacity(gpu).unwrap_or(0);
        let est_i = weight_shares.get(i).copied().unwrap_or(0)
            + kv_shares.get(i).copied().unwrap_or(0)
            + compute_shares.get(i).copied().unwrap_or(0);
        per_device_est.push(est_i);
        per_device_cap.push(cap);

        if cap == 0 {
            errors.push(format!("{} reports no reservable VRAM", gpu.name));
            continue;
        }
        let fit_target = placement.fit_target_mib as u64 * MIB;
        let required = (est_i as f64 * (1.0 + placement.vram_reserve_pct.max(0.0) / 100.0)) as u64
            + fit_target;
        if required > cap {
            errors.push(format!(
                "{} needs ~{} but only ~{} reservable ({}% reserve + {} MiB fit margin)",
                gpu.name,
                fmt_bytes(est_i),
                fmt_bytes(cap),
                placement.vram_reserve_pct,
                placement.fit_target_mib
            ));
        } else {
            let headroom = cap.saturating_sub(required);
            if headroom < est_i / 4 {
                warnings.push(format!(
                    "{} will be tight: ~{} free after estimate",
                    gpu.name,
                    fmt_bytes(headroom)
                ));
            }
        }
    }

    if n > 1 && !compatibility::split_mode_needs_multi(resolved.split_mode) {
        warnings.push(
            "Multiple GPUs selected with split-mode 'none' — only the main GPU will be used"
                .to_string(),
        );
    }
    if resolved.split_mode == SplitMode::Tensor {
        warnings.push(
            "Tensor split is experimental in llama.cpp — prefer 'layer' for stability".to_string(),
        );
    }
    if resolved.gpu_layers >= 0 && est.total_layers.is_some() {
        let offloaded = resolved.gpu_layers.min(est.total_layers.unwrap() as i32);
        if offloaded < est.total_layers.unwrap() as i32 {
            warnings.push(format!(
                "{} of {} layers stay on CPU — expect slower generation",
                est.total_layers.unwrap() - offloaded.max(0) as u64,
                est.total_layers.unwrap()
            ));
        }
    }

    PlacementReport {
        feasible: errors.is_empty(),
        errors,
        warnings,
        per_device_estimate_bytes: per_device_est,
        per_device_capacity_bytes: per_device_cap,
        resolved_device_names: resolved.device_names.clone(),
        estimated_gpu_bytes: Some(gpu_total),
        auto_suggested: false,
    }
}

/// Automatic placement suggestion: pick the best feasible configuration.
/// Never pretends VRAMs add up — each device is checked individually.
pub fn auto_place(
    estimate: &ModelEstimate,
    devices: &[GpuDevice],
) -> GpuPlacement {
    // Usable GPUs with a llama.cpp backend, sorted by usable capacity desc.
    let mut usable: Vec<&GpuDevice> = devices
        .iter()
        .filter(|d| !d.is_software && compatibility::preferred_device_name(d).is_some())
        .collect();
    usable.sort_by_key(|d| std::cmp::Reverse(usable_capacity(d).unwrap_or(0)));

    if usable.is_empty() {
        return GpuPlacement {
            mode: PlacementMode::CpuOnly,
            ..Default::default()
        };
    }

    let kv = estimate.kv_cache_bytes.unwrap_or(0);
    let total_need = estimate.weights_bytes + kv + estimate.compute_bytes;

    // 1) Single best GPU fits everything?
    if let Some(gpu) = usable.first() {
        let cap = usable_capacity(gpu).unwrap_or(0);
        let required = (total_need as f64 * 1.10) as u64 + 1024 * MIB;
        if required <= cap {
            return GpuPlacement {
                mode: PlacementMode::Devices,
                devices: vec![gpu.dxgi_index],
                main_gpu: Some(gpu.dxgi_index),
                split_mode: SplitMode::None,
                gpu_layers: -1,
                fit: true,
                ..Default::default()
            };
        }
    }

    // 2) Multi-GPU layer split across all usable GPUs.
    if usable.len() > 1 {
        let caps: Vec<u64> = usable.iter().map(|g| usable_capacity(g).unwrap_or(0)).collect();
        let cap_sum: u64 = caps.iter().sum();
        // weights split proportional to capacity; KV follows layers split
        let need = total_need;
        let mut fits = true;
        for (i, _gpu) in usable.iter().enumerate() {
            let share = if cap_sum > 0 {
                need as f64 * (caps[i] as f64 / cap_sum as f64)
            } else {
                need as f64 / usable.len() as f64
            };
            let required = (share * 1.10) as u64 + 1024 * MIB;
            if required > caps[i] {
                fits = false;
                break;
            }
        }
        if fits {
            let fractions: Vec<f64> = caps.iter().map(|c| *c as f64).collect();
            return GpuPlacement {
                mode: PlacementMode::Devices,
                devices: usable.iter().map(|g| g.dxgi_index).collect(),
                main_gpu: Some(usable[0].dxgi_index),
                split_mode: SplitMode::Layer,
                tensor_split: fractions,
                gpu_layers: -1,
                fit: true,
                ..Default::default()
            };
        }
    }

    // 3) Partial offload: all usable GPUs + --fit lets llama.cpp reduce
    //    layers to what fits; the rest runs on CPU (honest GPU+CPU hybrid).
    let devices_idx: Vec<u32> = usable.iter().map(|g| g.dxgi_index).collect();
    let fractions: Vec<f64> = usable
        .iter()
        .map(|g| usable_capacity(g).unwrap_or(1).max(1) as f64)
        .collect();
    GpuPlacement {
        mode: PlacementMode::Devices,
        devices: devices_idx,
        main_gpu: usable.first().map(|g| g.dxgi_index),
        split_mode: if usable.len() > 1 { SplitMode::Layer } else { SplitMode::None },
        tensor_split: fractions,
        gpu_layers: -1,
        fit: true,
        ..Default::default()
    }
}

/// Append the llama-server arguments implied by a resolved placement.
/// Call AFTER the base args vec is built; device flags come last so they
/// win over any earlier defaults.
///
/// Returns the effective --n-gpu-layers override (None = keep caller value).
pub fn append_args(args: &mut Vec<String>, r: &ResolvedPlacement) -> Option<i32> {
    match r.mode {
        PlacementMode::CpuOnly => {
            args.push("--device".to_string());
            args.push("none".to_string());
            return Some(0);
        }
        PlacementMode::Auto => {
            // No --device: llama.cpp enumerates all usable devices itself.
            // --fit adjusts layers/ctx/batch to fit device memory.
        }
        PlacementMode::Devices => {
            if r.device_names.is_empty() {
                // Resolution failed upstream; fall back to auto rather than
                // emitting an invalid --device "".
                args.push("--fit".to_string());
                args.push(if r.fit { "on" } else { "off" }.to_string());
                return Some(r.gpu_layers);
            }
            args.push("--device".to_string());
            args.push(r.device_names.join(","));
            args.push("--split-mode".to_string());
            args.push(r.split_mode.as_str().to_string());
            if r.device_names.len() > 1 && !r.tensor_split.is_empty() {
                args.push("--tensor-split".to_string());
                args.push(
                    r.tensor_split
                        .iter()
                        .map(|f| format!("{}", f))
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            if let Some(pos) = r.main_pos {
                args.push("--main-gpu".to_string());
                args.push(pos.to_string());
            }
        }
    }

    if r.fit {
        args.push("--fit".to_string());
        args.push("on".to_string());
        args.push("--fit-target".to_string());
        args.push(r.fit_target_mib.to_string());
    } else {
        args.push("--fit".to_string());
        args.push("off".to_string());
    }

    if !r.kv_offload {
        args.push("--no-kv-offload".to_string());
    }
    if r.cpu_moe {
        args.push("--cpu-moe".to_string());
    }
    if r.n_cpu_moe >= 0 {
        args.push("--n-cpu-moe".to_string());
        args.push(r.n_cpu_moe.to_string());
    }

    match r.mode {
        PlacementMode::Auto | PlacementMode::Devices => Some(r.gpu_layers),
        PlacementMode::CpuOnly => Some(0),
    }
}

/// Built-in hardware profiles seeded into the DB.
pub fn builtin_profiles() -> Vec<crate::gpu::types::GpuProfile> {
    let now = chrono::Utc::now().to_rfc3339();
    vec![
        crate::gpu::types::GpuProfile {
            id: "auto".to_string(),
            name: "Automatic".to_string(),
            placement: GpuPlacement {
                mode: PlacementMode::Auto,
                fit: true,
                ..Default::default()
            },
            builtin: true,
            updated_at: now.clone(),
        },
        crate::gpu::types::GpuProfile {
            id: "performance".to_string(),
            name: "Max performance".to_string(),
            placement: GpuPlacement {
                mode: PlacementMode::Auto,
                fit: true,
                fit_target_mib: 512,
                vram_reserve_pct: 2.0,
                ..Default::default()
            },
            builtin: true,
            updated_at: now.clone(),
        },
        crate::gpu::types::GpuProfile {
            id: "vram_saver".to_string(),
            name: "VRAM saver".to_string(),
            placement: GpuPlacement {
                mode: PlacementMode::Auto,
                fit: true,
                fit_target_mib: 2048,
                vram_reserve_pct: 15.0,
                kv_offload: true,
                ..Default::default()
            },
            builtin: true,
            updated_at: now.clone(),
        },
        crate::gpu::types::GpuProfile {
            id: "multi_gpu".to_string(),
            name: "Multi-GPU".to_string(),
            placement: GpuPlacement {
                mode: PlacementMode::Devices,
                split_mode: SplitMode::Layer,
                fit: true,
                ..Default::default()
            },
            builtin: true,
            updated_at: now.clone(),
        },
        crate::gpu::types::GpuProfile {
            id: "cpu_only".to_string(),
            name: "CPU only".to_string(),
            placement: GpuPlacement {
                mode: PlacementMode::CpuOnly,
                ..Default::default()
            },
            builtin: true,
            updated_at: now,
        },
    ]
}

/// Format bytes for human-readable report messages.
pub fn fmt_bytes(b: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let v = b as f64;
    if v >= GIB {
        format!("{:.1} GiB", v / GIB)
    } else if v >= MIB {
        format!("{:.0} MiB", v / MIB)
    } else {
        format!("{} B", b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_file(p: &Path, len: usize) {
        fs::write(p, vec![0u8; len]).unwrap();
    }

    #[test]
    fn model_total_bytes_sums_all_shards() {
        let dir = std::env::temp_dir().join(format!(
            "auralyne_shard_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Two-shard GGUF: the second shard must be counted. Regression:
        // the stem used to keep "-00001", so shard 2 never matched.
        let s1 = dir.join("Model-UD-IQ2_XXS-00001-of-00002.gguf");
        let s2 = dir.join("Model-UD-IQ2_XXS-00002-of-00002.gguf");
        write_file(&s1, 1000);
        write_file(&s2, 2000);
        // Non-shard siblings must NOT be counted (draft head, mmproj…).
        write_file(&dir.join("dflash-Model-Q8_0.gguf"), 500);
        write_file(&dir.join("mmproj-F16.gguf"), 700);

        assert_eq!(model_total_bytes(&s1), 3000);
        // Same total whichever shard is the entry point.
        assert_eq!(model_total_bytes(&s2), 3000);

        // Single-file model: just its own size.
        let single = dir.join("Single-7B.Q4_K_M.gguf");
        write_file(&single, 4242);
        assert_eq!(model_total_bytes(&single), 4242);

        let _ = fs::remove_dir_all(&dir);
    }
}
