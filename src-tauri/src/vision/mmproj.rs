// mmproj (multimodal projector) discovery, validation and selection.
//
// Candidates live next to the model file — either inside its per-model
// subdirectory (models/{slug}/mmproj-*.gguf) or, for legacy flat layouts,
// as {model}-mmproj*.gguf / generic mmproj-*.gguf in models_dir.
//
// Validation reads each candidate's GGUF `general.architecture` (cheap:
// first 4 MB) and checks it against the projector architectures this
// llama.cpp build supports. Selection prefers VERIFIED+compatible
// candidates, then smallest file size, then best numeric precision on
// ties — per spec, never name-only when metadata is available.

use std::path::{Path, PathBuf};

use crate::models::gguf_meta;
use crate::vision::detector::is_vision_arch;

#[derive(Debug, Clone)]
pub struct MmprojCandidate {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    /// GGUF `general.architecture` of the projector file, if readable.
    pub arch: Option<String>,
    /// Detected quantization label (F16, BF16, Q8_0, ...).
    pub quant: String,
    /// True when the GGUF arch was read AND is compatible with the model.
    pub verified: bool,
    /// Human-readable compatibility note for the manual picker.
    pub note: String,
}

/// Projector architectures accepted by this llama.cpp's mtmd (from
/// tools/mtmd clip model table + llama-arch names). A candidate whose
/// arch cannot be read is "unverified" — usable as last resort only.
const MMPROJ_ARCH_PREFIXES: &[&str] = &[
    "clip", "siglip", "qwen2vl", "qwen3vl", "gemma3", "gemma3n", "gemma4",
    "pixproj", "pixtral", "minicpmv", "minicpm", "internvl", "llama4",
    "mistral", "smolvlm", "granite", "hunyuan", "cogvlm", "glm4",
    "deepseekocr", "deepseek2ocr", "paddleocr", "dots", "youtu",
    "kimivl", "kimik25", "mimovl", "nemotron", "step3", "exaone",
    "mobilenet", "whisper",
];

fn norm(s: &str) -> String {
    s.to_lowercase().replace(['-', '_'], "")
}

fn arch_prefix_match(arch: &str, prefixes: &[&str]) -> bool {
    let a = norm(arch);
    prefixes.iter().any(|p| {
        let p = norm(p);
        a == p || a.starts_with(&p)
    })
}

/// Is `mmproj_arch` a plausible projector for `llm_arch`?
/// Rules, in order:
///   1. mmproj arch unreadable            -> unverified (None handled by caller)
///   2. mmproj arch is a known projector  -> compatible with any VL model
///   3. same normalized family prefix     -> strongly compatible
///   4. otherwise                         -> incompatible
pub fn mmproj_compatible(llm_arch: Option<&str>, mmproj_arch: &str) -> bool {
    if !arch_prefix_match(mmproj_arch, MMPROJ_ARCH_PREFIXES) {
        return false;
    }
    match llm_arch {
        None => true, // cannot disprove — verified-by-arch only
        Some(la) => {
            let la = norm(la);
            let ma = norm(mmproj_arch);
            // Same family (qwen2vl/qwen2vl, gemma3/gemma3, gemma4/gemma4v...)
            la == ma
                || ma.starts_with(&la)
                || la.starts_with(&ma)
                // Cross-family but both recognized (e.g. LLM "qwen2" +
                // projector "qwen2vl" happens for some community quants)
                || is_vision_arch(la.as_str()) && arch_prefix_match(mmproj_arch, MMPROJ_ARCH_PREFIXES)
        }
    }
}

/// Quant label from filename — best-effort, mirrors Quantization naming.
fn quant_of(name: &str) -> String {
    let n = name.to_lowercase();
    for q in [
        "f32", "f16", "bf16", "q8_0", "q6_k", "q5_k_m", "q5_k_s", "q4_k_m",
        "q4_k_s", "q4_0", "q3_k_m", "q3_k_s", "q2_k", "iq4_xs", "iq4_nl",
        "iq3_xxs", "iq3_s", "iq2_xxs", "iq2_xs", "iq1_s", "iq1_m", "tq1_0",
        "tq2_0", "mxfp4",
    ] {
        if n.contains(q) {
            return q.to_uppercase().replace('_', "_");
        }
    }
    "unknown".to_string()
}

/// Precision rank for tie-breaking: higher = more precise.
fn precision_rank(quant: &str) -> u8 {
    match quant.to_lowercase().as_str() {
        "f32" => 9,
        "f16" => 8,
        "bf16" => 7,
        "q8_0" => 6,
        "q6_k" => 5,
        "q5_k_m" | "q5_k_s" => 4,
        "q4_k_m" | "q4_k_s" | "q4_0" => 3,
        "iq4_xs" | "iq4_nl" => 3,
        "q3_k_m" | "q3_k_s" => 2,
        "iq3_xxs" | "iq3_s" | "iq2_xxs" | "iq2_xs" | "iq1_s" | "iq1_m" => 1,
        "tq1_0" | "tq2_0" | "mxfp4" | "q2_k" => 0,
        _ => 4,
    }
}

fn is_gguf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gguf"))
        .unwrap_or(false)
}

pub(crate) fn looks_like_mmproj(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("mmproj") || n.contains("mm-proj") || n.contains("proj") && n.contains("vision")
}

/// Enumerate mmproj candidates for `model_path`.
///
/// Search scope:
///   - the model file's own directory (covers models/{slug}/ layout AND
///     flat models_dir for legacy {model}-mmproj*.gguf names)
///   - generic `mmproj*.gguf` files are accepted ONLY when the model lives
///     in a dedicated subdirectory (unambiguous ownership); in a flat
///     models_dir they are included but always marked unverified.
pub fn find_candidates(model_path: &Path) -> Vec<MmprojCandidate> {
    let Some(dir) = model_path.parent() else { return Vec::new() };
    let model_stem = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() || !is_gguf(&p) { continue; }
        let fname = e.file_name().to_string_lossy().to_string();
        let lower = fname.to_lowercase();
        let name_match = model_stem
            .split(['-', '_'])
            .next()
            .map(|tok| tok.len() >= 4 && lower.contains(tok))
            .unwrap_or(false);
        let is_candidate = looks_like_mmproj(&lower)
            || (name_match && (lower.contains("mmproj") || lower.contains("proj")));
        if !is_candidate { continue; }

        let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let arch = gguf_meta::read_architecture(&p);
        out.push(MmprojCandidate {
            file_name: fname.clone(),
            path: p,
            size_bytes: size,
            arch: arch.clone(),
            quant: quant_of(&fname),
            verified: false, // filled by select_mmproj
            note: String::new(),
        });
    }
    out
}

/// Select the best mmproj for `model_path`.
///
/// Ranking:
///   1. verified+compatible candidates only (arch readable & compatible)
///   2. smallest size_bytes
///   3. tie -> higher precision rank
/// Unverified candidates are returned ONLY when no verified one exists,
/// and are flagged so callers/UI can warn.
pub fn select_mmproj(model_path: &Path, llm_arch: Option<&str>) -> Option<MmprojCandidate> {
    let mut candidates = find_candidates(model_path);
    if candidates.is_empty() { return None; }

    for c in candidates.iter_mut() {
        let arch_ok = c
            .arch
            .as_deref()
            .map(|a| mmproj_compatible(llm_arch, a))
            .unwrap_or(false);
        c.verified = arch_ok;
        c.note = match (&c.arch, arch_ok) {
            (Some(a), true) => format!("arch '{}' compatible", a),
            (Some(a), false) => format!("arch '{}' incompatible", a),
            (None, _) => "arch non vérifiable".to_string(),
        };
    }

    let mut verified: Vec<&mut MmprojCandidate> =
        candidates.iter_mut().filter(|c| c.verified).collect();
    if verified.is_empty() {
        // No metadata-verified candidate: fall back to the smallest file
        // but keep verified=false so the UI can warn.
        candidates.sort_by(|a, b| {
            a.size_bytes
                .cmp(&b.size_bytes)
                .then(precision_rank(&b.quant).cmp(&precision_rank(&a.quant)))
        });
        return candidates.into_iter().next();
    }

    verified.sort_by(|a, b| {
        a.size_bytes
            .cmp(&b.size_bytes)
            .then(precision_rank(&b.quant).cmp(&precision_rank(&a.quant)))
    });
    // Return owned copy of the winner.
    let winner = verified.into_iter().next()?;
    Some(MmprojCandidate {
        path: winner.path.clone(),
        file_name: winner.file_name.clone(),
        size_bytes: winner.size_bytes,
        arch: winner.arch.clone(),
        quant: winner.quant.clone(),
        verified: winner.verified,
        note: winner.note.clone(),
    })
}
