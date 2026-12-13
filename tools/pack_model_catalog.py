#!/usr/bin/env python3
"""Pack catalog-release/ into the single `model-catalog.zip` release asset.

The zip mirrors the catalog-release/ tree at its root:

    catalog-index.json     index (models[], categories, media[])
    categories.json        category metadata
    media/**               logos/covers
    models/<cat>/*.json    per-model descriptors (998 files)

The app downloads this ONE asset per catalog release — no raw repo
reads, no per-model fetches.

Usage:
    python tools/pack_model_catalog.py [catalog-release] [out.zip]
"""
import sys
import zipfile
from pathlib import Path

SRC = Path(sys.argv[1] if len(sys.argv) > 1 else "catalog-release")
OUT = Path(sys.argv[2] if len(sys.argv) > 2 else "release-content/models/model-catalog.zip")

files = sorted(p for p in SRC.rglob("*") if p.is_file())
if not files:
    sys.exit(f"no files under {SRC}")

OUT.parent.mkdir(parents=True, exist_ok=True)
if OUT.exists():
    OUT.unlink()
with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for p in files:
        zf.write(p, p.relative_to(SRC).as_posix())

print(f"{len(files)} files -> {OUT} ({OUT.stat().st_size / 1e6:.1f} MB)")
