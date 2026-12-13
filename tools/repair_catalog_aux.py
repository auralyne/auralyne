#!/usr/bin/env python3
"""Repair catalog-release/models/*.json entries corrupted by auxiliary
GGUF files (MTP/EAGLE/draft heads, vision towers) that were grouped
as standalone quantizations, plus impossible size-vs-params quants.

For every model file:
  - drop files matching auxiliary filename patterns
  - drop quants left with zero files
  - merge quants sharing the same name (keep the largest total_bytes)
  - re-detect "unknown" quant names from filenames (e.g. MXFP4)
  - drop quants impossibly small for total_params_b (~0.1 B/param),
    only when at least one large-enough quant survives
  - recompute total_bytes from remaining files
  - recompute `recommended` flag + top-level recommended_quant

Usage: python tools/repair_catalog_aux.py [catalog-release-dir]
"""
import json, re, sys
from pathlib import Path

SRC = Path(sys.argv[1] if len(sys.argv) > 1 else "catalog-release")
MODELS = SRC / "models"
if not MODELS.is_dir():
    raise SystemExit(f"No models dir at {MODELS}")

KNOWN_QUANTS = [
    "IQ4_XS","IQ4_NL","IQ3_S","IQ3_M","IQ2_XXS","IQ2_XS","IQ2_S","IQ1_S","IQ1_M",
    "Q2_K_S","Q2_K","Q3_K_S","Q3_K_M","Q3_K_L","Q3_K",
    "Q4_0","Q4_1","Q4_K_S","Q4_K_M","Q4_K",
    "Q5_0","Q5_1","Q5_K_S","Q5_K_M","Q5_K",
    "Q6_K","Q8_0","MXFP4","F16","BF16","F32",
]

# Same preference order as build_catalog.py extract_quants()
PREF = ["Q4_K_M", "Q5_K_M", "Q6_K", "MXFP4", "Q5_K_S", "Q4_K_S", "Q8_0",
        "IQ4_XS", "IQ4_NL", "Q4_K", "Q5_K", "Q4_0", "Q4_1",
        "Q3_K_M", "Q3_K_S", "Q3_K_L", "Q3_K", "IQ3_M", "IQ3_S",
        "Q2_K", "Q2_K_S", "F16", "BF16"]


def is_aux(fn):
    stem = fn.rsplit("/", 1)[-1].lower()
    if stem.startswith(("dflash-", "dspark-", "draft-", "mtp-")):
        return True
    # Same tokens mid-name (NOT "mtp" — main models may carry -MTP-)
    if "-dspark-" in stem or "-dflash-" in stem or "-draft-" in stem:
        return True
    if "dfly" in stem or "-vision-" in stem or stem.startswith("vision-"):
        return True
    for m in re.finditer("eagle", stem):
        i = m.start()
        if i + 5 < len(stem) and stem[i + 5].isdigit():
            return True
    return False


def is_draft_repo(e):
    """Repo named like a draft artifact AND all its 'quants' are far
    too small for the declared params — i.e. it ships only draft
    weights, not a chat model."""
    rid = ((e.get("repo_id") or "") + " " + (e.get("id") or "")).lower()
    if "dflash" not in rid and "dspark" not in rid:
        return False
    p = e.get("total_params_b")
    quants = e.get("quantizations") or []
    if not p or not quants:
        return False
    max_b = max(q.get("total_bytes") or 0 for q in quants)
    return max_b < p * 0.4e9


# Conservative lower bound of bytes-per-param for each quant family.
# A "Q8_0" file at 0.1 B/param is a draft head, not Q8_0 weights.
MIN_BPP = [
    ("IQ1", 0.10), ("IQ2", 0.14), ("IQ3", 0.20), ("IQ4", 0.28),
    ("Q2", 0.16), ("Q3", 0.26), ("Q4", 0.33), ("Q5", 0.42),
    ("Q6", 0.55), ("Q8", 0.70), ("MXFP4", 0.55),
    ("F16", 1.5), ("BF16", 1.5), ("F32", 3.0),
]

def min_bpp(name):
    n = (name or "").upper()
    for prefix, bpp in MIN_BPP:
        if n.startswith(prefix):
            return bpp
    return 0.08  # unknown quants: only the generic floor


def detect_quant(fn):
    stem = fn[:-5] if fn.lower().endswith(".gguf") else fn
    up = stem.upper()
    for q in KNOWN_QUANTS:
        for m in re.finditer(re.escape(q), up):
            b = m.start(); e = m.end()
            if (b == 0 or not up[b - 1].isalnum()) and (e >= len(up) or not up[e].isalnum()):
                return q
    return "unknown"


def name_params(e):
    """Params from the repo/name — far more reliable than first 'XB'
    match in a README (which grabs family-table numbers)."""
    s = ((e.get("repo_id") or "") + " " + (e.get("name") or "")).lower()
    # MoE total-active: -30b-a3b / 26b-a4b
    m = re.search(r"(\d+(?:\.\d+)?)b-a(\d+(?:\.\d+)?)b", s)
    if m:
        return float(m.group(1)), float(m.group(2))
    # Gemma-style effective size: e2b / e4b
    m = re.search(r"(?:^|[-_])e(\d+(?:\.\d+)?)b(?:[-_]|$)", s)
    if m:
        return float(m.group(1)), None
    # Explicit size token: 7b / 1.5b / 270m / 100m
    m = re.search(r"(?<![\d.])(\d+(?:\.\d+)?)([bm])(?![a-z0-9])", s)
    if m:
        v = float(m.group(1))
        return (v / 1000.0 if m.group(2) == "m" else v), None
    return None, None


def pick_recommended(quants):
    for p in PREF:
        for q in quants:
            if q["name"] == p:
                return q
    for q in quants:
        if q["name"] != "unknown":
            return q
    return quants[0] if quants else None


def repair(e):
    changed = False

    # Whole-repo draft artifact → no installable quant at all.
    if is_draft_repo(e) and e.get("quantizations"):
        e["quantizations"] = []
        e["recommended_quant"] = None
        return True

    # Re-derive params from the repo name when it carries an explicit
    # size — fixes readme-first-match errors (270m shown as 4B…).
    np_, na = name_params(e)
    if np_ is not None and e.get("total_params_b") != np_:
        e["total_params_b"] = np_
        changed = True
    if na is not None and e.get("active_params_b") != na:
        e["active_params_b"] = na
        changed = True

    params_b = e.get("total_params_b")
    min_bytes = int(params_b * 0.1e9) if params_b else 0

    quants = e.get("quantizations") or []
    out = []
    for q in quants:
        files = [f for f in (q.get("files") or []) if not is_aux(f.get("filename", ""))]
        if len(files) != len(q.get("files") or []):
            changed = True
        if not files:
            changed = True
            continue
        total = sum(f.get("size_bytes") or 0 for f in files)
        nq = dict(q)
        nq["files"] = files
        nq["total_bytes"] = total
        # Re-detect name when unknown (e.g. MXFP4 was not recognized)
        if nq.get("name") in (None, "", "unknown") and files:
            det = detect_quant(files[0].get("filename", ""))
            if det != "unknown":
                nq["name"] = det
                changed = True
        out.append(nq)

    # Merge same-name quants: keep the largest (real weights, not stubs)
    merged, order = {}, []
    for q in out:
        n = q["name"]
        if n not in merged:
            merged[n] = q
            order.append(n)
        else:
            changed = True
            if q["total_bytes"] > merged[n]["total_bytes"]:
                merged[n] = q
    quants = [merged[n] for n in order]

    # Implausible-size filter: drop quants below ~0.1 byte/param, but
    # only when at least one large-enough quant survives.
    if min_bytes > 0 and any(q["total_bytes"] >= min_bytes for q in quants):
        kept = [q for q in quants if q["total_bytes"] >= min_bytes]
        if len(kept) != len(quants):
            changed = True
            quants = kept

    # Size-ratio filter: a "quant" below ~3% of the largest is a
    # stub/draft head (e.g. -MTP- files mid-name), not a real variant.
    if quants:
        max_b = max(q["total_bytes"] for q in quants)
        if max_b > 0:
            kept = [q for q in quants if q["total_bytes"] >= max_b // 33]
            if len(kept) != len(quants):
                changed = True
                quants = kept

    # Quant-name vs size contradiction: e.g. a "BF16" file far below
    # 1.5 B/param is a draft head, not BF16 weights.
    if params_b:
        pre = quants
        quants = [q for q in quants
                  if q["total_bytes"] >= params_b * min_bpp(q.get("name")) * 1e9]
        if not quants:
            quants = pre  # never strip everything

    # Recompute recommended flag + recommended_quant
    for q in quants:
        q["recommended"] = False
    rec = pick_recommended(quants)
    rq = rec["name"] if rec is not None else None
    if rec is not None:
        rec["recommended"] = True
    if e.get("recommended_quant") != rq:
        changed = True
    e["quantizations"] = quants
    e["recommended_quant"] = rq
    return changed


def main():
    fixed = skipped = 0
    for f in sorted(MODELS.glob("*.json")):
        try:
            e = json.loads(f.read_text(encoding="utf-8"))
        except Exception as ex:
            print(f"skip {f.name}: {ex}")
            skipped += 1
            continue
        if repair(e):
            f.write_text(json.dumps(e, indent=2, ensure_ascii=False), encoding="utf-8")
            fixed += 1
    print(f"Repaired {fixed} entries ({skipped} skipped) in {MODELS}")


if __name__ == "__main__":
    main()
