#!/usr/bin/env python3
"""Inject a built catalog-release/ into the app's local catalog cache.

The Rust CatalogManager serves cache > fallback. Its cache lives at
%APPDATA%/auralyne/marketplace/catalog and stores *normalized*
MarketplaceModel JSON (not CatalogModelEntry). This script converts
each catalog-release/models/*.json into that shape and writes
meta.json with source="remote" so load_cached() accepts it.

Usage: python tools/catalog_to_cache.py [catalog-release-dir]
"""
import json, os, sys, time
from pathlib import Path

SRC = Path(sys.argv[1] if len(sys.argv) > 1 else "catalog-release")
CACHE = Path(os.environ.get("APPDATA", "")) / "auralyne" / "marketplace" / "catalog"
if not str(CACHE).endswith("catalog") or "auralyne" not in str(CACHE):
    raise SystemExit(f"Refusing suspicious cache path: {CACHE}")


def sanitize(s):
    return "".join(c if c.isascii() and (c.isalnum() or c in "-_") else "_" for c in s)


def convert(e):
    quants = []
    for q in e.get("quantizations") or []:
        files = [{
            "filename": f.get("filename", ""),
            "url": f.get("url", ""),
            "size_bytes": f.get("size_bytes") or 0,
            "revision": f.get("revision") or "main",
            "sha256": f.get("sha256"),
            "is_shard": bool(f.get("is_shard")),
            "is_mmproj": bool(f.get("is_mmproj")),
        } for f in q.get("files") or []]
        quants.append({
            "name": q.get("name", "unknown"),
            "total_bytes": q.get("total_bytes") or sum(f["size_bytes"] for f in files),
            "files": files,
            "recommended": bool(q.get("recommended")),
            "sha256": next((f["sha256"] for f in files if f.get("sha256")), None),
            "compatibility": None,
        })
    modalities = e.get("modalities") or []
    capabilities = e.get("capabilities") or []
    vision = any(m in ("vision", "image") for m in modalities) or any("vision" in c for c in capabilities)
    extra = {
        "is_moe": bool(e.get("is_moe")),
        "modalities": modalities,
        "capabilities": capabilities,
        "priority": e.get("priority") or 0,
        "hardware_min_ram_gb": e.get("hardware_min_ram_gb"),
        "hardware_rec_vram_gb": e.get("hardware_rec_vram_gb"),
        "notes": e.get("notes"),
    }
    return {
        "id": f"catalog:{e['id']}",
        "source": "catalog",
        "name": e.get("name", ""),
        "publisher": e.get("publisher", ""),
        "description": e.get("description", ""),
        "repo_id": e.get("repo_id"),
        "categories": e.get("categories") or [],
        "architecture": e.get("architecture"),
        "total_params_b": e.get("total_params_b"),
        "active_params_b": e.get("active_params_b"),
        "context_length": e.get("context_length"),
        "quantizations": quants,
        "recommended_quant": e.get("recommended_quant"),
        "vision": vision,
        "tool_calling": True if any("tool" in c for c in capabilities) else None,
        "license": e.get("license"),
        "downloads": e.get("downloads"),
        "likes": e.get("likes"),
        "last_modified": e.get("last_modified"),
        "tags": e.get("tags") or [],
        "recommended": (e.get("priority") or 0) > 0,
        "is_new": bool(e.get("is_new")),
        "website": e.get("website"),
        "documentation": e.get("documentation"),
        "benchmarks": [{
            "name": b.get("name", ""), "value": b.get("value", 0),
            "unit": b.get("unit", ""), "source": b.get("source", ""),
            "hardware": b.get("hardware"),
        } for b in e.get("benchmarks") or []],
        "extra": extra,
        "installed_file": None,
    }


def main():
    files = sorted((SRC / "models").glob("*.json"))
    if not files:
        raise SystemExit(f"No model files in {SRC}/models")
    staging = CACHE.parent / ".catalog-staging"
    if staging.exists():
        import shutil; shutil.rmtree(staging)
    (staging / "models").mkdir(parents=True)

    count = 0
    for f in files:
        try:
            e = json.loads(f.read_text(encoding="utf-8"))
            m = convert(e)
            out = staging / "models" / f"{sanitize(m['id'])}.json"
            out.write_text(json.dumps(m, indent=2, ensure_ascii=False), encoding="utf-8")
            count += 1
        except Exception as ex:
            print(f"skip {f.name}: {ex}")

    idx = SRC / "catalog-index.json"
    version = "unknown"
    if idx.exists():
        try:
            version = json.loads(idx.read_text(encoding="utf-8")).get("version", "unknown")
        except Exception:
            pass
    meta = {
        "version": version,
        "synced_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "source": "remote",
        "model_count": count,
    }
    (staging / "meta.json").write_text(json.dumps(meta, indent=2), encoding="utf-8")
    if idx.exists():
        (staging / "catalog-index.json").write_bytes(idx.read_bytes())

    # Atomic-ish swap
    backup = CACHE.parent / ".catalog-backup"
    if backup.exists():
        import shutil; shutil.rmtree(backup)
    if CACHE.exists():
        CACHE.rename(backup)
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    staging.rename(CACHE)
    if backup.exists():
        import shutil; shutil.rmtree(backup)
    print(f"Injected {count} models (v{version}) -> {CACHE}")


if __name__ == "__main__":
    main()
