// Execution Planner — picks the runtime/backend a model spawns on.
//
// Sits ABOVE the placement engine (fit.rs): fit answers "how does this
// model fit in memory on THIS runtime's devices"; the planner answers
// "which runtime should run it". Candidates are runtimes already
// present on the machine (managed active dir, self-contained third-party
// builds such as Unsloth ROCm) — nothing is ever downloaded here.
//
// Scoring order:
//   1. resident class   — full GPU fit > partial offload > CPU-only
//   2. GPU layers       — more layers on GPU wins ties
//   3. incumbent        — the runtime already in use wins exact ties so
//                         a working setup is never swapped for an equal
//   4. backend family   — arch-aware preference (see below)
//   5. MoE placement    — fewer CPU-resident experts / bigger GPU cache
//
// A challenger must beat the incumbent by a REAL margin (strictly better
// resident class, or >=2 extra GPU layers) before it may take over:
// fit estimates are memory-only and say nothing about decode speed,
// which varies per backend AND per architecture.
use crate::gpu::detection::runtime_backend_family;
use crate::gpu::fit::FitComputation;
use std::path::{Path, PathBuf};

/// A runtime candidate evaluated by the planner.
pub struct RuntimeCandidate {
    pub dir: PathBuf,
    pub family: String,
    pub fit: FitComputation,
    /// Decode tok/s measured by a previous real-generation smoke test
    /// (perf_cache), when known. Outranks family preference on ties and
    /// can displace the incumbent when decisively faster.
    pub measured_tok_s: Option<f64>,
}

/// The planner's verdict for one spawn.
pub struct ExecPlan {
    /// Directory of the chosen runtime (contains llama-server).
    pub runtime_dir: PathBuf,
    /// Backend family the chosen runtime serves ("vulkan" | "rocm" |
    /// "cuda" | "metal" | "cpu").
    pub backend_family: String,
    /// Fit plan computed against the CHOSEN runtime's own devices —
    /// callers must use this one for spawn args, not a plan computed
    /// against another runtime.
    pub fit: FitComputation,
    /// One line per evaluated candidate, for diagnostics:
    /// "vulkan resident=2 layers=40 rank=0" etc.
    pub candidate_trace: Vec<String>,
}

/// Score tuple — lexicographic, higher is better.
/// (resident, gpu_layers, perf_bucket, incumbent, family_rank_neg,
///  n_cpu_moe_neg, moe_cache_mib_neg)
/// perf_bucket sits BEFORE the incumbent flag: a challenger measured
/// decisively faster must be able to win the score (the displacement
/// margin below then decides whether it may actually take over).
/// = measured tok/s / 10, so ~20-60 t/s maps to 2-6 — enough
/// granularity to break ties without swamping fit quality.
type Score = (i64, i64, i64, i64, i64, i64, i64);

fn perf_bucket(tok_s: Option<f64>) -> i64 {
    tok_s.map(|t| (t / 10.0) as i64).unwrap_or(0)
}

fn resident_class(f: &FitComputation) -> i64 {
    if f.cpu_only {
        -1
    } else if f.fits_on_gpu {
        2
    } else if f.partial_offload {
        1
    } else {
        0
    }
}

fn gpu_layers_eff(f: &FitComputation) -> i64 {
    if f.gpu_layers < 0 {
        f.total_layers
            .map(|t| t as i64)
            .unwrap_or(i64::MAX / 4)
    } else {
        f.gpu_layers as i64
    }
}

/// Arch-aware family ordering. Managed preference vocabulary first;
/// ROCm is appended ahead of cpu when a self-contained build is the
/// only ROCm source. Then, when BOTH rocm and vulkan candidates exist,
/// they are swapped according to measured per-arch behaviour on RDNA4
/// (RX 9060 XT, Unsloth gfx120X build, ctx 32k KV q4_0 FA):
///   - standard dense/MoE archs: ROCm +~15% decode (hipBLAS matmuls)
///   - hybrid SSM archs (qwen35/qwen3next): Vulkan +~7% — ROCm lacks
///     FA-over-KV there and attention falls back.
fn family_order(
    base: &[String],
    candidates: &[RuntimeCandidate],
    arch_class: &str,
) -> Vec<String> {
    let mut order: Vec<String> = base.to_vec();
    let has = |fam: &str| candidates.iter().any(|c| c.family == fam);
    if has("rocm") && !order.iter().any(|f| f == "rocm") {
        let pos = order.iter().position(|f| f == "cpu").unwrap_or(order.len());
        order.insert(pos, "rocm".into());
    }
    if has("rocm") && has("vulkan") {
        let (r, v) = (
            order.iter().position(|f| f == "rocm"),
            order.iter().position(|f| f == "vulkan"),
        );
        if let (Some(ri), Some(vi)) = (r, v) {
            let prefer_rocm = arch_class != "hybrid";
            if (prefer_rocm && ri > vi) || (!prefer_rocm && ri < vi) {
                order.swap(ri, vi);
            }
        }
    }
    order
}

/// Evaluate all candidates and pick the spawn runtime.
///
/// `fit_for` computes the fit plan for a runtime dir (the caller wires
/// device probing per binary). `incumbent` is the runtime currently
/// selected for the session — it wins exact ties and enjoys the
/// displacement margin. `base_family_order` is the hardware profile's
/// backend preference (managed vocabulary).
///
/// Returns None when no candidate produced a fit plan — the caller
/// falls back to the incumbent runtime untouched.
pub fn plan(
    candidates: Vec<RuntimeCandidate>,
    incumbent: &Path,
    base_family_order: &[String],
    fit_for_arch_hint: &str,
) -> Option<ExecPlan> {
    if candidates.is_empty() {
        return None;
    }
    // arch_class is a property of the MODEL, identical across
    // candidates — read it from the incumbent's fit (fallback: first).
    let arch_class = candidates
        .iter()
        .find(|c| c.dir == incumbent)
        .or_else(|| candidates.first())
        .map(|c| {
            if c.fit.arch_class.is_empty() {
                fit_for_arch_hint.to_string()
            } else {
                c.fit.arch_class.clone()
            }
        })
        .unwrap_or_default();
    let order = family_order(base_family_order, &candidates, &arch_class);

    let mut best: Option<(&RuntimeCandidate, Score)> = None;
    let mut incumbent_primary: Option<(i64, i64)> = None;
    let mut trace = Vec::new();
    for c in &candidates {
        let rank = order
            .iter()
            .position(|f| *f == c.family)
            .unwrap_or(usize::MAX) as i64;
        let res = resident_class(&c.fit);
        let layers = gpu_layers_eff(&c.fit);
        let is_inc = i64::from(c.dir == incumbent);
        if is_inc == 1 {
            incumbent_primary = Some((res, layers));
        }
        let score: Score = (
            res,
            layers,
            perf_bucket(c.measured_tok_s),
            is_inc,
            -rank,
            -(c.fit.n_cpu_moe.max(0) as i64),
            -(c.fit.moe_cache_mib as i64),
        );
        trace.push(format!(
            "{} resident={} layers={} perf={:?} rank={}{}",
            c.family,
            res,
            layers,
            c.measured_tok_s.map(|t| format!("{:.0}t/s", t)),
            rank,
            if is_inc == 1 { " [incumbent]" } else { "" }
        ));
        if best.map(|(_, s)| score > s).unwrap_or(true) {
            best = Some((c, score));
        }
    }
    let (chosen, score) = best?;

    // Displacement margin: a challenger must win by a real fit margin —
    // strictly better resident class, or >=2 extra GPU layers at the
    // same class — OR be decisively faster in MEASURED decode (>=25%
    // over the incumbent's own measurement) at no worse resident class.
    // Fit says nothing about speed; backend decode varies per arch in
    // both directions, which is exactly what the perf cache records.
    let incumbent_measured = candidates
        .iter()
        .find(|c| c.dir == incumbent)
        .and_then(|c| c.measured_tok_s);
    let measured_win = match (chosen.measured_tok_s, incumbent_measured) {
        (Some(c), Some(i)) => c >= i * 1.25,
        _ => false,
    };
    let displaces = match incumbent_primary {
        Some((i_res, i_layers)) => {
            score.0 > i_res
                || (score.0 == i_res && score.1 >= i_layers + 2)
                || (score.0 >= i_res && measured_win)
        }
        None => true,
    };
    if chosen.dir == incumbent || !displaces {
        // Incumbent stands — return ITS plan so callers always spawn
        // with numbers computed against the runtime actually used.
        let inc = candidates
            .iter()
            .find(|c| c.dir == incumbent)
            .or_else(|| candidates.first())?;
        return Some(ExecPlan {
            runtime_dir: inc.dir.clone(),
            backend_family: inc.family.clone(),
            fit: inc.fit.clone(),
            candidate_trace: trace,
        });
    }

    Some(ExecPlan {
        runtime_dir: chosen.dir.clone(),
        backend_family: chosen.family.clone(),
        fit: chosen.fit.clone(),
        candidate_trace: trace,
    })
}

/// Convenience: build candidates from runtime dirs, computing each
/// fit through `fit_for` and the family through device probing.
/// Candidates whose fit fails are dropped (a runtime that cannot plan
/// cannot be trusted to spawn).
pub fn evaluate(
    dirs: &[PathBuf],
    incumbent: &Path,
    base_family_order: &[String],
    fit_for: impl Fn(&Path) -> Option<FitComputation>,
    measured_for: impl Fn(&Path) -> Option<f64>,
) -> Option<ExecPlan> {
    let mut candidates = Vec::new();
    for d in dirs {
        // Skip duplicates — PathBuf equality is exact; callers pass
        // canonical-ish dirs from the same sources.
        if candidates.iter().any(|c: &RuntimeCandidate| c.dir == *d) {
            continue;
        }
        let Some(fit) = fit_for(d) else { continue };
        let measured = measured_for(d);
        // Known-bad: a previous real-generation smoke test failed for
        // this (gpu, runtime, arch, size) triple — the backend loads
        // but cannot generate. Exclude it unless it is the ONLY
        // candidate (better a degraded backend than no plan at all).
        if measured == Some(0.0) && dirs.len() > 1 {
            continue;
        }
        candidates.push(RuntimeCandidate {
            family: runtime_backend_family(d),
            dir: d.clone(),
            fit,
            measured_tok_s: measured,
        });
    }
    plan(candidates, incumbent, base_family_order, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit_fixture(resident: i64, layers: i64, n_cpu_moe: i32) -> FitComputation {
        FitComputation {
            ctx_size: 32_000,
            requested_ctx: 32_000,
            gpu_layers: if layers < 0 { -1 } else { layers as i32 },
            device_names: vec![],
            tensor_split: vec![],
            weights_bytes: 0,
            mmproj_bytes: 0,
            draft_bytes: 0,
            kv_bytes: 0,
            compute_bytes: 0,
            budget_bytes: 0,
            total_layers: Some(40),
            ctx_reduced: false,
            partial_offload: resident == 1,
            n_cpu_moe,
            moe_cache_mib: 0,
            moe_cache_host_mib: 0,
            cache_type_k: String::new(),
            cache_type_v: String::new(),
            needs_fit: false,
            fits_on_gpu: resident == 2,
            cpu_only: resident == -1,
            cpu_bytes_estimate: 0,
            ram_exceeded: false,
            arch_class: String::new(),
            perf_class: String::new(),
            perf_note: String::new(),
            lever_trace: vec![],
        }
    }

    fn cand(dir: &str, fam: &str, fit: FitComputation) -> RuntimeCandidate {
        cand_measured(dir, fam, fit, None)
    }

    fn cand_measured(
        dir: &str,
        fam: &str,
        fit: FitComputation,
        measured_tok_s: Option<f64>,
    ) -> RuntimeCandidate {
        RuntimeCandidate {
            dir: PathBuf::from(dir),
            family: fam.into(),
            fit,
            measured_tok_s,
        }
    }

    #[test]
    fn incumbent_wins_exact_tie() {
        let inc = PathBuf::from("C:/rt/vk");
        let cands = vec![
            cand("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1)),
            cand("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, inc);
        assert_eq!(p.backend_family, "vulkan");
    }

    #[test]
    fn challenger_needs_real_margin() {
        let inc = PathBuf::from("C:/rt/vk");
        // ROCm one layer better — NOT enough to displace.
        let cands = vec![
            cand("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1)),
            cand("C:/rt/rocm", "rocm", fit_fixture(2, 41, -1)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, inc);
        // Two+ layers better — displaces.
        let cands = vec![
            cand("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1)),
            cand("C:/rt/rocm", "rocm", fit_fixture(2, 42, -1)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, PathBuf::from("C:/rt/rocm"));
    }

    #[test]
    fn measured_perf_displaces_on_equal_fit() {
        let inc = PathBuf::from("C:/rt/vk");
        // Equal fit, but ROCm measured decisively faster -> displaces.
        let cands = vec![
            cand_measured("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1), Some(30.0)),
            cand_measured("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1), Some(45.0)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, PathBuf::from("C:/rt/rocm"));
        // Unknown challenger perf cannot displace on fit tie alone.
        let cands = vec![
            cand_measured("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1), Some(30.0)),
            cand("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, inc);
        // A marginal measured win (<25%) is not enough.
        let cands = vec![
            cand_measured("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1), Some(40.0)),
            cand_measured("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1), Some(45.0)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, inc);
        // But measured perf still breaks family ties in scoring order.
        let cands = vec![
            cand_measured("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1), Some(20.0)),
            cand_measured("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1), Some(50.0)),
        ];
        let inc2 = PathBuf::from("C:/rt/cpu");
        let cands2 = vec![
            cand("C:/rt/cpu", "cpu", fit_fixture(-1, 40, -1)),
            cand_measured("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1), Some(50.0)),
            cand_measured("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1), Some(20.0)),
        ];
        let p = plan(cands2, &inc2, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, PathBuf::from("C:/rt/vk"));
        let _ = cands;
    }

    #[test]
    fn better_resident_class_always_displaces() {
        let inc = PathBuf::from("C:/rt/cpu");
        let cands = vec![
            cand("C:/rt/cpu", "cpu", fit_fixture(-1, 40, -1)),
            cand("C:/rt/vk", "vulkan", fit_fixture(1, 10, -1)),
        ];
        let p = plan(cands, &inc, &["vulkan".into(), "cpu".into()], "").unwrap();
        assert_eq!(p.runtime_dir, PathBuf::from("C:/rt/vk"));
    }

    #[test]
    fn hybrid_prefers_vulkan_on_tie() {
        let cands = vec![
            cand("C:/rt/rocm", "rocm", fit_fixture(2, 40, -1)),
            cand("C:/rt/vk", "vulkan", fit_fixture(2, 40, -1)),
        ];
        // Hybrid arch: Vulkan stays ahead of ROCm.
        let order = family_order(&["vulkan".into(), "cpu".into()], &cands, "hybrid");
        assert!(order.iter().position(|f| f == "vulkan")
            < order.iter().position(|f| f == "rocm"));
        // Standard archs: ROCm moves ahead of Vulkan.
        let order = family_order(&["vulkan".into(), "cpu".into()], &cands, "dense");
        assert!(order.iter().position(|f| f == "rocm")
            < order.iter().position(|f| f == "vulkan"));
    }
}
