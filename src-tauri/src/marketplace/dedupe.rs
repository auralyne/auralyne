// Catalog deduplication.
//
// The catalog intentionally lists the same base model once per
// publisher (official repo + every GGUF quantizer re-upload):
// "Qwen3-8B" appears as Qwen, ggml-org, unsloth, bartowski… That is
// 5+ cards for one model in every category grid.
//
// `dedupe_models` groups entries by a normalized model key
// (name minus publisher/quant/format tokens, plus param count and
// architecture) and keeps ONE canonical entry per group:
//   1. the official brand publisher when present
//      (Qwen, Google, Meta-Llama, MistralAI, DeepSeek…),
//   2. otherwise the richest entry (quants, downloads, priority).
// The winner ABSORBS the quantizations of its duplicates (union by
// quant name, largest wins) so no downloadable variant is lost.
// Losers stay in the catalog with `duplicate_of` set — browsing
// commands filter them out, but `mp_model_detail` still resolves
// them so favorites and in-flight installs keep working.

use crate::marketplace::types::*;
use std::collections::HashMap;

/// Tokens that never distinguish two uploads of the same model:
/// quantizer/publisher names, file-format markers and quant labels.
/// Ability tokens (coder, vl, vision, r1, instruct, it, abliterated…)
/// are deliberately KEPT — they identify genuinely different models.
const STRIP_TOKENS: &[&str] = &[
    // publishers / quantizers / communities
    "unsloth", "bartowski", "mradermacher", "lmstudio", "community",
    "thebloke", "huihui", "maziyar", "panahi", "ggml", "org",
    "official", "dynamic", "imatrix", "quantstack", "city96",
    "atomicchat", "ente", "abiray", "prism", "hauhaucs", "llmfan46",
    "handy", "computer", "davidau", "antirez", "jinaai",
    // formats / containers
    "gguf", "exl2", "awq", "gptq", "qat", "safetensors", "fp16", "bf16",
    "f16", "f32", "nvfp4", "mxpf4", "onnx", "mlp",
    // filler words + quant size suffixes (k_m → k, m ; iq3_xxs → xxs)
    "of", "a", "an", "the", "by", "for", "and", "with",
    "xs", "xxs", "xl", "xxl",
];

/// Official brand publishers — the "par la marque" preference.
/// Matched as substring on the lowercased publisher name.
const OFFICIAL_PUBLISHERS: &[&str] = &[
    "qwen", "google", "gemma", "meta-llama", "llama",
    "microsoft", "phi", "mistralai", "mixtral", "deepseek",
    "zai-org", "thudm", "glm", "moonshotai", "kimi", "nvidia",
    "ibm-granite", "granite", "huggingfacetb", "allenai",
    "databricks", "snowflake", "upstage", "baai", "01-ai",
    "liquidai", "lfm", "tencent", "openbmb", "nousresearch",
    "cognitivecomputations", "stabilityai", "black-forest",
    "jinaai", "sentence-transformers", "yi-",
];

/// Token-boundary publisher match: "phi" must not fire on
/// "graphite"/"phind", but "llama" matches "meta-llama".
fn publisher_is(publisher: &str, needles: &[&str]) -> bool {
    let norm = |s: &str| s.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty()).collect::<Vec<_>>().join("-");
    let pn = norm(publisher);
    needles.iter().any(|k| {
        let kn = norm(k);
        pn == kn
            || pn.starts_with(&format!("{}-", kn))
            || pn.ends_with(&format!("-{}", kn))
            || pn.contains(&format!("-{}-", kn))
    })
}

fn is_official(publisher: &str) -> bool {
    publisher_is(publisher, OFFICIAL_PUBLISHERS)
}

/// Quant-label tokens: q4_k_m, iq3_xxs, q8_0, t4, fp16…
fn is_quant_token(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.len() < 2 { return false; }
    let t = tok;
    // q4, q4_k_m, q4-k-m, q4km…
    if t.starts_with('q') {
        let rest = &t[1..];
        if rest.chars().next().map(|c| ('1'..='8').contains(&c)).unwrap_or(false) {
            return true;
        }
    }
    // iq1..iq4_xxs etc.
    if t.starts_with("iq") {
        return t[2..].chars().next().map(|c| ('1'..='4').contains(&c)).unwrap_or(false);
    }
    // t1..t4, k_s/k_m/k_l, f16/bf16/f32 handled by STRIP_TOKENS mostly
    if t.starts_with('t') && t.len() == 2
        && t.chars().nth(1).map(|c| ('1'..='4').contains(&c)).unwrap_or(false) {
        return true;
    }
    false
}

/// Normalize a model name into a dedup key: lowercase alnum tokens,
/// minus publisher/format/quant noise. "Meta-Llama-3.1-8B-Instruct"
/// and "llama-3.1-8b-instruct-gguf-q4_k_m" collapse together while
/// "…-Coder-7B" and "…-VL-7B" stay distinct.
fn norm_key(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        // Single chars are noise EXCEPT digits 2-9, which carry
        // version info (Qwen3.8 vs Qwen3, Gemma-4 vs Gemma-3…).
        // 0/1 are dropped: they are quant _0/_1 suffixes (Q4_0, Q8_0).
        .filter(|t| !t.is_empty() && (t.len() > 1 || matches!(t.as_bytes()[0], b'2'..=b'9')))
        .filter(|t| !STRIP_TOKENS.contains(t) && !is_quant_token(t))
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) fn group_key(m: &MarketplaceModel) -> String {
    // Architecture is deliberately NOT in the key: publishers report
    // inconsistent arch strings for the same weights ("phi" vs
    // "mistral" for Phi-4). Name + param count is the reliable signal.
    let params = m.total_params_b
        .or(m.active_params_b)
        .map(|p| format!("{}", p.round() as i64))
        .unwrap_or_else(|| "?".into());
    format!("{}|{}", norm_key(&m.name), params)
}

/// Pick score for the canonical entry of a duplicate group —
/// higher wins. Official publishers dominate; otherwise quants,
/// popularity and catalog priority decide.
fn pick_score(m: &MarketplaceModel) -> (u8, u64, usize, u64) {
    let official = if is_official(&m.publisher) { 1 } else { 0 };
    let pop = m.downloads.unwrap_or(0).saturating_add(m.likes.unwrap_or(0) * 10);
    let priority = m.extra.get("priority").and_then(|v| v.as_u64()).unwrap_or(0);
    (official, pop, m.quantizations.len(), priority)
}

/// Merge `src`'s downloadable content into `dst` (canonical entry):
/// union of quantizations by name (largest file set wins), union of
/// categories/tags, best-of scalar metadata.
fn absorb(dst: &mut MarketplaceModel, src: &MarketplaceModel) {
    for q in &src.quantizations {
        match dst.quantizations.iter_mut().find(|d| d.name == q.name) {
            Some(d) => {
                if q.total_bytes > d.total_bytes {
                    *d = q.clone();
                } else if !d.recommended && q.recommended {
                    d.recommended = true;
                }
            }
            None => dst.quantizations.push(q.clone()),
        }
    }
    for c in &src.categories {
        if !dst.categories.contains(c) { dst.categories.push(c.clone()); }
    }
    for t in &src.tags {
        if !dst.tags.contains(t) { dst.tags.push(t.clone()); }
    }
    dst.downloads = Some(dst.downloads.unwrap_or(0).max(src.downloads.unwrap_or(0)));
    dst.likes = Some(dst.likes.unwrap_or(0).max(src.likes.unwrap_or(0)));
    dst.is_new |= src.is_new;
    dst.vision |= src.vision;
    if dst.tool_calling.is_none() { dst.tool_calling = src.tool_calling; }
    if src.last_modified.as_deref() > dst.last_modified.as_deref() {
        dst.last_modified = src.last_modified.clone();
    }
    dst.recommended |= src.recommended;
    // A quant the canonical entry lost in the merge may invalidate
    // the editorial pick — keep it only if it still exists.
    if let Some(rq) = &dst.recommended_quant {
        if !dst.quantizations.iter().any(|q| &q.name == rq) {
            dst.recommended_quant = None;
        }
    }
}

/// Mark duplicate catalog entries. Runs once per catalog load —
/// cheap (≈1k entries) and deterministic.
pub fn dedupe_models(models: &mut Vec<MarketplaceModel>) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in models.iter().enumerate() {
        if m.source != ModelSource::Catalog { continue; }
        groups.entry(group_key(m)).or_default().push(i);
    }
    // winner index per group + list of loser indices
    let mut losers: Vec<(usize, usize)> = Vec::new(); // (loser, winner)
    for idxs in groups.values() {
        if idxs.len() < 2 { continue; }
        let mut best = idxs[0];
        for &i in &idxs[1..] {
            if pick_score(&models[i]) > pick_score(&models[best]) { best = i; }
        }
        for &i in idxs {
            if i != best { losers.push((i, best)); }
        }
    }
    if losers.is_empty() { return; }

    // Absorb loser content into winners first (clone to satisfy borrowck).
    let winner_ids: Vec<String> = losers.iter().map(|&(_, w)| models[w].id.clone()).collect();
    let loser_snapshots: Vec<MarketplaceModel> = losers.iter().map(|&(l, _)| models[l].clone()).collect();
    let mut absorbed: HashMap<String, MarketplaceModel> = HashMap::new();
    for (snap, wid) in loser_snapshots.iter().zip(winner_ids.iter()) {
        let acc = absorbed.entry(wid.clone()).or_insert_with(|| models.iter()
            .find(|m| &m.id == wid).cloned().unwrap_or_else(|| snap.clone()));
        absorb(acc, snap);
    }
    // Write merged winners back.
    for (wid, merged) in absorbed {
        if let Some(m) = models.iter_mut().find(|m| m.id == wid) {
            *m = merged;
        }
    }
    // Mark losers.
    for (l, w) in losers {
        let wid = models[w].id.clone();
        models[l].duplicate_of = Some(wid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, publisher: &str, name: &str, params: f64, quants: &[&str]) -> MarketplaceModel {
        MarketplaceModel {
            id: id.into(), source: ModelSource::Catalog, name: name.into(),
            publisher: publisher.into(), description: String::new(),
            repo_id: None, categories: vec![], architecture: None,
            total_params_b: Some(params), active_params_b: None, is_moe: false,
            context_length: None,
            quantizations: quants.iter().map(|n| QuantInfo {
                name: n.to_string(), total_bytes: 1_000_000_000,
                files: vec![], recommended: false, sha256: None, companion_bytes: 0, compatibility: None,
            }).collect(),
            recommended_quant: None, vision: false, tool_calling: None,
            license: None, downloads: None, likes: None, last_modified: None,
            tags: vec![], recommended: false, is_new: false,
            website: None, documentation: None, logo: None, cover: None,
            benchmarks: vec![], extra: serde_json::json!({}),
            installed_file: None, duplicate_of: None,
        }
    }

    #[test]
    fn norm_collapses_publisher_and_quant_noise() {
        assert_eq!(norm_key("Qwen3-8B"), norm_key("Qwen3-8B-GGUF-Q4_K_M"));
        assert_eq!(norm_key("Meta-Llama-3.1-8B-Instruct"),
                   norm_key("meta-llama-3.1-8b-instruct-unsloth"));
        assert_ne!(norm_key("Qwen2.5-7B-Instruct"), norm_key("Qwen2.5-Coder-7B-Instruct"));
        assert_ne!(norm_key("Qwen3-VL-8B"), norm_key("Qwen3-8B"));
        // "_0"/"_1" quant suffixes and publisher qat tags are noise.
        assert_eq!(norm_key("gemma-4-12b-it-qat-q4_0"), norm_key("gemma-4-12b-it"));
        assert_eq!(norm_key("Qwen3-8B"), norm_key("Qwen3-8B-Q8_0"));
    }

    #[test]
    fn official_wins_and_quants_merge() {
        let mut models = vec![
            mk("catalog:unsloth-qwen3-8b", "Unsloth", "Qwen3-8B-GGUF", 8.0, &["IQ3_XXS", "Q4_K_M"]),
            mk("catalog:qwen-qwen3-8b", "Qwen", "Qwen3-8B", 8.0, &["Q4_K_M", "Q8_0"]),
            mk("catalog:other", "Someone", "Totally-Other-7B", 7.0, &["Q4_K_M"]),
        ];
        models[0].downloads = Some(5000);
        dedupe_models(&mut models);
        let official = &models[1];
        assert_eq!(official.duplicate_of, None);
        assert!(official.quantizations.iter().any(|q| q.name == "IQ3_XXS"));
        assert!(official.quantizations.iter().any(|q| q.name == "Q8_0"));
        assert_eq!(models[0].duplicate_of.as_deref(), Some(official.id.as_str()));
        // Popularity merges into the canonical card.
        assert_eq!(official.downloads, Some(5000));
        assert_eq!(models[2].duplicate_of, None);
    }
}
