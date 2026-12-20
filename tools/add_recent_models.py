#!/usr/bin/env python3
"""Add hand-picked recent HF GGUF repos to the catalog.

Reuses build_catalog.py's extraction helpers and
split_catalog_families.py's family/brand logic so new entries land
in the right folder with the same schema as a full rebuild.

Usage:  py -3 tools/add_recent_models.py
"""
import json
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_catalog as bc
import split_catalog_families as scf

ROOT = Path(__file__).resolve().parent.parent
CAT = ROOT / "catalog"
INDEX = CAT / "catalog-index.json"
MEDIA_FAM = CAT / "media" / "families"

# Curated repos: new model releases from the last ~month (checked
# 2026-12-18 against the live HF API). Official publishers first.
REPOS = [
    # DeepSeek V4.1 Flash (Dec 2026 refresh)
    "unsloth/DeepSeek-V4.1-Flash-1214-GGUF",
    "ggml-org/DeepSeek-V4.1-Flash-1214-GGUF",
    # NemoChonk family (new MoE previews)
    "unsloth/NemoChonk-Nano-95B-A7B-Preview-GGUF",
    "ggml-org/NemoChonk-Nano-95B-A7B-Preview-GGUF",
    "ggml-org/NemoChonk-Flash-422B-A24B-Preview-GGUF",
    # Official llama.cpp GGUF of Qwen4-35B-A3B (catalog had unsloth only)
    "ggml-org/Qwen4-35B-A3B-GGUF",
    # MiniCPM5 / MiniCPM-V refresh
    "openbmb/MiniCPM5-15B-A2.5B-GGUF",
    "openbmb/MiniCPM5-2B-GGUF",
    "openbmb/MiniCPM-V-4.6-gguf",
    # NVIDIA Nemotron 3.5 additions
    "nvidia/NVIDIA-Nemotron-3.5-Bolt-E2B-2GB",
    # Tencent
    "tencent/Hy-MT3-30B-A3B-GGUF",
    "tencent/WeMM-Embedding-Omni-35B-A3B-GGUF",
    "tencent/WeMM-Embedding-Omni-9B-GGUF",
    # Kandinsky image super-resolution
    "kandinskylab/Kandinsky-ImageSR-2.0-GGUF",
    # Gradium Phonon TTS family
    "gradium/phonon-31m-en",
    "gradium/phonon-40m-multilingual",
    "gradium/phonon-40m-ar",
    "gradium/phonon-13.3m-en",
    "gradium/phonon-4.5m-en-9voices",
    # audio.cpp music generation
    "audio-cpp/ACE-Music-V1-Flash-GGUF",
    # MedGemma 2 (Google medical, unsloth quants)
    "unsloth/medgemma-2-E4B-it-GGUF",
    "unsloth/medgemma-2-26B-A4B-it-GGUF",
    # Misc new releases
    "unsloth/flint-v1.1-GGUF",
    "unsloth/Inkling-2-Small-GGUF",
    "ggml-org/Realtime1-Mini-Thinker-GGUF",
    "ggml-org/Clef-2-GGUF",
    "ggml-org/Reverb-TTS-GGUF",
    "ggml-org/embeddinggemma-biomed-GGUF",
    "LoyalAI/Underdog-27B-1.1",
    "LoyalAI/Underdog-Saluki-27B-1.0",
    "bartowski/ManniX-ITA_Qwen4-27B-A3B-Coder-GGUF",
    "Zyphra/ZAC-1",
    # Muse Glimmer 1.5 30B (Meta, Dec 2026 refresh — catalog has 1.0 only)
    "meta-models/Muse-Glimmer-1.5-30B-GGUF",
    "unsloth/Muse-Glimmer-1.5-30B-GGUF",
    "ggml-org/Muse-Glimmer-1.5-30B-GGUF",
    "bartowski/Muse-Glimmer-1.5-30B-GGUF",
    # New Mistral releases: Magistral Small 1.2 (reasoning) + Devstral 2
    # 123B + Mistral Small 4 official/community quants
    "mistralai/Magistral-Small-2509-GGUF",
    "unsloth/Magistral-Small-2509-GGUF",
    "bartowski/mistralai_Magistral-Small-2509-GGUF",
    "lmstudio-community/Magistral-Small-2509-GGUF",
    "bartowski/mistralai_Devstral-2-123B-Instruct-2512-GGUF",
    "ggml-org/Devstral-2-123B-Instruct-2512-GGUF",
    "bartowski/mistralai_Mistral-Small-4-119B-2603-GGUF",
]


def build_entry(rid):
    """Same logic as build_catalog.build() for a single repo."""
    author = rid.split("/")[0]
    c = {"id": rid, "author": author, "source": ["curated"],
         "downloads": 0, "likes": 0, "tags": []}
    detail = bc.api(f"/api/models/{rid}?blobs=true&full=true")
    if detail.get("private") or detail.get("gated") not in (None, False):
        return None, "gated/private"
    rev = detail.get("sha") or "main"
    sibs = detail.get("siblings") or []
    files = [{"rfilename": s["rfilename"],
              "size": s.get("size") or (s.get("lfs") or {}).get("size") or 0}
             for s in sibs]
    if not [f for f in files if bc.is_gguf(f["rfilename"])]:
        return None, "no gguf"
    quants, mmproj, drafts = bc.extract_quants(files, rid, rev)
    if not quants:
        return None, "no quants"
    tags = detail.get("tags") or []
    card = detail.get("cardData") or {}
    readme = bc.raw_text(rid, rev)
    desc = bc.first_paragraph(readme) or \
        (card.get("description") if isinstance(card, dict) else "") or ""
    params, ctx = bc.meta_from_readme(readme) if readme else (None, None)
    np_, na_ = bc.name_params(rid)
    if np_ is not None:
        params = np_
    active_hint = na_
    if params is None:
        m = re.search(r"(?<![\d.])(\d+(?:\.\d+)?)b(?![a-z0-9])", rid.lower())
        if m:
            try:
                params = float(m.group(1))
            except Exception:
                pass
    lm = detail.get("lastModified")
    is_new = False
    if lm:
        try:
            from datetime import datetime, timezone
            dt = datetime.fromisoformat(lm.replace("Z", "+00:00"))
            is_new = (datetime.now(timezone.utc) - dt).days < 90
        except Exception:
            pass
    dl = detail.get("downloads") or 0
    likes = detail.get("likes") or 0
    cats = bc.categorize(rid, tags, detail.get("pipeline_tag"), quants,
                         mmproj, params, ctx)
    arch = bc.arch_from(tags, rid, readme or "")
    name = rid.split("/")[-1]
    rec_quant = next((q["name"] for q in quants if q["recommended"]),
                     quants[0]["name"])
    min_q = min((q["total_bytes"] for q in quants if q["total_bytes"]),
                default=0)
    max_q = max((q["total_bytes"] for q in quants if q["total_bytes"]),
                default=0)
    comp = bc.companion_bytes(mmproj, drafts)
    active_b = active_hint
    if active_b is None:
        m_moe = re.search(r"-(\d+(?:\.\d+)?)b-a(\d+(?:\.\d+)?)b", rid.lower())
        if m_moe:
            active_b = float(m_moe.group(2))
    entry = {
        "id": bc.slugify(rid).lower(),
        "name": name,
        "publisher": author,
        "description": desc,
        "repo_id": rid,
        "categories": cats,
        "tags": [t for t in tags
                 if not t.startswith(("license:", "region:"))][:12],
        "architecture": arch,
        "is_moe": bool(active_b) or bool(
            re.search(r"moe|a3b|a22b|-moe", rid.lower())),
        "total_params_b": params,
        "active_params_b": active_b,
        "context_length": ctx,
        "modalities": (["text", "image"] if any(c2 == "vision" for c2 in cats)
                       else ["text"]),
        "capabilities": (["vision"] if "vision" in cats else [])
        + (["tools"] if "gguf" in tags else []),
        "quantizations": quants,
        "recommended_quant": rec_quant,
        "license": bc.license_of(tags, card),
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
        "notes": f"HF: {dl:,} downloads, {likes} likes · curated",
    }
    return entry, None


def main():
    index = json.loads(INDEX.read_text(encoding="utf-8"))
    existing = set(index.get("models", []))
    added, skipped = [], []
    for i, rid in enumerate(REPOS):
        try:
            entry, why = build_entry(rid)
        except Exception as e:
            print(f"[{i}] {rid}: ERROR {e}")
            skipped.append((rid, str(e)))
            time.sleep(bc.SLEEP)
            continue
        if entry is None:
            print(f"[{i}] {rid}: skipped ({why})")
            skipped.append((rid, why))
            time.sleep(bc.SLEEP)
            continue
        fam = scf.model_family(entry)
        slug = scf.brand_slug(entry)
        rel = f"models/{fam}/{entry['id']}.json"
        if rel in existing:
            print(f"[{i}] {rid}: already in catalog ({rel})")
            continue
        dst = CAT / "models" / fam / f"{entry['id']}.json"
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(json.dumps(entry, indent=2, ensure_ascii=False),
                       encoding="utf-8")
        index["models"].append(rel)
        existing.add(rel)
        if slug:
            for ext in ("png", "webp", "svg", "jpg", "jpeg"):
                if (MEDIA_FAM / f"{slug}.{ext}").exists():
                    break
            else:
                svg = MEDIA_FAM / f"{slug}.svg"
                svg.write_text(scf.svg_for(slug), encoding="utf-8")
                mrel = f"media/families/{slug}.svg"
                if mrel not in index.get("media", []):
                    index.setdefault("media", []).append(mrel)
                    index["media"].sort()
        added.append((rid, fam, entry["id"], slug,
                      entry["categories"], entry["total_params_b"]))
        print(f"[{i}] {rid} -> {rel} fam={fam} slug={slug} "
              f"cats={entry['categories']} params={entry['total_params_b']}")
        time.sleep(bc.SLEEP)

    index["models"].sort()
    index["model_count"] = len(index["models"])
    index["version"] = "2.3.0"
    index["released_at"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    INDEX.write_text(json.dumps(index, indent=2, ensure_ascii=False) + "\n",
                     encoding="utf-8")
    print(f"\nDONE: +{len(added)} models -> total {index['model_count']}, "
          f"{len(skipped)} skipped")
    for rid, why in skipped:
        print(f"  skip {rid}: {why}")


if __name__ == "__main__":
    main()
