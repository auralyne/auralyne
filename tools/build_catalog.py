#!/usr/bin/env python3
"""Build the official Auralyne catalog from live Hugging Face data.

Queries the HF Hub API across many search axes (downloads, likes, recency,
trending, per-task), inspects each candidate repo (files, sizes, license,
tags), extracts GGUF quantizations exactly like the Rust backend does, and
emits catalog JSON files matching CatalogModelEntry (schema v1) plus
catalog-index.json — ready to publish as a GitHub release asset set.

Only real API data is used. Fields that cannot be verified stay null.
"""
import json, re, sys, time, urllib.request, urllib.parse, os
from pathlib import Path

HF = "https://huggingface.co"
OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "catalog")
MIN_DOWNLOADS = int(os.environ.get("CATALOG_MIN_DL", "10000"))
MIN_DOWNLOADS_KEEP = int(os.environ.get("CATALOG_KEEP_DL", "20000"))
MAX_MODELS = int(os.environ.get("CATALOG_MAX", "1000"))
PER_QUERY = int(os.environ.get("CATALOG_PER_QUERY", "100"))
SLEEP = float(os.environ.get("CATALOG_SLEEP", "0.12"))

# Mirror of src-tauri/src/marketplace/quantization.rs KNOWN_QUANTS —
# longest/specific first so _XL and multi-char tokens win over prefixes.
KNOWN_QUANTS = [
    "TQ4_0", "TQ3_0", "TQ2_0", "TQ1_0", "PQ2_0", "PQ1_0",
    "Q8_K_XL", "Q6_K_XL", "Q5_K_XL", "Q4_K_XL", "Q3_K_XL", "Q2_K_XL",
    "NVFP4", "FP8",
    "IQ4_XS", "IQ4_NL", "IQ3_XXS", "IQ3_XS", "IQ3_S", "IQ3_M",
    "IQ2_M", "IQ2_XXS", "IQ2_XS", "IQ2_S", "IQ1_S", "IQ1_M",
    "Q2_K_S", "Q2_K", "Q3_K_S", "Q3_K_M", "Q3_K_L", "Q3_K",
    "Q4_0", "Q4_1", "Q4_K_S", "Q4_K_M", "Q4_K",
    "Q5_0", "Q5_1", "Q5_K_S", "Q5_K_M", "Q5_K",
    "Q6_K", "Q8_0", "MXFP4",
    "F16", "BF16", "F32",
]

def api(path, retries=4):
    req = urllib.request.Request(HF + path, headers={"Accept": "application/json", "User-Agent": "Auralyne-catalog-builder"})
    for attempt in range(retries):
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code in (429, 500, 502, 503) and attempt < retries - 1:
                wait = float(e.headers.get("Retry-After") or 5 * (attempt + 1))
                time.sleep(min(wait, 60))
                continue
            raise
        except Exception:
            if attempt < retries - 1:
                time.sleep(2 * (attempt + 1))
                continue
            raise
    raise RuntimeError("unreachable")

def raw_text(repo, rev, name="README.md"):
    url = f"{HF}/{repo}/raw/{rev}/{name}"
    for attempt in range(3):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "Auralyne-catalog-builder"})
            with urllib.request.urlopen(req, timeout=20) as r:
                return r.read(20000).decode("utf-8", "replace")
        except urllib.error.HTTPError as e:
            if e.code in (429, 500, 502, 503) and attempt < 2:
                time.sleep(5 * (attempt + 1)); continue
            return ""
        except Exception:
            if attempt < 2:
                time.sleep(2); continue
            return ""
    return ""

def is_gguf(fn): return fn.lower().endswith(".gguf")
def is_mmproj(fn): return "mmproj" in fn.lower()

def is_draft(fn):
    """Speculative-decoding draft heads (dflash/dspark/draft/dfly/eagle-N)
    — downloaded as companions, NOT vision towers."""
    stem = fn.rsplit("/", 1)[-1].lower()
    if stem.startswith(("dflash-", "dspark-", "draft-")):
        return True
    if "-dspark-" in stem or "-dflash-" in stem or "-draft-" in stem:
        return True
    if "dfly" in stem:
        return True
    for m in re.finditer("eagle", stem):
        i = m.start()
        if i + 5 < len(stem) and stem[i + 5].isdigit():
            return True
    return False

def draft_file_rank(fn):
    """Mirror of quantization.rs draft_file_rank: Q8_0 drafts give the
    best acceptance; FP drafts are last resort."""
    n = fn.lower()
    if "q8_0" in n: return 0
    if "q4_k_m" in n: return 1
    if "q4_k" in n: return 2
    if any(t in n for t in ("q4_0", "q4_1", "int4", "nvfp4", "q5", "q6")): return 3
    if any(t in n for t in ("bf16", "f16", "f32")): return 5
    return 4

def pick_best(files, rank_fn, size_key="size_bytes"):
    if not files: return 0
    return min(files, key=lambda f: (rank_fn(f["filename"]), f.get(size_key) or 0)).get(size_key) or 0

def mmproj_rank(fn):
    """Mirror of downloads.rs pick_best_mmproj: F16 > BF16 > smallest."""
    n = fn.lower()
    if "f16" in n: return 0
    if "bf16" in n: return 1
    if "f32" in n: return 3
    return 2

def companion_bytes(mmproj, drafts):
    """Bytes of companion files always installed next to the weights:
    best mmproj projector + best speculative draft head."""
    return pick_best(mmproj, mmproj_rank) + pick_best(drafts, draft_file_rank)

def is_auxiliary(fn):
    """Draft heads / vision towers — not standalone model quants."""
    stem = fn.rsplit("/", 1)[-1].lower()
    if stem.startswith(("dflash-", "dspark-", "draft-", "mtp-")):
        return True
    if "-dspark-" in stem or "-dflash-" in stem or "-draft-" in stem:
        return True
    if "dfly" in stem or "-vision-" in stem or stem.startswith("vision-"):
        return True
    # EAGLE draft heads: eagle1/eagle2/eagle3-… (digit required so a
    # model actually named "Eagle" is not dropped)
    for m in re.finditer("eagle", stem):
        i = m.start()
        if i + 5 < len(stem) and stem[i + 5].isdigit():
            return True
    return False

def shard_key(fn):
    return re.sub(r"[-_.]?\d{4,}-of-\d{4,}", "", fn, flags=re.I)

def shard_info(fn):
    m = re.search(r"(\d{4,})-of-(\d{4,})", fn, re.I)
    if not m: return None
    i, t = int(m.group(1)), int(m.group(2))
    return (i, t) if 1 <= i <= t and t > 1 else None

def detect_quant(fn):
    stem = fn[:-5] if fn.lower().endswith(".gguf") else fn
    up = stem.upper()
    for q in KNOWN_QUANTS:
        for m in re.finditer(re.escape(q), up):
            b = m.start(); e = m.end()
            if (b == 0 or not up[b-1].isalnum()) and (e >= len(up) or not up[e].isalnum()):
                return q
    return "unknown"

def rank(q):
    # Mirror of quantization.rs quant_rank: _K_XL sits above its K base,
    # IQ quants map onto quality tiers.
    if q.endswith("_K_XL"):
        base = {"Q8": 80, "Q6": 70, "Q5": 60, "Q4": 50, "Q3": 35, "Q2": 20}.get(q[:2])
        return (base or 30) + 2
    if q.startswith(("TQ", "PQ")):
        d = q[2:3]
        return {"1": 15, "2": 20, "3": 30, "4": 45}.get(d, 20)
    if q.startswith("IQ4"): return 45
    if q.startswith("IQ3"): return 35
    if q.startswith("IQ2"): return 20
    if q.startswith("IQ1"): return 10
    if q.startswith("IQ"): return 30
    return {"BF16":90,"F32":90,"F16":90,"FP8":75,"Q8_0":80,"Q6_K":70,
            "MXFP4":65,"NVFP4":55,"Q5_K_M":60,"Q5_K_S":60,"Q5_K":60,
            "Q5_1":60,"Q5_0":60,"Q4_K_M":50,"Q4_K_S":50,"Q4_K":50,
            "Q4_1":50,"Q4_0":50,"Q3_K_L":35,"Q3_K_M":35,"Q3_K_S":35,
            "Q3_K":35,"Q2_K":20,"Q2_K_S":20}.get(q, 0)

def extract_quants(files, repo, rev):
    """files: list of {rfilename,size}. Returns (quants, mmproj, drafts)."""
    groups = {}
    mmproj = []
    drafts = []
    for f in files:
        fn = f["rfilename"]
        if not is_gguf(fn): continue
        url = f"{HF}/{repo}/resolve/{rev}/{urllib.parse.quote(fn)}"
        qf = {"filename": fn, "url": url, "size_bytes": f.get("size") or 0,
              "sha256": None, "format": "gguf",
              "is_shard": shard_info(fn) is not None, "is_mmproj": is_mmproj(fn),
              "is_draft": is_draft(fn)}
        if is_draft(fn):
            drafts.append(qf); continue
        if is_auxiliary(fn): continue
        if is_mmproj(fn):
            mmproj.append(qf); continue
        key = shard_key(fn).lower()
        name = detect_quant(fn)
        g = groups.setdefault(key, {"name": name, "files": []})
        g["files"].append(qf)
    quants = []
    for g in groups.values():
        g["files"].sort(key=lambda x: x["filename"])
        total = sum(x["size_bytes"] for x in g["files"])
        quants.append({"name": g["name"], "files": g["files"],
                       "recommended": False, "total_bytes": total})
    quants.sort(key=lambda q: -rank(q["name"]))
    # recommended: explicit sweet-spot order — Q4_K_M is the community
    # default; fall back to nearby efficient quants, never BF16/F16 first.
    PREF = ["Q4_K_M", "Q5_K_M", "Q6_K", "MXFP4", "Q5_K_S", "Q4_K_S", "Q8_0",
            "IQ4_XS", "IQ4_NL", "Q4_K", "Q5_K", "Q4_0", "Q4_1",
            "Q3_K_M", "Q3_K_S", "Q3_K_L", "Q3_K", "IQ3_M", "IQ3_S",
            "Q2_K", "Q2_K_S", "F16", "BF16"]
    rec = next((q for p in PREF for q in quants if q["name"] == p), None) \
          or next((q for q in quants if q["name"] != "unknown"), quants[0] if quants else None)
    if rec: rec["recommended"] = True
    return quants, mmproj, drafts

def first_paragraph(readme):
    # strip html comments + yaml front matter
    text = re.sub(r"<!--.*?-->", "", readme, flags=re.S)
    text = re.sub(r"^---.*?---", "", text, flags=re.S)
    for line in text.splitlines():
        line = line.strip().strip("#").strip()
        if not line or line.startswith("![") or line.startswith("<") or line.startswith("```"):
            continue
        if len(line) > 20:
            return line[:400]
    return ""

def name_params(repo_id):
    """(total_b, active_b|None) from explicit size tokens in the repo id."""
    s = repo_id.lower()
    m = re.search(r"(\d+(?:\.\d+)?)b-a(\d+(?:\.\d+)?)b", s)          # 30b-a3b
    if m: return float(m.group(1)), float(m.group(2))
    m = re.search(r"(?:^|[-_])e(\d+(?:\.\d+)?)b(?:[-_]|$)", s)      # e2b/e4b
    if m: return float(m.group(1)), None
    m = re.search(r"(?<![\d.])(\d+(?:\.\d+)?)([bm])(?![a-z0-9])", s) # 7b / 270m
    if m:
        v = float(m.group(1))
        return (v / 1000.0 if m.group(2) == "m" else v), None
    return None, None


def meta_from_readme(readme):
    """Extract params/context only from explicit statements — never guess."""
    params = None
    m = re.search(r"(\d+(?:\.\d+)?)\s*[x×]?\s*(\d+(?:\.\d+)?)?\s*B\b", readme)
    # look for patterns like "7B model", "32B parameters", "3.8B"
    m = re.search(r"(?<![\d.])(\d+(?:\.\d+)?)B\b(?!\s*params)", readme)
    if m:
        try: params = float(m.group(1))
        except: pass
    ctx = None
    m = re.search(r"(\d{2,3})\s*[kK]\s*(?:token\s*)?context|context[^\d]{0,20}(\d{2,3})\s*[kK]", readme)
    if m:
        ctx = int(m.group(1) or m.group(2)) * 1000
    return params, ctx

def arch_from(tags, repo_id, readme):
    blob = " ".join(tags).lower() + " " + repo_id.lower()
    for a in ["qwen3","qwen2.5","qwen","llama","gemma","mistral","mixtral","phi","deepseek",
              "phi3","phi4","command","aya","smollm","granite","internlm","yi","starcoder",
              "codestral","devstral","glm","chatglm","olmo","dbrx","falcon","stablelm","nemotron"]:
        if a in blob: return a
    m = re.search(r"architecture[:\s]+([A-Za-z0-9_.-]+)", readme[:3000], re.I)
    return m.group(1) if m else None

def categorize(repo_id, tags, pipeline, quants, mmproj, params, ctx):
    cats = set()
    blob = " ".join(tags).lower() + " " + repo_id.lower()
    if pipeline == "image-text-to-text" or "vision" in blob or mmproj:
        cats.add("vision")
    if re.search(r"cod|coder|deepseek-coder|starcoder|codestral|devstral|swe", blob):
        cats.add("coding")
    if re.search(r"r1|reason|think|qwq|o1|logic|math", blob):
        cats.add("reasoning")
    if re.search(r"embed", blob) or pipeline == "feature-extraction":
        cats.add("embeddings")
    if pipeline in ("text-to-image", "image-to-image", "text-to-video") or \
       re.search(r"stable-diffusion|\bsd\d|\bflux\b|diffusion|image-gen|qwen-image|imagen|dall|sdxl|playground|lumina|hidream|kandinsky|pixart", blob):
        cats.add("image-generation")
    if pipeline in ("text-to-speech",) or "tts" in blob:
        cats.add("tts")
    if pipeline in ("automatic-speech-recognition",) or re.search(r"\bstt\b|whisper|speech-to-text", blob):
        cats.add("stt")
    if "translation" in blob or pipeline == "translation":
        cats.add("translation")
    if re.search(r"classif|moderation|sentiment", blob):
        cats.add("classification")
    if re.search(r"rerank", blob):
        cats.add("reranking")
    if ctx and ctx >= 32768:
        cats.add("long-context")
    min_bytes = min((q["total_bytes"] for q in quants if q["total_bytes"] > 0), default=0)
    if (params and params <= 4) or (min_bytes and min_bytes < 4_000_000_000):
        cats.add("lightweight")
    # domain-specific
    if re.search(r"legal|medical|finance|law|finance|secu|cyber", blob):
        cats.add("specialized")
    if not cats:
        cats.add("generalist")
    if len(cats) == 1 and "generalist" not in cats:
        cats.add("generalist")
    return sorted(cats)

def license_of(tags, card):
    for t in tags:
        if t.startswith("license:"): return t.split(":",1)[1]
    if isinstance(card, dict):
        lic = card.get("license")
        if isinstance(lic, str): return lic
    return None

def collect_candidates():
    seen = {}
    def add(results, source):
        for m in results:
            mid = m.get("id","")
            if not mid or mid in seen: continue
            dl = m.get("downloads") or 0
            if dl < MIN_DOWNLOADS and source != "curated": continue
            seen[mid] = {"id": mid, "author": m.get("author") or mid.split("/")[0],
                         "downloads": dl, "likes": m.get("likes") or 0,
                         "lastModified": m.get("lastModified"),
                         "tags": m.get("tags") or [], "pipeline": m.get("pipeline_tag"),
                         "source": source}
    queries = [
        ("", "downloads", "generic-top"),
        ("", "likes", "most-liked"),
        ("", "trendingScore", "trending"),
        ("", "lastModified", "recent"),
        # tasks / use-cases
        ("coder", "downloads", "coding"), ("code", "downloads", "coding2"),
        ("reasoning", "downloads", "reasoning"), ("thinking", "downloads", "thinking"),
        ("vision", "downloads", "vision"), ("multimodal", "downloads", "multimodal"),
        ("image-text-to-text", "downloads", "vlm"),
        ("embed", "downloads", "embeddings"), ("rerank", "downloads", "reranking"),
        ("translation", "downloads", "translation"), ("math", "downloads", "math"),
        ("uncensored", "downloads", "uncensored"), ("abliterated", "downloads", "abliterated"),
        ("heretic", "downloads", "heretic"), ("dolphin", "downloads", "dolphin"),
        ("moe", "downloads", "moe"), ("small", "downloads", "small"),
        ("roleplay", "downloads", "roleplay"), ("creative", "downloads", "creative"),
        ("function", "downloads", "function-calling"), ("tool", "downloads", "tools"),
        ("instruct", "downloads", "instruct"), ("chat", "downloads", "chat"),
        # model families / architectures
        ("llama", "downloads", "llama"), ("qwen", "downloads", "qwen"),
        ("gemma", "downloads", "gemma"), ("mistral", "downloads", "mistral"),
        ("phi", "downloads", "phi"), ("deepseek", "downloads", "deepseek"),
        ("glm", "downloads", "glm"), ("kimi", "downloads", "kimi"),
        ("internvl", "downloads", "internvl"), ("smollm", "downloads", "smollm"),
        ("olmo", "downloads", "olmo"), ("falcon", "downloads", "falcon"),
        ("granite", "downloads", "granite"), ("nemotron", "downloads", "nemotron"),
        ("ministral", "downloads", "ministral"), ("devstral", "downloads", "devstral"),
        ("codestral", "downloads", "codestral"), ("starcoder", "downloads", "starcoder"),
        ("command", "downloads", "command"), ("aya", "downloads", "aya"),
        ("hermes", "downloads", "hermes"), ("openhermes", "downloads", "openhermes"),
        ("stablelm", "downloads", "stablelm"), ("yi-", "downloads", "yi"),
        ("exaone", "downloads", "exaone"), ("arctic", "downloads", "arctic"),
        ("titan", "downloads", "titan"), ("vicuna", "downloads", "vicuna"),
        ("guanaco", "downloads", "guanaco"), ("wizardlm", "downloads", "wizardlm"),
        ("openchat", "downloads", "openchat"), ("mythomax", "downloads", "mythomax"),
        ("euryale", "downloads", "euryale"), ("llama-3", "downloads", "llama3"),
        ("llama-4", "downloads", "llama4"), ("qwen2", "downloads", "qwen2"),
        ("qwen3", "downloads", "qwen3"), ("gemma-2", "downloads", "gemma2"),
        ("gemma-3", "downloads", "gemma3"), ("phi-3", "downloads", "phi3"),
        ("phi-4", "downloads", "phi4"), ("gpt-oss", "downloads", "gptoss"),
        ("mixtral", "downloads", "mixtral"), ("solar", "downloads", "solar"),
        ("dbrx", "downloads", "dbrx"), ("jamba", "downloads", "jamba"),
        ("rwkv", "downloads", "rwkv"), ("mamba", "downloads", "mamba"),
        # size buckets
        ("1b", "downloads", "1b"), ("3b", "downloads", "3b"),
        ("7b", "downloads", "7b"), ("8b", "downloads", "8b"),
        ("14b", "downloads", "14b"), ("32b", "downloads", "32b"),
        ("70b", "downloads", "70b"), ("120b", "downloads", "120b"),
        ("235b", "downloads", "235b"),
        # audio / speech / media
        ("whisper", "downloads", "whisper"), ("asr", "downloads", "asr"),
        ("tts", "downloads", "tts"), ("audio", "downloads", "audio"),
        ("parakeet", "downloads", "parakeet"), ("stable-audio", "downloads", "stableaudio"),
        # image / video generation
        ("flux", "downloads", "flux"), ("stable-diffusion", "downloads", "sd"),
        ("sdxl", "downloads", "sdxl"), ("diffusion", "downloads", "diffusion"),
        ("wan", "downloads", "wan-video"), ("hunyuan-video", "downloads", "hyvideo"),
        ("ltx", "downloads", "ltx-video"), ("cogvideox", "downloads", "cogvideo"),
        ("image", "downloads", "image-gen"), ("video", "downloads", "video-gen"),
        # quantizer orgs — highest GGUF yield
        ("author:bartowski", "downloads", "q-bartowski"),
        ("author:unsloth", "downloads", "q-unsloth"),
        ("author:mradermacher", "downloads", "q-mradermacher"),
        ("author:ggml-org", "downloads", "q-ggmlorg"),
        ("author:lmstudio-community", "downloads", "q-lmstudio"),
        ("author:TheBloke", "downloads", "q-thebloke"),
        ("author:MaziyarPanahi", "downloads", "q-maziyar"),
        ("author:huihui-ai", "downloads", "q-huihui"),
        ("author:DavidAU", "downloads", "q-davidau"),
        ("author:FailSpy", "downloads", "q-failspy"),
        ("author:cognitivecomputations", "downloads", "q-cognitive"),
        ("author:NousResearch", "downloads", "q-nous"),
        ("author:RedHatAI", "downloads", "q-redhat"),
        ("author:second-state", "downloads", "q-secondstate"),
        ("author:tensorblock", "downloads", "q-tensorblock"),
        ("author:QuantFactory", "downloads", "q-quantfactory"),
        ("author:HauhauCS", "downloads", "q-hauhaucs"),
        ("author:solidrust", "downloads", "q-solidrust"),
        ("author:JonDurbin", "downloads", "q-jondurbin"),
        ("author:armand0e", "downloads", "q-armand"),
        ("author:ZeroWw", "downloads", "q-zeroww"),
        ("author:Jackrong", "downloads", "q-jackrong"),
        ("author:Alethias", "downloads", "q-alethias"),
        ("author:ByteDance-Seed", "downloads", "q-bytedance"),
        ("author:moonshotai", "downloads", "q-moonshot"),
        ("author:zai-org", "downloads", "q-zai"),
        ("author:MiniMaxAI", "downloads", "q-minimax"),
        ("author:stepfun-ai", "downloads", "q-stepfun"),
        ("author:OpenGVLab", "downloads", "q-opengvlab"),
        ("author:stabilityai", "downloads", "q-stability"),
        ("author:black-forest-labs", "downloads", "q-bfl"),
        ("author:Comfy-Org", "downloads", "q-comfyorg"),
        ("author:city96", "downloads", "q-city96"),
        ("author:leejet", "downloads", "q-leejet"),
        ("author:deepbeepmeep", "downloads", "q-deepbeepmeep"),
        ("author:nvidia", "downloads", "q-nvidia"),
        ("author:ibm-granite", "downloads", "q-ibm"),
        ("author:01-ai", "downloads", "q-01ai"),
        ("author:THUDM", "downloads", "q-thudm"),
        ("author:bigcode", "downloads", "q-bigcode"),
        ("author:ServiceNow", "downloads", "q-servicenow"),
        ("author:CohereForAI", "downloads", "q-cohere"),
        ("author:aisingapore", "downloads", "q-aisingapore"),
        ("author:upstage", "downloads", "q-upstage"),
        ("author:neuralmagic", "downloads", "q-neuralmagic"),
        ("author:primeIntellect", "downloads", "q-primeintellect"),
    ]
    for q, sort, src in queries:
        if q.startswith("author:"):
            author = q.split(":", 1)[1]
            url = (f"/api/models?author={urllib.parse.quote(author)}&filter=gguf&limit={PER_QUERY}"
                   f"&sort={sort}&direction=-1&full=false&config=false")
        else:
            url = (f"/api/models?search={urllib.parse.quote(q)}&filter=gguf&limit={PER_QUERY}"
                   f"&sort={sort}&direction=-1&full=false&config=false")
        try:
            res = api(url)
            add(res, src)
            print(f"  query '{q or '(all)'}'/{sort}: {len(res)} (total {len(seen)})", flush=True)
        except Exception as e:
            print(f"  query '{q}' failed: {e}", flush=True)
        time.sleep(SLEEP)
    # curated flagship repos (bypass download floor)
    curated = [
        "Qwen/Qwen3-0.6B-GGUF","Qwen/Qwen3-1.7B-GGUF","Qwen/Qwen3-4B-GGUF","Qwen/Qwen3-8B-GGUF",
        "Qwen/Qwen3-14B-GGUF","Qwen/Qwen3-30B-A3B-GGUF","Qwen/Qwen3-32B-GGUF","Qwen/Qwen3-235B-A22B-GGUF",
        "Qwen/Qwen2.5-0.5B-Instruct-GGUF","Qwen/Qwen2.5-1.5B-Instruct-GGUF","Qwen/Qwen2.5-3B-Instruct-GGUF",
        "Qwen/Qwen2.5-7B-Instruct-GGUF","Qwen/Qwen2.5-14B-Instruct-GGUF","Qwen/Qwen2.5-32B-Instruct-GGUF",
        "Qwen/Qwen2.5-Coder-1.5B-Instruct-GGUF","Qwen/Qwen2.5-Coder-7B-Instruct-GGUF",
        "Qwen/Qwen2.5-Coder-14B-Instruct-GGUF","Qwen/Qwen2.5-Coder-32B-Instruct-GGUF",
        "Qwen/Qwen3-Coder-30B-A3B-Instruct-GGUF","Qwen/Qwen3-30B-A3B-Thinking-2507-GGUF",
        "Qwen/Qwen3-4B-Thinking-2507-GGUF","Qwen/Qwen3-VL-4B-Instruct-GGUF","Qwen/Qwen3-VL-8B-Instruct-GGUF",
        "Qwen/Qwen3-VL-30B-A3B-Instruct-GGUF","Qwen/Qwen3-VL-32B-Instruct-GGUF",
        "google/gemma-3-1b-it-GGUF","google/gemma-3-4b-it-GGUF","google/gemma-3-12b-it-GGUF",
        "google/gemma-3-27b-it-GGUF","ggml-org/gemma-3-1b-it-GGUF","ggml-org/gemma-3-4b-it-GGUF",
        "unsloth/gemma-3-12b-it-GGUF","unsloth/gemma-3-27b-it-GGUF",
        "ggml-org/Qwen3-0.6B-GGUF","ggml-org/Qwen3-1.7B-GGUF","ggml-org/Qwen3-4B-GGUF",
        "ggml-org/Qwen3-8B-GGUF","ggml-org/Qwen3-14B-GGUF","ggml-org/Qwen3-30B-A3B-GGUF",
        "ggml-org/Qwen3-32B-GGUF","ggml-org/Qwen2.5-7B-Instruct-GGUF",
        "lmstudio-community/Qwen3-8B-GGUF","lmstudio-community/Qwen3-14B-GGUF",
        "lmstudio-community/Qwen3-30B-A3B-GGUF","lmstudio-community/Qwen2.5-Coder-7B-Instruct-GGUF",
        "lmstudio-community/gemma-3-12b-it-GGUF","lmstudio-community/gemma-3-27b-it-GGUF",
        "microsoft/Phi-3.5-mini-instruct-GGUF","microsoft/Phi-4-mini-instruct-GGUF",
        "microsoft/Phi-4-GGUF","bartowski/Phi-4-mini-instruct-GGUF",
        "bartowski/Qwen2.5-Coder-32B-Instruct-GGUF","bartowski/Meta-Llama-3.1-8B-Instruct-GGUF",
        "bartowski/Meta-Llama-3.1-70B-Instruct-GGUF","bartowski/Mistral-Nemo-Instruct-2407-GGUF",
        "bartowski/mistralai_Mistral-Small-3.2-24B-Instruct-2506-GGUF",
        "bartowski/mistralai_Mistral-Small-3.1-24B-Instruct-2503-GGUF",
        "bartowski/mistralai_Ministral-3-14B-Instruct-2512-GGUF",
        "bartowski/mistralai_Ministral-3-8B-Instruct-2512-GGUF",
        "bartowski/mistralai_Ministral-3-3B-Instruct-2512-GGUF",
        "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF",
        "unsloth/gpt-oss-20b-GGUF","unsloth/gpt-oss-120b-GGUF",
        "unsloth/GLM-4.6-GGUF","unsloth/GLM-4.5-Air-GGUF","unsloth/Kimi-K2-Instruct-GGUF",
        "unsloth/DeepSeek-R1-Distill-Qwen-7B-GGUF","unsloth/DeepSeek-R1-Distill-Qwen-14B-GGUF",
        "unsloth/DeepSeek-R1-Distill-Llama-8B-GGUF","unsloth/DeepSeek-R1-Distill-Qwen-32B-GGUF",
        "unsloth/Qwen3-235B-A22B-Instruct-2507-GGUF",
        "deepseek-ai/DeepSeek-R1-Distill-Qwen-1.5B-GGUF","deepseek-ai/DeepSeek-R1-Distill-Qwen-7B-GGUF",
        "deepseek-ai/DeepSeek-R1-Distill-Qwen-14B-GGUF","deepseek-ai/DeepSeek-R1-Distill-Llama-8B-GGUF",
        "deepseek-ai/DeepSeek-R1-Distill-Llama-70B-GGUF",
        "mradermacher/SmolLM2-1.7B-Instruct-GGUF","mradermacher/SmolLM3-3B-GGUF",
        "mradermacher/Qwen3-30B-A3B-Thinking-2507-i1-GGUF",
        "TheBloke/Mistral-7B-Instruct-v0.2-GGUF","TheBloke/Llama-2-7B-Chat-GGUF",
        "TheBloke/dolphin-2.9.1-llama2-7b-GGUF","TheBloke/OpenHermes-2.5-Mistral-7B-GGUF",
        "MaziyarPanahi/calme-3.2-instruct-78b-GGUF","MaziyarPanahi/Llama-3-8B-Instruct-abliterated-GGUF",
        "MaziyarPanahi/Qwen2.5-Coder-32B-Instruct-abliterated-GGUF",
        "cognitivecomputations/dolphin-2.9.2-qwen2-72b-GGUF",
        "teknium/OpenHermes-2.5-Mistral-7B-GGUF","teknium/OpenHermes-2-Mistral-7B-GGUF",
        "NousResearch/Hermes-2-Pro-Mistral-7B-GGUF","NousResearch/Hermes-3-Llama-3.2-3B-GGUF",
        "tiiuae/falcon3-10b-instruct-GGUF","ibm-granite/granite-3.3-2b-instruct-GGUF",
        "ibm-granite/granite-3.3-8b-instruct-GGUF","Snowflake/snowflake-arctic-instruct-GGUF",
        "jondurbin/bagel-7b-mxfp8-GGUF","Qwen/Qwen2-VL-2B-Instruct-GGUF","Qwen/Qwen2-VL-7B-Instruct-GGUF",
        "Qwen/Qwen2.5-VL-3B-Instruct-GGUF","Qwen/Qwen2.5-VL-7B-Instruct-GGUF","Qwen/Qwen2.5-VL-32B-Instruct-GGUF",
        "ggml-org/Qwen2-VL-2B-Instruct-GGUF","ggml-org/Qwen2-VL-7B-Instruct-GGUF",
        "HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF","HuggingFaceTB/SmolLM3-3B-GGUF",
        "stabilityai/stablelm-zephyr-3b-GGUF","stabilityai/stablelm-2-1_6b-chat-GGUF",
        "01-ai/Yi-1.5-6B-Chat-GGUF","01-ai/Yi-1.5-9B-Chat-GGUF","01-ai/Yi-1.5-34B-Chat-GGUF",
        "microsoft/Phi-3-mini-4k-instruct-GGUF","microsoft/Phi-3-small-8k-instruct-GGUF",
        "microsoft/Phi-3.5-MoE-instruct-GGUF","microsoft/Phi-4-mini-reasoning-GGUF",
        "microsoft/Phi-4-reasoning-GGUF","microsoft/Phi-4-reasoning-plus-GGUF",
        "nvidia/Nemotron-Mini-4B-Instruct-GGUF","nvidia/Llama-3.1-Nemotron-70B-Instruct-GGUF",
        "cyankiwi/Mistral-7B-v0.3-AWQ-GGUF","solidrust/Mistral-7B-Instruct-v0.3-GGUF",
        "OpenGVLab/InternVL3-8B-GGUF","OpenGVLab/InternVL3-14B-GGUF","OpenGVLab/InternVL3-38B-GGUF",
        "OpenGVLab/InternVL2_5-8B-GGUF","OpenGVLab/InternVL2_5-26B-GGUF",
        "google/gemma-2-9b-it-GGUF","google/gemma-2-27b-it-GGUF",
        "google/gemma-3n-E2B-it-GGUF","google/gemma-3n-E4B-it-GGUF",
        "mistralai/Mistral-Nemo-Instruct-2407-GGUF","mistralai/Mistral-7B-Instruct-v0.3-GGUF",
        "mistralai/Mixtral-8x7B-Instruct-v0.1-GGUF","mistralai/Mixtral-8x22B-Instruct-v0.1-GGUF",
        "mistralai/Devstral-Small-2505-GGUF","mistralai/Devstral-Small-2507-GGUF",
        "CohereForAI/aya-expanse-8b-GGUF","CohereForAI/aya-expanse-32b-GGUF",
        "CohereForAI/c4ai-command-r7b-12-2024-GGUF",
        "argilla/dpo-mix-7k-GGUF","HuggingFaceH4/zephyr-7b-beta-GGUF",
        "distilabel/orca-agentinstruct-1M-v1-GGUF",
        "Gryphe/MythoMax-L2-13b-GGUF","Gryphe/MythoMax-L2-13b-GGUF",
        "aaditya/Llama3-OpenBioLLM-70B-GGUF","aaditya/Llama3-OpenBioLLM-8B-GGUF",
        "FinancialSupport/SEC-LLM-7B-GGUF","mrm8488/NeoScript-12B-GGUF",
        "MarinaraSpaghetti/NemoMix-Unleashed-12B-GGUF",
        "FailSpy/Meta-Llama-3-8B-Instruct-abliterated-v3-GGUF",
        "FailSpy/Qwen2.5-7B-Instruct-abliterated-v3-GGUF",
        "FailSpy/Mistral-Nemo-Instruct-2407-abliterated-GGUF",
        "DavidAU/Qwen3-30B-A3B-TURBO-Fable-Cold-Fusion-735-882-Heretic-Uncensored-NEO-CODER-MAX-MTP-GGUF",
        "DavidAU/Qwen3.5-9B-The-Defiant-Fable-Uncensored-Heretic-NEO-IMATRIX-MAX-MTP-GGUF",
        "DavidAU/Qwen3.5-35B-A3B-Uncensored-HauhauCS-Aggressive-Q8_K_P-PURE-GUARD-GGUF",
        "DavidAU/Llama-3.1-8B-Lexi-Uncensored-V2-GGUF",
        "huihui-ai/Huihui-Qwen3-8B-abliterated-GGUF","huihui-ai/Huihui-Qwen3-14B-abliterated-GGUF",
        "huihui-ai/Huihui-Qwen3-30B-A3B-abliterated-GGUF","huihui-ai/Huihui-Qwen3-32B-abliterated-GGUF",
        "hf.co/bartowski","hf.co/unsloth",
    ]
    # curated flagships first — they are hand-picked, so process before
    # the noisy search-result tail
    curated_ids = []
    for rid in curated:
        if "/" not in rid: continue
        curated_ids.append(rid)
        if rid not in seen:
            seen[rid] = {"id": rid, "author": rid.split("/")[0], "downloads": 0,
                         "likes": 0, "lastModified": None, "tags": [], "pipeline": None,
                         "source": "curated"}
        else:
            seen[rid]["source"] = "curated+" + seen[rid]["source"]
    ordered = [seen[r] for r in curated_ids] + [v for k, v in seen.items() if k not in curated_ids]
    return ordered

def slugify(repo_id):
    return repo_id.replace("/", "__")

def build():
    cands = collect_candidates()
    print(f"{len(cands)} candidate repos")
    (OUT / "models").mkdir(parents=True, exist_ok=True)
    index = {"version": os.environ.get("CATALOG_VERSION", "2.0.0"), "released_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
             "description": "Official Auralyne model catalog — curated GGUF models from Hugging Face.",
             "models": []}
    built, skipped = 0, 0
    for i, c in enumerate(cands):
        rid = c["id"]
        # Non-curated entries must clear a popularity bar — keeps the
        # official catalog selective instead of a firehose of tiny repos.
        if "curated" not in c["source"] and (c.get("downloads") or 0) < MIN_DOWNLOADS_KEEP:
            skipped += 1; continue
        try:
            detail = api(f"/api/models/{rid}?blobs=true&full=true")
        except Exception as e:
            print(f"  [{i}] {rid}: detail failed {e}"); skipped += 1; time.sleep(SLEEP); continue
        if detail.get("private") or detail.get("gated") not in (None, False):
            print(f"  [{i}] {rid}: gated/private — skipped"); skipped += 1; time.sleep(SLEEP); continue
        rev = detail.get("sha") or "main"
        sibs = detail.get("siblings") or []
        files = [{"rfilename": s["rfilename"], "size": s.get("size") or (s.get("lfs") or {}).get("size") or 0}
                 for s in sibs]
        gguf_files = [f for f in files if is_gguf(f["rfilename"])]
        if not gguf_files:
            skipped += 1; time.sleep(SLEEP); continue
        quants, mmproj, drafts = extract_quants(files, rid, rev)
        if not quants:
            skipped += 1; time.sleep(SLEEP); continue
        tags = detail.get("tags") or c["tags"]
        card = detail.get("cardData") or {}
        readme = raw_text(rid, rev) if built < MAX_MODELS else ""
        desc = first_paragraph(readme) or (card.get("description") if isinstance(card, dict) else "") or ""
        params, ctx = meta_from_readme(readme) if readme else (None, None)
        # Params: repo NAME first (explicit size token is the strongest
        # signal), then README. The old order grabbed the first "XB"
        # in a README — often a family-table number, not this model's.
        np_, na_ = name_params(rid)
        if np_ is not None:
            params = np_
        if na_ is not None:
            active_hint = na_
        else:
            active_hint = None
        if params is None:
            m = re.search(r"(?<![\d.])(\d+(?:\.\d+)?)b(?![a-z0-9])", rid.lower())
            if m:
                try: params = float(m.group(1))
                except Exception: pass
        # is_new: lastModified within the last 90 days.
        is_new = False
        lm = c.get("lastModified") or detail.get("lastModified")
        if lm:
            try:
                from datetime import datetime, timezone
                dt = datetime.fromisoformat(lm.replace("Z", "+00:00"))
                is_new = (datetime.now(timezone.utc) - dt).days < 90
            except Exception:
                pass
        # enrich downloads/likes from detail
        dl = detail.get("downloads", c["downloads"]) or 0
        likes = detail.get("likes", c["likes"]) or 0
        cats = categorize(rid, tags, detail.get("pipeline_tag") or c["pipeline"], quants, mmproj, params, ctx)
        arch = arch_from(tags, rid, readme or "")
        name = rid.split("/")[-1]
        rec_quant = next((q["name"] for q in quants if q["recommended"]), quants[0]["name"])
        min_q = min((q["total_bytes"] for q in quants if q["total_bytes"]), default=0)
        max_q = max((q["total_bytes"] for q in quants if q["total_bytes"]), default=0)
        comp = companion_bytes(mmproj, drafts)
        # MoE active params — name_params already covers -Nb-NaB; keep
        # the legacy regex as a fallback for odd namings.
        active_b = active_hint
        if active_b is None:
            m_moe = re.search(r"-(\d+(?:\.\d+)?)b-a(\d+(?:\.\d+)?)b", rid.lower())
            if m_moe:
                active_b = float(m_moe.group(2))
        entry = {
            "id": slugify(rid).lower(),
            "name": name,
            "publisher": c["author"],
            "description": desc,
            "repo_id": rid,
            "categories": cats,
            "tags": [t for t in tags if not t.startswith(("license:", "region:"))][:12],
            "architecture": arch,
            "is_moe": bool(active_b) or bool(re.search(r"moe|a3b|a22b|-moe", rid.lower())),
            "total_params_b": params,
            "active_params_b": active_b,
            "context_length": ctx,
            "modalities": (["text", "image"] if any(c2 == "vision" for c2 in cats) else ["text"]),
            "capabilities": (["vision"] if "vision" in cats else []) + (["tools"] if "gguf" in tags else []),
            "quantizations": quants,
            "recommended_quant": rec_quant,
            "license": license_of(tags, card),
            "website": f"https://huggingface.co/{rid}",
            "documentation": None,
            "benchmarks": [],
            "priority": min(100, int(likes / 20) + (50 if dl > 1_000_000 else 0)),
            "is_new": is_new,
            "downloads": dl,
            "likes": likes,
            "last_modified": lm,
            "hardware_min_ram_gb": max(4, int((min_q + comp) / 1e9) + 2) if min_q else None,
            "hardware_rec_vram_gb": max(4, int((min_q + comp) / 1e9) + 4) if min_q else None,
            "companion_bytes": comp or None,
            "notes": f"HF: {dl:,} downloads, {likes} likes" + (" · curated" if "curated" in c["source"] else ""),
        }
        # strip mmproj files into quant files flagged (kept inside quants already excluded)
        fn = f"models/{entry['id']}.json"
        (OUT / fn).write_text(json.dumps(entry, indent=2, ensure_ascii=False), encoding="utf-8")
        index["models"].append(fn)
        built += 1
        if built % 10 == 0:
            print(f"  built {built}/{len(cands)} ({rid})", flush=True)
        if built >= MAX_MODELS: break
        time.sleep(SLEEP)
    (OUT / "catalog-index.json").write_text(json.dumps(index, indent=2), encoding="utf-8")
    print(f"DONE: {built} models, {skipped} skipped -> {OUT}")

if __name__ == "__main__":
    build()
