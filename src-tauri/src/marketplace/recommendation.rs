// Recommendation engine.
//
// Scores catalog/HF models for the "Découvrir" page. Signals:
//   - fit:        compatibility of the quant that would actually be
//                 installed (recommended_quant), not just the best one
//   - quality:    downloads/likes + catalog priority + recency
//   - metadata:   completeness bonus — real models beat unknown repos
//   - publisher:  known organizations/quantizers get a small boost
//   - efficiency: quality per GB on the install quant
//
// Hard gate: a model whose BEST quant is Discouraged/Incompatible can
// never score above GATE_CAP — heavy models stay out of the top lists.
// Every recommendation carries human-readable reasons.

use crate::marketplace::types::*;
use crate::marketplace::quantization::quant_rank;
use serde::Serialize;

/// Models that cannot exceed this score: nothing installable on this
/// machine is better than "Discouraged".
const GATE_CAP: f64 = 20.0;

/// Official LLM providers + major quantization hosts. Models from
/// outside this list are still browsable but heavily penalized — they
/// must not occupy "recommended for you" slots.
const TRUSTED_PUBLISHERS: &[&str] = &[
    // Official model providers
    "qwen", "google", "gemma", "microsoft", "phi", "mistral", "mixtral",
    "meta-llama", "llama", "deepseek", "nvidia", "ibm", "granite",
    "thudm", "glm", "zai-org", "01-ai", "yi-",
    "allenai", "ai2", "databricks", "snowflake", "huggingfacetb",
    "sentence-transformers", "bge", "baai", "upstage", "jinaai",
    "stabilityai", "black-forest", "flux", "openai", "gpt-oss",
    "anthropic", "nousresearch", "cognitivecomputations",
    // Major GGUF quantizers / community hosts
    "unsloth", "bartowski", "ggml-org", "lmstudio", "mradermacher",
    "thebloke", "huihui", "davida", "failspy", "maziyarpanahi",
    "teknium", "gryphe", "sao10k", "neversleep", "mythomax",
    "auralyne",
];

/// Well-known publishers / quantizers — small editorial trust signal.
const KNOWN_PUBLISHERS: &[&str] = &[
    "qwen", "google", "gemma", "microsoft", "phi", "mistral", "mixtral",
    "meta-llama", "llama", "deepseek", "nvidia", "ibm", "granite",
    "thudm", "glm", "zai-org", "01-ai", "yi-", "01.ai",
    "nousresearch", "nous", "cognitivecomputations", "dolphin",
    "huihui", "davideau", "davida u", "failspy", "mradermacher",
    "thebloke", "lmstudio", "unsloth", "bartowski", "ggml-org",
    "ggml", "black-forest", "flux", "stability", "comfy", "openai",
    "anthropic", "huggingfacetb", "sentence-transformers", "bge",
    "baai", "snowflake", "databricks", "allenai", "ai2", "upstage",
    "sao10k", "teknium", "gryphe", "mythomax", "neversleep",
];

/// Official brand publishers — the model maker itself (Qwen, Google,
/// Meta-Llama, MistralAI, DeepSeek…), as opposed to GGUF quantizers
/// re-uploading the same weights. Official entries get a dedicated
/// boost on top of the generic trust signals.
const OFFICIAL_PUBLISHERS: &[&str] = &[
    "qwen", "google", "gemma", "meta-llama", "microsoft", "phi",
    "mistralai", "mixtral", "deepseek", "zai-org", "thudm", "glm",
    "moonshotai", "kimi", "nvidia", "ibm-granite", "granite",
    "huggingfacetb", "allenai", "databricks", "snowflake", "upstage",
    "baai", "01-ai", "liquidai", "lfm", "tencent", "openbmb",
    "nousresearch", "cognitivecomputations", "stabilityai",
    "black-forest", "jinaai", "sentence-transformers", "yi-",
];

/// Generations superseded by current releases — matched against the
/// lowercased model name. Heavy penalty: two+ generations old (Llama-2/3,
/// Qwen2, Gemma-2/3, Phi-3/4, GLM-4, DeepSeek-V3/R1, Codestral…) — a
/// new user should not be pushed toward them when current equivalents
/// (Qwen3.8/4, GLM-5, DeepSeek-V4, Kimi-K3, Gemma-4…) exist.
const OLD_GEN_NEEDLES: &[&str] = &[
    // Both hyphenated ("llama-3.2") and compact ("Llama3.2",
    // "Phi4", "Gemma3", "Mistral7B") spellings appear in the wild.
    "llama-2", "llama2", "llama-3", "llama3", "qwen-2-", "qwen2-",
    "qwen2.5", "qwen2-5", "gemma-2", "gemma2", "gemma-3", "gemma3",
    "phi-2", "phi-3", "phi3", "phi-4", "phi4", "mistral-7b",
    "mistral7", "mistral-nemo", "mistral-large",
    "mixtral", "falcon", "pythia", "dolly", "stablelm", "stable-code",
    "openchat", "zephyr", "wizardlm", "vicuna", "guanaco", "koala",
    "neural-chat", "starling", "platypus", "airoboros", "everythinglm",
    "openhermes", "hermes-2", "dolphin-2", "mpt-", "opt-13", "opt-30",
    "bloom", "gpt-neox", "gpt4all", "baize", "xwin", "tigerbot",
    "goliath", "samantha", "oasst", "koala-",
    // Previous-generation families with clear successors.
    "glm-4", "deepseek-v3", "deepseek-v2", "deepseek-r1", "yi-",
    "yi-coder", "solar",
    "internlm", "command-r", "nemotron-2", "nemotron-nano-12b",
    // Qwen3.5/3.6 superseded by the 3.8/4 line.
    "qwen3.5", "qwen3.6",
    // Previous-generation dedicated coders.
    "qwen2.5-coder", "deepseek-coder", "codestral", "codellama",
    "codegemma", "starcoder", "deepseek-r1-distill",
];

/// Borderline cases handled inline below (needles that would
/// false-positive on current variants).
#[allow(dead_code)]
const AGING_NEEDLES: &[&str] = &[
    "qwen3-vl-4b", // oldest VL size, superseded by 8B/32B
];

/// 2026-generation families — active boost so current releases
/// (Qwen3.8/4, GLM-5, DeepSeek-V4, Kimi-K3, Gemma-4, Mistral-5,
/// Nemotron-3.x, MiniMax-M…) outrank everything older.
const CURRENT_GEN_NEEDLES: &[&str] = &[
    "qwen3.8", "qwen4", "glm-5", "deepseek-v4", "kimi-k3", "kimi-k2.5",
    "gemma-4", "mistral-5", "minimax-m", "nemotron-3", "devstral",
    "magistral",
    "qwen3-next", "qwen3-coder-next", "qwen3-omni",
];

/// Community merges & uncensored variants (DavidAU "NEO-MAX-MTP",
/// abliterated/heretic fine-tunes, fusion merges…). Legitimate
/// downloads, but they must not outrank official releases — heavy
/// penalty, matching the JS-side COMMUNITY_NAME filter.
const COMMUNITY_NEEDLES: &[&str] = &[
    "uncensored", "abliterated", "heretic", "nsfw",
    "turbo-brilliance", "brilliance", "cold-fusion", "jumbo-fusion",
    "twin-turbo", "fusion-", "-fusion", "fable", "defiant",
    "dark-champion", "whiterabbitneo", "neo-max", "neo-coder",
    "neo-imatrix", "dolphin", "venice", "roleplay", "harem",
    "samantha", "mytho", "eq-bench", "stheno", "euryale", "noromaid",
];

/// Days since `last_modified` ("YYYY-MM-DD" or RFC3339), if parseable.
fn days_since_modified(s: Option<&str>) -> Option<i64> {
    let s = s?;
    let date = chrono::NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()?;
    Some((chrono::Utc::now().date_naive() - date).num_days())
}

#[derive(Debug, Clone, Serialize)]
pub struct ScoredModel {
    #[serde(flatten)]
    pub model: MarketplaceModel,
    pub score: f64,
    pub reasons: Vec<String>,
}

fn level_rank(l: &CompatLevel) -> u8 {
    match l {
        CompatLevel::Excellent => 4,
        CompatLevel::Compatible => 3,
        CompatLevel::Limited => 2,
        CompatLevel::Discouraged => 1,
        _ => 0,
    }
}

fn fit_points(l: &CompatLevel) -> f64 {
    match l {
        CompatLevel::Excellent => 40.0,
        CompatLevel::Compatible => 30.0,
        CompatLevel::Limited => 15.0,
        CompatLevel::Discouraged => 5.0,
        _ => 0.0,
    }
}

/// The quant the user would most likely install: explicit
/// recommended_quant, else the flagged "recommended" one, else first.
fn install_quant<'a>(model: &'a MarketplaceModel) -> Option<&'a QuantInfo> {
    if let Some(name) = &model.recommended_quant {
        if let Some(q) = model.quantizations.iter().find(|q| &q.name == name) {
            return Some(q);
        }
    }
    model.quantizations.iter().find(|q| q.recommended)
        .or_else(|| model.quantizations.first())
}

fn best_level(model: &MarketplaceModel) -> Option<CompatLevel> {
    model.quantizations.iter()
        .filter_map(|q| q.compatibility.as_ref().map(|c| c.level.clone()))
        .max_by_key(|l| level_rank(l))
}

/// Core scoring — no model clone, safe to call in sort keys.
fn evaluate(model: &MarketplaceModel) -> (f64, Vec<String>) {
    let mut score = 0.0f64;
    let mut reasons = Vec::new();

    // ---------- Fit (45%) — on the quant that would be installed ----------
    let iq = install_quant(model);
    let iq_level = iq.and_then(|q| q.compatibility.as_ref().map(|c| c.level.clone()));
    let evaluated = model.quantizations.iter().any(|q| q.compatibility.is_some());
    match &iq_level {
        Some(l) => {
            score += fit_points(l);
            match l {
                CompatLevel::Excellent => reasons.push("Excellent compatibilité matérielle estimée".into()),
                CompatLevel::Compatible => reasons.push("Compatible avec votre configuration".into()),
                CompatLevel::Limited => reasons.push("Compatible avec limitations (CPU/RAM)".into()),
                CompatLevel::Discouraged => reasons.push("Compatible mais juste — déconseillé".into()),
                _ => reasons.push("Incompatible avec votre configuration".into()),
            }
        }
        None if evaluated => { reasons.push("Aucune quantification compatible".into()); }
        None => { score += 10.0; reasons.push("Compatibilité non évaluée".into()); }
    }

    // ---------- Hard gate: nothing good anywhere → keep out of top lists ----------
    if let Some(bl) = best_level(model) {
        if level_rank(&bl) <= 1 {
            score = score.min(GATE_CAP);
            reasons.push("Trop lourd pour votre matériel".into());
        }
    }

    // ---------- Quality signals (30%) ----------
    if let Some(d) = model.downloads {
        let dscore = ((d as f64).ln() / 20.0_f64.ln()).clamp(0.0, 1.0); // ~5M downloads → 1.0
        score += dscore * 16.0;
        if d >= 1_000_000 { reasons.push(format!("Populaire : {}M téléchargements", d / 1_000_000)); }
    }
    if let Some(l) = model.likes {
        let lscore = ((l as f64).ln() / 12.0_f64.ln()).clamp(0.0, 1.0);
        score += lscore * 8.0;
    }
    if model.recommended { score += 5.0; reasons.push("Recommandé par Auralyne".into()); }
    if let Some(p) = model.extra.get("priority").and_then(|v| v.as_u64()) {
        score += (p.min(10) as f64) * 1.5;
    }

    // ---------- Recency (8%) ----------
    if model.is_new { score += 8.0; reasons.push("Nouveauté".into()); }
    // Publication date: fresh releases get a nudge, multi-year-old
    // models decay — the catalog keeps them browsable but they must
    // not outrank current generations on "pertinence".
    if let Some(days) = days_since_modified(model.last_modified.as_deref()) {
        if days <= 180 {
            score += 4.0;
            reasons.push("Publication récente".into());
        } else if days > 730 {
            score *= 0.85;
            reasons.push("Modèle ancien (publié il y a plus de 2 ans)".into());
        } else if days > 365 {
            score *= 0.95;
        }
    }

    // ---------- Metadata completeness (10%) — real models beat unknown repos ----------
    let mut meta = 0.0;
    if model.total_params_b.is_some() { meta += 3.0; }
    if model.context_length.is_some() { meta += 2.0; }
    if model.architecture.is_some() { meta += 2.0; }
    if model.repo_id.is_some() { meta += 2.0; }
    score += meta;

    // ---------- Publisher trust ----------
    let pub_l = model.publisher.to_lowercase();
    // Token-boundary match: "phi" must not fire on "graphite".
    let pub_norm = pub_l.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty()).collect::<Vec<_>>().join("-");
    let pub_has = |needles: &[&str]| needles.iter().any(|k| {
        let kn = k.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty()).collect::<Vec<_>>().join("-");
        pub_norm == kn
            || pub_norm.starts_with(&format!("{}-", kn))
            || pub_norm.ends_with(&format!("-{}", kn))
            || pub_norm.contains(&format!("-{}-", kn))
    });
    let official = pub_has(OFFICIAL_PUBLISHERS);
    let trusted = TRUSTED_PUBLISHERS.iter().any(|k| pub_l.contains(k));
    if official {
        score += 8.0;
        reasons.push("Marque officielle".into());
    }
    if trusted {
        score += 6.0;
        reasons.push("Éditeur reconnu".into());
    } else {
        // Unknown publishers stay browsable but never recommended.
        score *= 0.2;
        reasons.push("Éditeur non vérifié".into());
    }
    if KNOWN_PUBLISHERS.iter().any(|k| pub_l.contains(k)) {
        score += 4.0;
    }

    // ---------- Efficiency (12%) — quality per GB on the install quant ----------
    // Normalized to ~0..1 so the term stays within its 12-point budget:
    // (rank/90) * (15/(15+GB)) — a 5 GB Q8_0 scores ~0.67, a 13 GB one ~0.48.
    if let Some(q) = iq {
        let rank = quant_rank(&q.name) as f64;
        let gb = (q.total_bytes as f64 / 1e9).max(0.1);
        let eff = (rank / 90.0) * (15.0 / (15.0 + gb));
        score += eff * 12.0;
        if rank >= 70.0 { reasons.push(format!("Quantification {} : bon rapport qualité/taille", q.name)); }
        // Low-bit installs fit but produce degraded output — a smaller
        // model at Q4 is usually the better daily driver.
        if rank < 25.0 {
            score *= 0.5;
            reasons.push("Quantification très basse qualité (≤2 bits)".into());
        } else if rank < 40.0 {
            score *= 0.75;
            reasons.push("Quantification basse qualité (3 bits)".into());
        }
    }

    // ---------- Capability ----------
    // Reward models in the size band the user's GPU can actually exploit.
    // Below ~4B they underuse the hardware; above ~70B they mostly offload.
    // MoE models count their active params when total is unknown.
    let cap_params = model.total_params_b.or(model.active_params_b);
    if let Some(p) = cap_params {
        let cap = if (4.0..7.0).contains(&p) { 4.0 }
            else if (7.0..35.0).contains(&p) { 12.0 }
            else if (35.0..70.0).contains(&p) { 8.0 }
            else { 0.0 };
        score += cap;
        if cap >= 8.0 { reasons.push("Taille adaptée à votre matériel".into()); }
    }

    // Small capability bonuses
    if model.vision { score += 3.0; }
    if model.tool_calling == Some(true) { score += 2.0; }

    // ---------- Generational decay ----------
    // 2026 releases get an active boost; superseded families are cut
    // hard. Qwen3 needs custom rules: its dense instruct sizes are
    // old, but the A3B MoE / Next / Omni / VL / Coder-Next / 2507
    // refreshes are still current.
    let nl = model.name.to_lowercase();
    if CURRENT_GEN_NEEDLES.iter().any(|k| nl.contains(k)) {
        score += 6.0;
        reasons.push("Génération récente".into());
    }
    if OLD_GEN_NEEDLES.iter().any(|k| nl.contains(k)) {
        score *= 0.7;
        reasons.push("Génération ancienne".into());
    } else if AGING_NEEDLES.iter().any(|k| nl.contains(k))
        || (nl.contains("qwen3-30b-a3b") && !nl.contains("2507"))
    {
        score *= 0.9;
    } else {
        const QWEN3_OLD: &[&str] = &[
            "qwen3-0.6b", "qwen3-1.7b", "qwen3-4b", "qwen3-8b",
            "qwen3-14b", "qwen3-32b", "qwen3-72b",
        ];
        if QWEN3_OLD.iter().any(|k| nl.contains(k))
            || (nl.contains("qwen3-coder") && !nl.contains("qwen3-coder-next"))
        {
            score *= 0.75;
            reasons.push("Génération ancienne".into());
        }
    }

    // Community fine-tunes/merges (uncensored/abliterated/heretic/
    // fusion/NEO-MAX…) are legitimate but rarely the best pick —
    // halve their score so official releases win the top slots.
    // "-MTP" suffixes mark speculative-decoding merge variants too.
    let community = COMMUNITY_NEEDLES.iter().any(|k| nl.contains(k))
        || nl.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == "mtp" || t == "turbo");
    if community {
        score *= 0.4;
        reasons.push("Variante communautaire".into());
    }

    // Models without any quantization cannot be installed at all.
    if model.quantizations.is_empty() { score *= 0.3; }

    // No quant meets the VRAM-based quality floor — the model was
    // skipped by recommend_quant; it must not surface as a pick.
    if !model.quantizations.is_empty() && model.recommended_quant.is_none() {
        score *= 0.05;
        reasons.push("Aucune quantification de qualité suffisante pour votre VRAM".into());
    }

    // ---------- Tiny models are toys, not recommendations ----------
    // Sub-2B models fit trivially ("Excellent") and win on efficiency,
    // but they are not what a user wants as a daily-driver pick.
    // They remain reachable via the "Small Models" category.
    let min_q = model.quantizations.iter().map(|q| q.total_bytes).min().unwrap_or(0);
    let tiny = model.total_params_b.map(|p| p < 2.0).unwrap_or(false)
        || (model.total_params_b.is_none() && min_q > 0 && min_q < 1_500_000_000);
    if tiny {
        score *= 0.25;
        reasons.push("Modèle de très petite taille".into());
    }

    // ---------- Utility models are not chat assistants ----------
    // Embedding/retrieval/ASR/TTS/image-gen models are legitimate
    // catalog entries but must never occupy "recommended for you"
    // slots — they cannot hold a conversation.
    const UTIL_CATS: &[&str] = &["embeddings", "reranking", "tts", "stt", "classification", "translation"];
    const UTIL_TAGS: &[&str] = &[
        "embedding", "feature-extraction", "sentence-similarity", "rerank",
        "text-to-speech", "speech-synthesis", "automatic-speech-recognition",
        "text-classification", "audio-classification",
        "text-to-image", "image-generation", "text-to-video", "image-to-image",
        "text-to-audio",
    ];
    let util_cat = model.categories.iter().any(|c| UTIL_CATS.contains(&c.as_str()));
    let util_tag = model.tags.iter().any(|t| {
        let tl = t.to_lowercase();
        UTIL_TAGS.iter().any(|p| tl.contains(p))
    });
    if util_cat || util_tag {
        score *= 0.15;
        reasons.push("Modèle utilitaire (non conversationnel)".into());
    }

    (score.round(), reasons)
}

/// Score a model that already has compatibility evaluated.
pub fn score(model: &MarketplaceModel) -> ScoredModel {
    let (s, reasons) = evaluate(model);
    ScoredModel { model: model.clone(), score: s, reasons }
}

/// Numeric score only — cheap, no clone. For sorting large lists.
pub fn score_value(model: &MarketplaceModel) -> f64 {
    evaluate(model).0
}

/// Code-specialist models (Qwen*-Coder, CodeLlama, Devstral…) are
/// legitimate picks for "coding" sections, but a dedicated coder is
/// not the best all-rounder — it must not take the generalist slot
/// even when the catalog also tags it "generalist".
fn is_code_specialist(m: &MarketplaceModel) -> bool {
    const SUB: &[&str] = &[
        "codestral", "codellama", "codegemma", "starcoder", "devstral",
        "wizardcoder", "octocoder", "incoder", "codet5", "code-t5",
        "codegen", "deepseek-coder", "code-llama", "code llama",
    ];
    let nl = m.name.to_lowercase();
    // "coder" only as a whole token — "encoder"/"decoder" models are
    // utility entries, not code assistants.
    let coder_tok = nl
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| t == "coder");
    coder_tok || SUB.iter().any(|k| nl.contains(k))
}

/// MoE detection for recommendation shaping: trust the catalog flag,
/// but fall back to the active/total params ratio and well-known MoE
/// family names so unflagged entries (gpt-oss, GLM-Air, REAP prunes…)
/// are still recognized.
fn is_moe_model(m: &MarketplaceModel) -> bool {
    if m.is_moe {
        return true;
    }
    if let (Some(t), Some(a)) = (m.total_params_b, m.active_params_b) {
        if t > 1.0 && a > 0.0 && a < t * 0.7 {
            return true;
        }
    }
    let nl = m.name.to_lowercase();
    const NAMES: &[&str] = &[
        "mixtral", "gpt-oss", "deepseek-v3", "deepseek-r1", "deepseek-v2",
        "glm-4.5-air", "glm-4.6", "qwen3-next", "olmoe", "snowflake-arctic",
        "jetmoe", "openmoe", "xverse", "dbrx",
    ];
    NAMES.iter().any(|k| nl.contains(k))
        || nl.contains("a2.7b")
        || nl.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == "moe" || t == "a3b")
}

/// Pick the best model matching a discover section predicate.
pub fn pick_for_section<'a>(scored: &'a [ScoredModel], section: &str) -> Option<&'a ScoredModel> {
    let pred: fn(&MarketplaceModel) -> bool = match section {
        "best_generalist" => |m| {
            m.categories.iter().any(|c| c == "generalist" || c == "general")
                && !is_code_specialist(m)
                && !is_moe_model(m)
        },
        "best_coding" => |m| m.categories.iter().any(|c| c == "coding" || c == "code"),
        "best_vision" => |m| m.vision,
        "best_reasoning" => |m| m.categories.iter().any(|c| c == "reasoning"),
        "best_lightweight" => |m| {
            m.quantizations.iter()
                .filter(|q| q.compatibility.as_ref().map(|c| c.level == CompatLevel::Excellent).unwrap_or(false))
                .map(|q| q.total_bytes)
                .min()
                .map(|b| b < 6_000_000_000)
                .unwrap_or(false)
        },
        "best_long_context" => |m| m.context_length.map(|c| c >= 32768).unwrap_or(false),
        "best_value" => |m| {
            // best score among models whose best quant is "Excellent"
            m.quantizations.iter().any(|q| q.compatibility.as_ref().map(|c| c.level == CompatLevel::Excellent).unwrap_or(false))
        },
        "new_releases" => |m| m.is_new,
        _ => |_| true,
    };
    scored.iter()
        .filter(|s| pred(&s.model))
        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
}
