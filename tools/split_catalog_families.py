#!/usr/bin/env python3
"""Split catalog/models/*.json into per-family folders and
build the media/families logo set + index media manifest.

Family assignment mirrors how Auralyne recommends models
(src-tauri/src/marketplace/recommendation.rs): utility models first
(embeddings/rerank/tts/stt/classification/translation/image-gen/audio),
then moe (architecture family), then the conversational categories in
discover-section order, generalist as the conversational fallback.

Brand detection (media/families/<slug>) is name/repo/architecture based —
publishers are mostly quantizers (unsloth, bartowski...), not brands.
The slug table MUST stay in sync with detect_model_family() in
src-tauri/src/marketplace/family.rs.
"""
import json
import os
import re
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CAT = os.path.join(ROOT, "catalog")
MODELS = os.path.join(CAT, "models")
MEDIA_FAM = os.path.join(CAT, "media", "families")
INDEX = os.path.join(CAT, "catalog-index.json")

# ---------------------------------------------------------------- folders
# (folder_id, predicate) — first match wins. Mirrors recommendation.rs
# UTIL_CATS/UTIL_TAGS + the discover-section categories.
UTILITY_TAGS = {
    "embeddings": ["embedding", "feature-extraction", "sentence-similarity"],
    "reranking": ["rerank"],
    "tts": ["text-to-speech", "speech-synthesis"],
    "stt": ["automatic-speech-recognition", "speech-recognition", "asr"],
    "classification": ["text-classification", "audio-classification"],
    "translation": ["translation", "nllb"],
    "image-generation": ["text-to-image", "image-generation", "diffusion",
                         "stable-diffusion", "sdxl", "flux"],
    "audio": ["audio", "whisper", "tts", "stt", "speech"],
}

def tags_of(m):
    return [str(t).lower() for t in (m.get("tags") or [])]

def cats_of(m):
    return [str(c).lower() for c in (m.get("categories") or [])]

def has_tag(m, *needles):
    return any(any(n in t for n in needles) for t in tags_of(m))

def model_family(m):
    cats, tags = cats_of(m), tags_of(m)
    if "embeddings" in cats or has_tag(m, *UTILITY_TAGS["embeddings"]):
        return "embeddings"
    if "reranking" in cats or has_tag(m, *UTILITY_TAGS["reranking"]):
        return "reranking"
    if "tts" in cats or has_tag(m, *UTILITY_TAGS["tts"]):
        return "tts"
    if "stt" in cats or has_tag(m, *UTILITY_TAGS["stt"]):
        return "stt"
    if "classification" in cats or has_tag(m, *UTILITY_TAGS["classification"]):
        return "classification"
    if "translation" in cats or has_tag(m, *UTILITY_TAGS["translation"]):
        return "translation"
    if ("image-generation" in cats
            or any(t in ("text-to-image", "image-generation") for t in tags)
            or has_tag(m, "diffusion", "stable-diffusion", "sdxl", "flux")):
        return "image-generation"
    if "audio" in cats or has_tag(m, "whisper", "text-to-speech",
                                 "automatic-speech-recognition"):
        return "audio"
    # MoE is an architecture family users browse explicitly.
    if (m.get("is_moe")
            or "moe" in tags
            or "moe" in str(m.get("architecture") or "").lower()
            or re.search(r"\bmoe\b", str(m.get("name") or "").lower())):
        return "moe"
    if ("vision" in cats
            or "vision" in [str(x).lower() for x in (m.get("modalities") or [])]
            or "image" in [str(x).lower() for x in (m.get("modalities") or [])]
            or has_tag(m, "vision", "image-text", "multimodal")):
        return "vision"
    if "coding" in cats or has_tag(m, "code", "coder", "fim"):
        return "coding"
    if "reasoning" in cats or has_tag(m, "reasoning", "reason", "think", "r1"):
        return "reasoning"
    if "long-context" in cats:
        return "long-context"
    if ("lightweight" in cats or has_tag(m, "lightweight", "small", "edge")):
        return "lightweight"
    if "specialized" in cats:
        return "specialized"
    if "experimental" in cats:
        return "experimental"
    if "generalist" in cats or has_tag(m, "conversational", "chat", "instruct"):
        return "generalist"
    return "other"

# ------------------------------------------------------------ brand logos
# (slug, [needles]) — first match wins, checked against
# name + repo_id + architecture + publisher (lowercased).
# Keep in sync with detect_model_family() in
# src-tauri/src/marketplace/family.rs.
BRAND_RULES = [
    # liquid first: LFM names often mention qwen (tokenizer/base) but
    # belong to Liquid AI.
    ("liquid",      ["lfm", "liquid"]),
    ("qwen",        ["qwen", "qwq"]),
    ("deepseek",    ["deepseek"]),
    ("janus",       ["janus"]),
    ("llama",       ["llama"]),
    # Meta non-Llama brands (Muse Glimmer…) — precise needles only:
    # llama/meta-llama entries are already claimed by the llama rule.
    ("meta",        ["muse-glimmer", "muse_glimmer", "meta-models/"]),
    ("mistral",     ["mistral", "mixtral", "magistral", "devstral",
                     "codestral", "pixtral", "ministral", "voxtral"]),
    ("medgemma",    ["medgemma"]),
    ("gemma",       ["gemma"]),
    ("phi",         ["phi-3", "phi-4", "phi ", "phi2", "phi3", "phi4"]),
    ("glm",         ["glm", "chatglm", "cogview"]),
    ("kimi",        ["kimi", "moonshot"]),
    ("minicpm",     ["minicpm"]),
    ("internvl",    ["internvl"]),
    ("internlm",    ["internlm", "intern"]),
    ("nemotron",    ["nemotron"]),
    ("granite",     ["granite"]),
    ("olmo",        ["olmo"]),
    ("smollm",      ["smollm", "smol-"]),
    ("arctic",      ["arctic"]),
    ("command",     ["command-r", "command a", "cohere command"]),
    ("aya",         ["aya ", "aya-", "cohere aya", "c4ai-aya"]),
    ("dbrx",        ["dbrx", "databricks"]),
    ("falcon",      ["falcon"]),
    ("stablelm",    ["stablelm", "stable-code", "stabilityai stable"]),
    ("gpt-oss",     ["gpt-oss", "gpt_oss", "openai gpt"]),
    ("openai",      ["whisper", "openai/"]),
    ("seed",        ["seed-oss", "bytedance seed", "seed1", "seed2"]),
    ("hunyuan",     ["hunyuan", "tencent"]),
    ("ernie",       ["ernie", "baidu"]),
    ("baichuan",    ["baichuan"]),
    ("llava",       ["llava"]),
    ("flux",        ["flux", "black-forest"]),
    ("sdxl",        ["sdxl", "stable-diffusion-xl"]),
    ("stable-diffusion", ["stable-diffusion", "stable_diffusion"]),
    ("whisper",     ["whisper"]),
    ("bge",         ["bge-", "bge ", "bge_", "/bge"]),
    ("e5",          ["intfloat/e5", " e5-", "e5-"]),
    ("gte",         ["gte-", "thenlper/gte", "alibaba-nlp/gte"]),
    ("nllb",        ["nllb", "no language left behind"]),
    ("seamless",    ["seamless"]),
    ("cohere",      ["cohere"]),
    ("vicuna",      ["vicuna"]),
    ("dolphin",     ["dolphin"]),
    ("hermes",      ["hermes"]),
    ("nous",        ["nousresearch", "nous-", "nous_"]),
    ("tulu",        ["tulu"]),
    ("zephyr",      ["zephyr"]),
    ("openchat",    ["openchat"]),
    ("starling",    ["starling"]),
    ("evo",         ["evo1", "evo-llama", "evolutionary"]),
    ("rwkv",        ["rwkv"]),
    ("mamba",       ["mamba", "falcon-mamba", "nemotron-mamba", "state-space"]),
    ("jamba",       ["jamba", "ai21"]),
    ("solar",       ["solar-", "upstage solar", "solar "]),
    ("exaone",      ["exaone", "lg ai"]),
    ("kandinsky",   ["kandinsky"]),
    ("yi",          ["yi-", "yi ", "01-ai/yi", "01.ai yi"]),
    ("kanana",      ["kanana", "kakaobrain"]),
    ("sea",         ["sea-lion", "sea_", "salmonn"]),
    ("molmo",       ["molmo"]),
    ("paligemma",   ["paligemma"]),
    ("idefics",     ["idefics"]),
    ("cogvlm",      ["cogvlm", "cogagent"]),
    ("kosmos",      ["kosmos"]),
    ("phi",         ["phi"]),
    ("tinyllama",   ["tinyllama"]),
    ("openhermes",  ["openhermes"]),
    ("starcoder",   ["starcoder", "bigcode"]),
    ("codegemma",   ["codegemma"]),
    ("replit",      ["replit-code", "replit code"]),
    ("wizard",      ["wizardlm", "wizardcoder"]),
    ("airoboros",   ["airoboros"]),
    ("neural",      ["neural-chat"]),
    ("dolphincoder", ["dolphincoder"]),
    ("everythinglm", ["everythinglm"]),
    ("openorca",    ["openorca"]),
    ("mpt",         ["mpt-", "mosaicml/mpt", "/mpt"]),
    ("falcon-h1",   ["falcon-h1", "tiiuae/falcon-h1"]),
    ("jais",        ["jais"]),
    ("bloom",       ["bloom"]),
    ("opt",         ["facebook/opt", "opt-13b", "opt-66b", "opt-175"]),
    ("gpt2",        ["gpt2", "gpt-2", "gpt-j", "gpt_neo", "gpt-neox"]),
    ("pythia",      ["pythia"]),
    ("redpajama",   ["redpajama"]),
    ("stable-code", ["stable-code"]),
    ("reka",        ["reka", "rekaai"]),
    ("arctic",      ["snowflake-arctic"]),
    ("nemochonk",   ["nemochonk"]),
    ("phonon",      ["phonon"]),
    ("flint",       ["flint"]),
    ("zac",         ["zac-"]),
    ("inkling",     ["inkling"]),
    ("underdog",    ["underdog"]),
]

def haystack(m):
    parts = [m.get("name") or "", m.get("repo_id") or "",
             m.get("architecture") or "", m.get("publisher") or ""]
    return " ".join(parts).lower()

def brand_slug(m):
    h = haystack(m)
    for slug, needles in BRAND_RULES:
        if any(n in h for n in needles):
            return slug
    return None

# ------------------------------------------------------------------ svg
def svg_for(slug):
    colors = {
        "qwen": "#615CED", "deepseek": "#4D6BFE", "llama": "#0467DF",
        "meta": "#0082FB",
        "mistral": "#FA520F", "gemma": "#4285F4", "phi": "#00A4EF",
        "glm": "#1F6FEB", "kimi": "#111111", "yi": "#7C3AED",
        "nemotron": "#76B900", "granite": "#0F62FE", "olmo": "#16A34A",
        "smollm": "#F59E0B", "whisper": "#10B981", "flux": "#18181B",
        "sdxl": "#7C3AED", "bge": "#2563EB", "gte": "#0EA5E9",
        "nllb": "#6366F1", "cohere": "#39594D", "openai": "#10A37F",
        "gpt-oss": "#10A37F", "janus": "#4D6BFE", "llava": "#EA580C",
    }
    color = colors.get(slug, "#334155")
    letter = slug[0].upper()
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n'
            f'  <rect width="256" height="256" rx="52" fill="{color}"/>\n'
            f'  <text x="128" y="172" font-family="Segoe UI, Arial, sans-serif" '
            f'font-size="140" font-weight="700" fill="#ffffff" '
            f'text-anchor="middle">{letter}</text>\n</svg>\n')

def main():
    files = sorted(f for f in os.listdir(MODELS) if f.endswith(".json"))
    if not files:
        sys.exit("no model files in catalog/models")

    index = json.load(open(INDEX, encoding="utf-8"))
    index_models = index.get("models", [])
    on_disk = {f"models/{f}" for f in files}
    if set(index_models) != on_disk:
        print(f"[warn] index lists {len(index_models)} paths, disk has "
              f"{len(on_disk)} files — rebuilding index from disk")

    fam_dirs = {}
    brand_slugs = set()
    moved = []
    for fname in files:
        src = os.path.join(MODELS, fname)
        with open(src, encoding="utf-8") as fh:
            m = json.load(fh)
        fam = model_family(m)
        fam_dirs.setdefault(fam, 0)
        fam_dirs[fam] += 1
        slug = brand_slug(m)
        if slug:
            brand_slugs.add(slug)
        dst_dir = os.path.join(MODELS, fam)
        os.makedirs(dst_dir, exist_ok=True)
        dst = os.path.join(dst_dir, fname)
        if src != dst:
            shutil.move(src, dst)
            moved.append((fam, fname))

    # index: models/<fam>/<file>.json for every file on disk
    new_models = []
    for fam in sorted(os.listdir(MODELS)):
        fdir = os.path.join(MODELS, fam)
        if not os.path.isdir(fdir):
            continue
        for f in sorted(os.listdir(fdir)):
            if f.endswith(".json"):
                new_models.append(f"models/{fam}/{f}")
    index["models"] = new_models

    # media manifest: families placeholders actually present
    os.makedirs(MEDIA_FAM, exist_ok=True)
    for slug in sorted(brand_slugs):
        path = os.path.join(MEDIA_FAM, f"{slug}.svg")
        if not os.path.exists(path):
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(svg_for(slug))
    media_files = []
    for root, _dirs, fs in os.walk(os.path.join(CAT, "media")):
        for f in sorted(fs):
            if f.lower().endswith((".png", ".svg", ".webp", ".jpg", ".jpeg")):
                rel = os.path.relpath(os.path.join(root, f), CAT).replace("\\", "/")
                media_files.append(rel)
    index["media"] = sorted(media_files)

    with open(INDEX, "w", encoding="utf-8") as fh:
        json.dump(index, fh, indent=2, ensure_ascii=False)
        fh.write("\n")

    # README for the logo drop zone
    readme = os.path.join(MEDIA_FAM, "README.md")
    if not os.path.exists(readme):
        with open(readme, "w", encoding="utf-8") as fh:
            fh.write(
                "# Model family logos\n\n"
                "Drop one logo per model family here as `<slug>.png`\n"
                "(recommended 256x256, transparent background). The app\n"
                "resolves `media/families/<slug>` to the first available\n"
                "extension in this order: png, webp, svg, jpg.\n\n"
                "The `.svg` files are auto-generated placeholders — replace\n"
                "them with real artwork; add the filename to\n"
                "`catalog-index.json` → `media` when adding new files.\n\n"
                "Detection is automatic from the model name/repo\n"
                "(see `src-tauri/src/marketplace/family.rs`).\n")

    print(f"models: {len(new_models)}")
    print("families:")
    for fam, n in sorted(fam_dirs.items(), key=lambda x: -x[1]):
        print(f"  {fam:20s} {n}")
    print(f"brand slugs: {len(brand_slugs)} -> "
          + ", ".join(sorted(brand_slugs)))
    print(f"media files: {len(media_files)}")

if __name__ == "__main__":
    main()
