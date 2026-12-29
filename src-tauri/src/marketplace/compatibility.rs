// Compatibility engine.
//
// Estimates whether a quantization can run on the detected hardware.
// IMPORTANT: file size ≠ VRAM need. We model:
//   weights        = file size (already quantized)
//   KV cache       = ctx_tokens × bytes/token (estimated from params)
//   overhead       = compute buffers ≈ 12% of weights + fixed margin
//   OS reserve     = ~1.5 GB VRAM / ~4 GB RAM headroom
//
// Three scenarios are evaluated:
//   gpu_full   — weights+kv+overhead fit in usable VRAM
//   gpu_partial— weights fit in VRAM+RAM combined (llama.cpp offload)
//   cpu        — weights fit in usable RAM
//
// Verdicts are "estimated" confidence — we never claim measurements.

use crate::marketplace::types::*;

const OS_VRAM_RESERVE: u64 = 1_500_000_000;   // ~1.5 GB
const OS_RAM_RESERVE: u64 = 4_000_000_000;    // ~4 GB
const OVERHEAD_RATIO: f64 = 0.12;
const OVERHEAD_FIXED: u64 = 500_000_000;      // ~0.5 GB buffers/ctx misc

/// KV-cache bytes per token, estimated from total params.
/// Heuristic: ~350 B/token per billion params, clamped to a sane range.
/// This is deliberately conservative and flagged as an estimate.
fn kv_bytes_per_token(total_params_b: Option<f64>) -> u64 {
    let b = total_params_b.unwrap_or(8.0);
    ((b * 350.0) as u64).clamp(1_500, 30_000)
}

fn usable_vram(hw: &HardwareSnapshot) -> u64 {
    hw.gpus.iter()
        .map(|g| {
            let v = g.effective_vram_bytes();
            v.saturating_sub(OS_VRAM_RESERVE.min(v / 4))
        })
        .max()
        .unwrap_or(0)
}

fn usable_ram(hw: &HardwareSnapshot) -> u64 {
    hw.total_ram_bytes.saturating_sub(OS_RAM_RESERVE)
}

/// Evaluate one quantization against the hardware snapshot.
pub fn evaluate_with_params(
    hw: &HardwareSnapshot,
    quant: &QuantInfo,
    ctx_tokens: Option<u64>,
    total_params_b: Option<f64>,
) -> CompatVerdict {
    // Memory need = real weights only: lazily-streamed engram shards
    // (is_engram) are read from disk on demand and never counted.
    let weights = quant.weight_bytes();
    let ctx = ctx_tokens.unwrap_or(8192);
    let kv_per_tok = kv_bytes_per_token(total_params_b);
    let kv = (ctx as u64).saturating_mul(kv_per_tok);
    let overhead = (weights as f64 * OVERHEAD_RATIO) as u64 + OVERHEAD_FIXED;
    let gpu_need = weights.saturating_add(kv).saturating_add(overhead);
    let ram_need_weights_ctx = weights.saturating_add(kv).saturating_add(overhead);

    let vram = usable_vram(hw);
    let ram = usable_ram(hw);

    let mut reasons = Vec::new();
    let (level, scenario) = if weights == 0 {
        (CompatLevel::Unknown, "none".to_string())
    } else if vram > 0 && gpu_need <= vram {
        reasons.push(format!("Poids + KV cache ({:.1} GB) tiennent dans la VRAM ({:.1} GB)", gpu_need as f64 / 1e9, vram as f64 / 1e9));
        (CompatLevel::Excellent, "gpu_full".to_string())
    } else if vram > 0 && weights.saturating_add(overhead)
        <= vram.saturating_add(ram.saturating_sub(kv).saturating_sub(1_000_000_000))
    {
        // partial offload: weights+overhead fit in VRAM plus the RAM
        // left after the KV cache and a ~1 GB margin — llama.cpp can
        // spill whatever does not fit on the GPU into system RAM.
        reasons.push(format!("VRAM insuffisante pour tout ({:.1} GB nécessaires), déchargement partiel GPU/RAM possible", gpu_need as f64 / 1e9));
        (CompatLevel::Compatible, "gpu_partial".to_string())
    } else if ram_need_weights_ctx <= ram {
        reasons.push(format!("Tient en RAM ({:.1} GB / {:.1} GB disponibles)", ram_need_weights_ctx as f64 / 1e9, ram as f64 / 1e9));
        reasons.push("Inférence CPU — lente pour les grands modèles".to_string());
        (CompatLevel::Limited, "cpu".to_string())
    } else if weights <= ram {
        reasons.push("Modèle très juste en RAM — contexte limité recommandé".to_string());
        (CompatLevel::Discouraged, "cpu".to_string())
    } else {
        reasons.push(format!("Trop gros : {:.1} GB nécessaires, {:.1} GB RAM / {:.1} GB VRAM", weights as f64 / 1e9, ram as f64 / 1e9, vram as f64 / 1e9));
        (CompatLevel::Incompatible, "none".to_string())
    };

    if ctx >= 32768 {
        reasons.push(format!("Contexte {} tokens estimé — KV cache ~{:.1} GB", ctx, kv as f64 / 1e9));
    }

    CompatVerdict {
        level,
        reasons,
        confidence: "estimated".into(),
        estimate: MemoryEstimate {
            weights_bytes: weights,
            kv_cache_bytes: kv,
            overhead_bytes: overhead,
            total_vram_needed_bytes: gpu_need,
            total_ram_needed_bytes: ram_need_weights_ctx,
            best_scenario: scenario,
            est_tokens_per_sec: None, // never invent perf numbers
        },
    }
}

/// Context cap for compatibility estimates. Catalog `context_length`
/// is the model MAX (Qwen4 advertises 1M) — evaluating KV cache at max
/// context inflates the estimate by tens of GB and marks every quant
/// incompatible. Compatibility answers "does it run at a realistic
/// working context" (64k for modern coding/agentic models), not at max.
const COMPAT_CTX_CAP: u64 = 65_536;

/// Evaluate all quantizations of a model in place.
pub fn evaluate_model(hw: &HardwareSnapshot, model: &mut MarketplaceModel, ctx: Option<u64>) {
    let params = model.total_params_b;
    let eff_ctx = ctx
        .or(model.context_length.map(|c| c.min(COMPAT_CTX_CAP)))
        .or(Some(16_384));
    for q in &mut model.quantizations {
        q.compatibility = Some(evaluate_with_params(hw, q, eff_ctx, params));
    }

    // MoE partial offload with `--n-cpu-moe` + `--moe-cache-mib` is
    // genuinely fast when spilled experts stay in actual system RAM
    // (never counting Windows shared-VRAM paging). On >=15 GB VRAM a
    // low-active-parameter MoE whose RAM spill fits in `usable_ram` is
    // an Excellent daily-driver experience, not a compromise.
    let vram_total: u64 = hw.gpus.iter().map(|g| g.effective_vram_bytes()).sum();
    let ram_usable = usable_ram(hw);
    let moe_fast = model.is_moe
        && vram_total >= 15_000_000_000
        && model.active_params_b.map(|a| a <= 5.0).unwrap_or(false);
    if moe_fast {
        for q in &mut model.quantizations {
            if let Some(c) = &mut q.compatibility {
                let spill = c.estimate.weights_bytes.saturating_sub(vram_total);
                if c.level == CompatLevel::Compatible
                    && c.estimate.best_scenario == "gpu_partial"
                    && spill <= ram_usable
                    && c.estimate.weights_bytes <= vram_total + 8_000_000_000
                {
                    c.level = CompatLevel::Excellent;
                    c.reasons.push(format!(
                        "MoE : ~{:.1}B paramètres actifs — cache MoE + offload RAM fluide",
                        model.active_params_b.unwrap_or(0.0)
                    ));
                }
            }
        }
    }
}

/// Minimum quantization quality rank allowed for recommendations,
/// derived from the user's dedicated VRAM. Never goes below Q2-class.
///   ≥16 GB VRAM → Q4/IQ4 tier and up (rank ≥ 45)
///   8–16 GB     → Q3/IQ3 tier and up (rank ≥ 30)
///   <8 GB       → Q2/IQ2 tier and up (rank ≥ 20)
fn vram_floor_rank(hw: &HardwareSnapshot) -> u8 {
    let vram_gb: u64 = hw.gpus.iter().map(|g| g.effective_vram_bytes()).sum::<u64>() / 1_000_000_000;
    if vram_gb >= 16 { 45 } else if vram_gb >= 8 { 30 } else { 20 }
}

/// Total dedicated VRAM across GPUs (bytes), 0 when unknown.
fn total_gpu_vram(hw: &HardwareSnapshot) -> u64 {
    hw.gpus.iter().map(|g| g.effective_vram_bytes()).sum()
}

/// Pick the best quantization for this hardware, or `None` when no
/// quantization is both compatible AND meets the VRAM-based quality
/// floor — such models are skipped by recommendations.
///
/// Priority:
///   1. The catalog-flagged "recommended" quant, if Excellent
///   2. Highest quality rank among *quantized* quants (Q*/IQ*)
///   3. FP quants (BF16/F16/F32) only as last resort — they are
///      huge and rarely the sane choice on consumer hardware
/// Within each tier: Excellent/Compatible preferred over Limited,
/// then quants leaving ≥2.5 GB VRAM free, then highest rank, then
/// smallest size.
pub fn recommend_quant(hw: &HardwareSnapshot, model: &MarketplaceModel) -> Option<String> {
    use crate::marketplace::quantization::quant_rank;
    let is_fp = |n: &str| matches!(n, "BF16" | "F16" | "F32");
    let compat = |q: &QuantInfo| q.compatibility.as_ref()
        .map(|c| matches!(c.level, CompatLevel::Excellent | CompatLevel::Compatible | CompatLevel::Limited))
        .unwrap_or(false);

    // Hard quality floor: on ≥16 GB VRAM a Q3-or-lower quant is never
    // recommended; if only sub-floor quants fit, the model is skipped.
    // Exception: low-active MoE models — IQ3-class quants are the
    // sweet spot there (much smaller download, experts mostly on GPU).
    let moe_relaxed = model.is_moe
        && model.active_params_b.map(|a| a <= 5.0).unwrap_or(false);
    let mut min_rank = vram_floor_rank(hw);
    if moe_relaxed { min_rank = min_rank.min(30); }
    let mut cands: Vec<&QuantInfo> = model.quantizations.iter()
        .filter(|q| compat(q) && quant_rank(&q.name) >= min_rank).collect();
    if cands.is_empty() {
        // The quality floor excluded every quant that actually fits
        // (e.g. only IQ2/IQ3 quants run on a 16 GB card): fall back to
        // all compatible quants rather than leaving the model with an
        // incompatible catalog pick as its "recommended" quant.
        cands = model.quantizations.iter().filter(|q| compat(q)).collect();
        if cands.is_empty() { return None; }
    }

    // Hard download-size cap: never recommend a quant whose total install
    // size (GGUF + mmproj) exceeds the VRAM left for weights once KV
    // cache and compute buffers are reserved. Oversized quants remain
    // installable manually but are never suggested — the fit engine
    // would only offload them to RAM anyway.
    let vram_total = total_gpu_vram(hw);
    if vram_total > 0 {
        let ctx = model.context_length.unwrap_or(8192).min(COMPAT_CTX_CAP);
        let kv = ctx.saturating_mul(kv_bytes_per_token(model.total_params_b));
        let usable: u64 = hw.gpus.iter().map(|g| {
            let v = g.effective_vram_bytes();
            v.saturating_sub((v as f64 * 0.04) as u64 + 384_000_000)
        }).sum();
        // gpu_partial spills weights into system RAM, so the cap must
        // cover VRAM + usable RAM — a VRAM-only budget would reject
        // every Compatible partial-offload quant (e.g. Qwen4 IQ3_XXS).
        let weight_budget = usable
            .saturating_add(usable_ram(hw))
            .saturating_sub(kv)
            .saturating_sub(OVERHEAD_FIXED);
        if weight_budget > 0 {
            cands.retain(|q| q.weight_bytes() <= weight_budget);
            if cands.is_empty() { return None; }
        }
    }
    // Headroom rule: never recommend a quant that would leave less
    // than ~2.5 GB of the user's total dedicated VRAM free.
    //   - gpu_full : weights+KV+overhead must fit with ≥2.5 GB spare
    //   - gpu_partial : weights spill to RAM, VRAM is not saturated —
    //     the offload can be capped so ≥2.5 GB stays free
    if vram_total > 0 {
        let with_headroom: Vec<&QuantInfo> = cands.iter().copied()
            .filter(|q| q.compatibility.as_ref().map(|c| {
                c.estimate.best_scenario == "gpu_partial"
                    || c.estimate.total_vram_needed_bytes + 2_500_000_000 <= vram_total
            }).unwrap_or(false))
            .collect();
        if with_headroom.is_empty() { return None; }
        cands = with_headroom;
    }
    // CPU-only (no dedicated VRAM): prefer the Q4/IQ4 tier — the sane
    // speed/quality point for RAM inference — over Q8 (needless size)
    // or Q3-and-below (degraded quality).
    if vram_total == 0 {
        let q4tier: Vec<&QuantInfo> = cands.iter().copied()
            .filter(|q| { let r = quant_rank(&q.name); (40..56).contains(&r) })
            .collect();
        if !q4tier.is_empty() { cands = q4tier; }
    }
    // Quality floor: a 2-3 bit quant that "fits" is worse than a Q4 that
    // needs slight offload. Prefer rank>=40 (Q4/IQ4 tier) at
    // Excellent/Compatible level whenever the repo offers one; fall back
    // to everything only if it doesn't (e.g. only Limited Q4s exist).
    let decent: Vec<&QuantInfo> = cands.iter().copied()
        .filter(|q| {
            let r = quant_rank(&q.name);
            let lvl = q.compatibility.as_ref().map(|c| &c.level);
            let good_lvl = matches!(lvl, Some(CompatLevel::Excellent | CompatLevel::Compatible));
            good_lvl && (r >= 40
                || (moe_relaxed && r >= 30 && lvl == Some(&CompatLevel::Excellent)))
        })
        .collect();
    if !decent.is_empty() {
        cands = decent;
    }
    let lvl_rank = |q: &QuantInfo| q.compatibility.as_ref()
        .map(|c| match c.level {
            CompatLevel::Excellent => 3,
            CompatLevel::Compatible => 2,
            CompatLevel::Limited => 1,
            _ => 0,
        }).unwrap_or(0);
    // Prefer installs leaving ≥2.5 GB of dedicated VRAM free.
    let vram = total_gpu_vram(hw);
    let vram_usable = usable_vram(hw);
    // VRAM spill: how much of the estimated need exceeds usable VRAM.
    // At equal compat level, less spill = faster inference — a 14 GB
    // IQ4_XS beats a 19 GB Q5_K_S that mostly lives in RAM.
    let spill = |q: &QuantInfo| {
        if vram_usable == 0 { return 0; } // CPU-only: size is irrelevant, quality decides
        q.compatibility.as_ref()
            .map(|c| c.estimate.total_vram_needed_bytes.saturating_sub(vram_usable))
            .unwrap_or(u64::MAX)
    };
    let headroom_ok = |q: &QuantInfo| q.compatibility.as_ref()
        .map(|c| vram == 0 || c.estimate.total_vram_needed_bytes + 2_500_000_000 <= vram)
        .unwrap_or(false);
    // Best of a pool: compat level desc, VRAM spill asc, headroom desc,
    // quant rank desc, size asc.
    let best_of = |pool: &[&QuantInfo]| -> Option<String> {
        let mut v: Vec<&QuantInfo> = pool.to_vec();
        v.sort_by(|a, b| {
            lvl_rank(b).cmp(&lvl_rank(a))
                .then(spill(a).cmp(&spill(b)))
                .then(headroom_ok(b).cmp(&headroom_ok(a)))
                .then(quant_rank(&b.name).cmp(&quant_rank(&a.name)))
                .then(a.total_bytes.cmp(&b.total_bytes))
        });
        v.first().map(|q| q.name.clone())
    };

    // 1) catalog/editorial recommended flag — honored only when it is
    //    Excellent on this hardware; a merely-Compatible editorial pick
    //    must not beat an Excellent alternative (e.g. Q8_0 12 GB vs
    //    Q4_0 7 GB on a 16 GB card).
    if let Some(q) = cands.iter().find(|q| q.recommended
        && q.compatibility.as_ref().map(|c| c.level == CompatLevel::Excellent).unwrap_or(false))
    {
        return Some(q.name.clone());
    }
    let quantized: Vec<&QuantInfo> = cands.iter().copied().filter(|q| !is_fp(&q.name)).collect();
    if let Some(n) = best_of(&quantized) { return Some(n); }
    let fp: Vec<&QuantInfo> = cands.iter().copied().filter(|q| is_fp(&q.name)).collect();
    if let Some(n) = best_of(&fp) { return Some(n); }
    // Nothing meets the floor — do not suggest a degraded quant.
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(vram_gb: u64, ram_gb: u64) -> HardwareSnapshot {
        HardwareSnapshot {
            os: "windows".into(), arch: "x86_64".into(), cpu_name: None,
            cpu_threads: 8, total_ram_bytes: ram_gb * 1_000_000_000,
            available_ram_bytes: ram_gb * 800_000_000,
            gpus: if vram_gb > 0 { vec![GpuInfo {
                name: "Test GPU".into(), vendor: "NVIDIA".into(),
                dedicated_vram_bytes: vram_gb * 1_000_000_000, shared_memory_bytes: 0,
                usable_vram_bytes: 0,
            }] } else { vec![] },
            gpu_backend: if vram_gb > 0 { "cuda".into() } else { "cpu".into() },
        }
    }

    fn quant(mb: u64) -> QuantInfo {
        QuantInfo {
            name: "Q4_K_M".into(), total_bytes: mb * 1_000_000,
            files: vec![], recommended: true, sha256: None, companion_bytes: 0, compatibility: None,
        }
    }

    #[test]
    fn small_model_fits_gpu() {
        let v = evaluate_with_params(&hw(8, 32), &quant(4_000), Some(8192), Some(3.0));
        assert_eq!(v.level, CompatLevel::Excellent);
        assert_eq!(v.estimate.best_scenario, "gpu_full");
        assert!(v.confidence == "estimated");
    }

    #[test]
    fn big_model_cpu_only() {
        let v = evaluate_with_params(&hw(0, 32), &quant(20_000), Some(8192), Some(27.0));
        assert!(matches!(v.level, CompatLevel::Limited | CompatLevel::Discouraged | CompatLevel::Compatible));
        assert_ne!(v.estimate.best_scenario, "gpu_full");
    }

    #[test]
    fn huge_model_incompatible() {
        let v = evaluate_with_params(&hw(0, 16), &quant(200_000), Some(8192), Some(120.0));
        assert_eq!(v.level, CompatLevel::Incompatible);
    }

    fn market_model(is_moe: bool, active: Option<f64>, weights_gb: u64) -> MarketplaceModel {
        MarketplaceModel {
            id: "catalog:test".into(), source: crate::marketplace::types::ModelSource::Catalog,
            name: "Test-MoE".into(), publisher: "Test".into(), description: String::new(),
            repo_id: None, categories: vec![], architecture: None,
            total_params_b: Some(57.0), active_params_b: active, is_moe,
            context_length: Some(32768),
            quantizations: vec![QuantInfo {
                name: "IQ3_XXS".into(),
                total_bytes: (weights_gb + 11) * 1_000_000_000, // incl. fake engram
                files: vec![QuantFile {
                    filename: "m.gguf".into(), url: String::new(),
                    size_bytes: weights_gb * 1_000_000_000,
                    revision: "main".into(), sha256: None,
                    is_shard: false, is_mmproj: false, is_draft: false, is_engram: false,
                }, QuantFile {
                    filename: "engram.gguf".into(), url: String::new(),
                    size_bytes: 11_000_000_000,
                    revision: "main".into(), sha256: None,
                    is_shard: false, is_mmproj: false, is_draft: false, is_engram: true,
                }],
                recommended: false, sha256: None, companion_bytes: 0, compatibility: None,
            }],
            recommended_quant: None, vision: false, tool_calling: None,
            license: None, downloads: None, likes: None, last_modified: None,
            tags: vec![], recommended: false, is_new: false,
            website: None, documentation: None, logo: None, cover: None,
            benchmarks: vec![], extra: serde_json::json!({}),
            installed_file: None, duplicate_of: None,
        }
    }

    #[test]
    fn moe_partial_offload_upgraded_on_16gb() {
        // 17 GB weights on a 16 GB card: gpu_partial normally =
        // Compatible, but a 3.8B-active MoE is fast enough for
        // Excellent (Qwen4-35B-A3B scenario).
        let mut m = market_model(true, Some(3.8), 17);
        evaluate_model(&hw(16, 32), &mut m, None);
        assert_eq!(m.quantizations[0].compatibility.as_ref().unwrap().level, CompatLevel::Excellent);
        // Dense model of same size stays Compatible.
        let mut d = market_model(false, None, 17);
        evaluate_model(&hw(16, 32), &mut d, None);
        assert_ne!(d.quantizations[0].compatibility.as_ref().unwrap().level, CompatLevel::Excellent);
    }

    #[test]
    fn kv_cache_grows_with_context() {
        let q = quant(4_000);
        let small = evaluate_with_params(&hw(8, 32), &q, Some(4096), Some(3.0));
        let big = evaluate_with_params(&hw(8, 32), &q, Some(65536), Some(3.0));
        assert!(big.estimate.kv_cache_bytes > small.estimate.kv_cache_bytes);
    }
}
