// Model family (brand) detection for catalog card artwork.
//
// Maps a catalog entry to a media slug — `media/families/<slug>` —
// resolved lazily by CatalogManager::media_data_url. Detection runs on
// name + repo_id + architecture + publisher because catalog publishers
// are mostly quantizers (unsloth, bartowski…), not model brands.
//
// The rule table MUST stay in sync with BRAND_RULES in
// tools/split_catalog_families.py (first match wins).

/// Ordered (slug, needles) rules — checked against the lowercased
/// haystack of name/repo_id/architecture/publisher.
const BRAND_RULES: &[(&str, &[&str])] = &[
    // liquid first: LFM names often mention qwen (tokenizer/base) but
    // belong to Liquid AI.
    ("liquid", &["lfm", "liquid"]),
    ("qwen", &["qwen", "qwq"]),
    ("deepseek", &["deepseek"]),
    ("janus", &["janus"]),
    ("llama", &["llama"]),
    // Meta non-Llama brands (Muse Glimmer…) — precise needles only:
    // llama/meta-llama entries are already claimed by the llama rule.
    ("meta", &["muse-glimmer", "muse_glimmer", "meta-models/"]),
    ("mistral", &["mistral", "mixtral", "magistral", "devstral",
        "codestral", "pixtral", "ministral", "voxtral"]),
    ("medgemma", &["medgemma"]),
    ("gemma", &["gemma"]),
    ("phi", &["phi-3", "phi-4", "phi ", "phi2", "phi3", "phi4", "phi"]),
    ("glm", &["glm", "chatglm", "cogview"]),
    ("kimi", &["kimi", "moonshot"]),
    ("minicpm", &["minicpm"]),
    ("internvl", &["internvl"]),
    ("internlm", &["internlm", "intern"]),
    ("nemotron", &["nemotron"]),
    ("granite", &["granite"]),
    ("olmo", &["olmo"]),
    ("smollm", &["smollm", "smol-"]),
    ("arctic", &["arctic"]),
    ("command", &["command-r", "command a", "cohere command"]),
    ("aya", &["aya ", "aya-", "cohere aya", "c4ai-aya"]),
    ("dbrx", &["dbrx", "databricks"]),
    ("falcon", &["falcon"]),
    ("stablelm", &["stablelm", "stable-code", "stabilityai stable"]),
    ("gpt-oss", &["gpt-oss", "gpt_oss", "openai gpt"]),
    ("openai", &["whisper", "openai/"]),
    ("seed", &["seed-oss", "bytedance seed", "seed1", "seed2"]),
    ("hunyuan", &["hunyuan", "tencent"]),
    ("ernie", &["ernie", "baidu"]),
    ("baichuan", &["baichuan"]),
    ("llava", &["llava"]),
    ("flux", &["flux", "black-forest"]),
    ("sdxl", &["sdxl", "stable-diffusion-xl"]),
    ("stable-diffusion", &["stable-diffusion", "stable_diffusion"]),
    ("whisper", &["whisper"]),
    ("bge", &["bge-", "bge ", "bge_", "/bge"]),
    ("e5", &["intfloat/e5", " e5-", "e5-"]),
    ("gte", &["gte-", "thenlper/gte", "alibaba-nlp/gte"]),
    ("nllb", &["nllb", "no language left behind"]),
    ("seamless", &["seamless"]),
    ("cohere", &["cohere"]),
    ("vicuna", &["vicuna"]),
    ("dolphin", &["dolphin"]),
    ("hermes", &["hermes"]),
    ("nous", &["nousresearch", "nous-", "nous_"]),
    ("tulu", &["tulu"]),
    ("zephyr", &["zephyr"]),
    ("openchat", &["openchat"]),
    ("starling", &["starling"]),
    ("evo", &["evo1", "evo-llama", "evolutionary"]),
    ("rwkv", &["rwkv"]),
    ("mamba", &["mamba", "falcon-mamba", "nemotron-mamba", "state-space"]),
    ("jamba", &["jamba", "ai21"]),
    ("solar", &["solar-", "upstage solar", "solar "]),
    ("exaone", &["exaone", "lg ai"]),
    ("kandinsky", &["kandinsky"]),
    ("yi", &["yi-", "yi ", "01-ai/yi", "01.ai yi"]),
    ("kanana", &["kanana", "kakaobrain"]),
    ("sea", &["sea-lion", "sea_", "salmonn"]),
    ("molmo", &["molmo"]),
    ("paligemma", &["paligemma"]),
    ("idefics", &["idefics"]),
    ("cogvlm", &["cogvlm", "cogagent"]),
    ("kosmos", &["kosmos"]),
    ("tinyllama", &["tinyllama"]),
    ("openhermes", &["openhermes"]),
    ("starcoder", &["starcoder", "bigcode"]),
    ("codegemma", &["codegemma"]),
    ("replit", &["replit-code", "replit code"]),
    ("wizard", &["wizardlm", "wizardcoder"]),
    ("airoboros", &["airoboros"]),
    ("neural", &["neural-chat"]),
    ("dolphincoder", &["dolphincoder"]),
    ("everythinglm", &["everythinglm"]),
    ("openorca", &["openorca"]),
    ("mpt", &["mpt-", "mosaicml/mpt", "/mpt"]),
    ("falcon-h1", &["falcon-h1", "tiiuae/falcon-h1"]),
    ("jais", &["jais"]),
    ("bloom", &["bloom"]),
    ("opt", &["facebook/opt", "opt-13b", "opt-66b", "opt-175"]),
    ("gpt2", &["gpt2", "gpt-2", "gpt-j", "gpt_neo", "gpt-neox"]),
    ("pythia", &["pythia"]),
    ("redpajama", &["redpajama"]),
    ("stable-code", &["stable-code"]),
    ("reka", &["reka", "rekaai"]),
    ("nemochonk", &["nemochonk"]),
    ("phonon", &["phonon"]),
    ("flint", &["flint"]),
    ("zac", &["zac-"]),
    ("inkling", &["inkling"]),
    ("underdog", &["underdog"]),
];

/// Detect the brand slug for a catalog entry. Returns None when no
/// rule matches — the card then falls back to no artwork.
pub fn detect_slug(name: &str, repo_id: Option<&str>, architecture: Option<&str>, publisher: &str) -> Option<&'static str> {
    let hay = format!(
        "{} {} {} {}",
        name,
        repo_id.unwrap_or(""),
        architecture.unwrap_or(""),
        publisher
    )
    .to_lowercase();
    BRAND_RULES
        .iter()
        .find(|(_, needles)| needles.iter().any(|n| hay.contains(n)))
        .map(|(slug, _)| *slug)
}

/// Repo-relative media reference (no extension — resolved against the
/// catalog media manifest by media_data_url).
pub fn logo_reference(name: &str, repo_id: Option<&str>, architecture: Option<&str>, publisher: &str) -> Option<String> {
    detect_slug(name, repo_id, architecture, publisher)
        .map(|s| format!("media/families/{}", s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_families() {
        assert_eq!(detect_slug("Qwen3 32B", Some("unsloth/Qwen3-32B-GGUF"), Some("qwen3"), "Qwen"), Some("qwen"));
        assert_eq!(detect_slug("Llama 3.3 70B", Some("bartowski/Meta-Llama-3.3-70B-Instruct-GGUF"), Some("llama"), "Meta"), Some("llama"));
        assert_eq!(detect_slug("DeepSeek-R1 Distill", None, Some("deepseek"), "DeepSeek"), Some("deepseek"));
        assert_eq!(detect_slug("Gemma 3 27B", Some("unsloth/gemma-3-27b-it-GGUF"), Some("gemma3"), "Google"), Some("gemma"));
        assert_eq!(detect_slug("Phi-4 Mini", None, Some("phi3"), "Microsoft"), Some("phi"));
        assert_eq!(detect_slug("GLM-4.5 Air", Some("zai-org/GLM-4.5-Air-GGUF"), Some("glm4"), "Zhipu"), Some("glm"));
        assert_eq!(detect_slug("Kimi K2", Some("moonshotai/Kimi-K2-GGUF"), None, "Moonshot"), Some("kimi"));
        assert_eq!(detect_slug("LFM2 24B A2B", Some("LiquidAI/LFM2-24B-A2B-GGUF"), Some("lfm2"), "LiquidAI"), Some("liquid"));
        assert_eq!(detect_slug("LFM3 Coder 1.7B", Some("LiquidAI/LFM3-Coder-1.7B-GGUF"), Some("lfm3"), "LiquidAI"), Some("liquid"));
        assert_eq!(detect_slug("Muse-Glimmer-1.5-30B-GGUF", Some("unsloth/Muse-Glimmer-1.5-30B-GGUF"), None, "unsloth"), Some("meta"));
        assert_eq!(detect_slug("Llama 3.3 70B", Some("meta-models/Meta-Llama-3.3-70B-GGUF"), Some("llama"), "Meta"), Some("llama"));
        assert_eq!(detect_slug("Unknown Fine-tune 7B", Some("someone/random-gguf"), Some("llama"), "Someone"), Some("llama"));
        assert_eq!(detect_slug("Totally Random 1B", Some("x/y"), None, "x"), None);
    }
}
