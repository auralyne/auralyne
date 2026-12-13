#!/usr/bin/env node
// rebuild_catalog.mjs — authoritative catalog repair.
//
// For every catalog-release/models/*.json entry:
//   1. Fetch the repo's real file tree from the Hugging Face API
//   2. Rebuild GGUF quantization groups from ACTUAL file sizes
//      (shard merging, mmproj/aux exclusion, quant detection)
//   3. Apply sanity filters (size ratio, bytes-per-param contradiction)
//   4. Refresh description from README when missing/boilerplate
//   5. Re-derive params from repo name (name_params) with README fallback
//   6. Prettify display name (strip -GGUF suffix)
//   7. Delete entries left with zero installable quants
//
// Entries whose repo cannot be fetched are left untouched.
//
// Usage: node tools/rebuild_catalog.mjs [catalog-release-dir]

import { readFileSync, writeFileSync, readdirSync, unlinkSync, existsSync } from 'node:fs';
import { join } from 'node:path';

const SRC = process.argv[2] || 'catalog-release';
const MODELS = join(SRC, 'models');
const HF = 'https://huggingface.co';
const CONCURRENCY = 4;
const MAX_RETRIES = 4;

// ---------- quant detection (port of Rust/Python logic) ----------
const KNOWN_QUANTS = [
  'IQ4_XS','IQ4_NL','IQ3_S','IQ3_M','IQ2_XXS','IQ2_XS','IQ2_S','IQ1_S','IQ1_M',
  'Q2_K_S','Q2_K','Q3_K_S','Q3_K_M','Q3_K_L','Q3_K',
  'Q4_0','Q4_1','Q4_K_S','Q4_K_M','Q4_K',
  'Q5_0','Q5_1','Q5_K_S','Q5_K_M','Q5_K',
  'Q6_K','Q8_0','MXFP4','F16','BF16','F32',
];

function isGguf(fn) { return fn.toLowerCase().endsWith('.gguf'); }
function isMmproj(fn) { return fn.toLowerCase().includes('mmproj'); }

function isAuxiliary(fn) {
  const stem = fn.split('/').pop().toLowerCase();
  if (/^(dflash-|dspark-|draft-|mtp-)/.test(stem)) return true;
  if (stem.includes('-dspark-') || stem.includes('-dflash-') || stem.includes('-draft-')) return true;
  if (stem.includes('dfly') || stem.includes('-vision-') || stem.startsWith('vision-')) return true;
  // EAGLE draft heads: eagle1/eagle2/eagle3-… (digit required)
  const re = /eagle/g; let m;
  while ((m = re.exec(stem))) {
    if (/\d/.test(stem[m.index + 5] || '')) return true;
  }
  return false;
}

function shardKey(fn) {
  return fn.replace(/[-_.]?\d{4,}-of-\d{4,}/gi, '');
}
function isShard(fn) { return /\d{4,}-of-\d{4,}/i.test(fn); }

function detectQuant(fn) {
  const stem = fn.toLowerCase().endsWith('.gguf') ? fn.slice(0, -5) : fn;
  const up = stem.toUpperCase();
  for (const q of KNOWN_QUANTS) {
    let idx = up.indexOf(q);
    while (idx !== -1) {
      const before = idx === 0 || !/[A-Z0-9]/.test(up[idx - 1]);
      const end = idx + q.length;
      const after = end >= up.length || !/[A-Z0-9]/.test(up[end]);
      if (before && after) return q;
      idx = up.indexOf(q, idx + 1);
    }
  }
  return 'unknown';
}

function quantRank(name) {
  const n = name.toUpperCase();
  if (['BF16','F32','F16'].includes(n)) return 90;
  if (n === 'Q8_0') return 80;
  if (n === 'MXFP4') return 65;
  if (n === 'Q6_K') return 70;
  if (/^Q5/.test(n)) return 60;
  if (/^Q4/.test(n)) return 50;
  if (/^Q3/.test(n)) return 35;
  if (/^Q2/.test(n)) return 20;
  if (n.startsWith('IQ')) return 30;
  return 0;
}

const PREF = ['Q4_K_M','Q5_K_M','Q6_K','MXFP4','Q5_K_S','Q4_K_S','Q8_0',
  'IQ4_XS','IQ4_NL','Q4_K','Q5_K','Q4_0','Q4_1',
  'Q3_K_M','Q3_K_S','Q3_K_L','Q3_K','IQ3_M','IQ3_S',
  'Q2_K','Q2_K_S','F16','BF16'];

const MIN_BPP = [
  ['IQ1',0.10],['IQ2',0.14],['IQ3',0.20],['IQ4',0.28],
  ['Q2',0.16],['Q3',0.26],['Q4',0.33],['Q5',0.42],
  ['Q6',0.55],['Q8',0.70],['MXFP4',0.55],
  ['F16',1.5],['BF16',1.5],['F32',3.0],
];
function minBpp(name) {
  const n = (name || '').toUpperCase();
  for (const [p, b] of MIN_BPP) if (n.startsWith(p)) return b;
  return 0.08;
}

// ---------- params ----------
function nameParams(e) {
  const s = ((e.repo_id || '') + ' ' + (e.name || '') + ' ' + (e.id || '')).toLowerCase();
  let m = s.match(/(\d+(?:\.\d+)?)b-a(\d+(?:\.\d+)?)b/);
  if (m) return { total: parseFloat(m[1]), active: parseFloat(m[2]) };
  m = s.match(/(?:^|[-_])e(\d+(?:\.\d+)?)b(?:[-_]|$)/);
  if (m) return { total: parseFloat(m[1]), active: null };
  m = s.match(/(?<![\d.])(\d+(?:\.\d+)?)([bm])(?![a-z0-9])/);
  if (m) {
    const v = parseFloat(m[1]);
    return { total: m[2] === 'm' ? v / 1000 : v, active: null };
  }
  return { total: null, active: null };
}

function paramsFromReadme(readme) {
  if (!readme) return null;
  // explicit "N billion parameters" / "N-B model" style, else first NB
  let m = readme.match(/(\d+(?:\.\d+)?)\s*(?:billion|B)\s*(?:parameters|params|parameter model)/i);
  if (m) return parseFloat(m[1]);
  m = readme.match(/(?<![\d.])(\d+(?:\.\d+)?)B\s+(?:parameter|model|LLM)/i);
  if (m) return parseFloat(m[1]);
  return null;
}

// ---------- description ----------
function firstParagraph(readme) {
  if (!readme) return '';
  // lgtm[js/incomplete-multi-character-sanitization] — dev-only catalog tool; best-effort README cleanup, not a security boundary
  let t = readme.replace(/<!--[\s\S]*?-->/g, '');
  t = t.replace(/^---[\s\S]*?---/m, '');
  for (const line of t.split(/\r?\n/)) {
    const l = line.replace(/[#*>\-\[\]()!`]/g, ' ').replace(/\s+/g, ' ').trim();
    if (l.length > 20 && !/^https?:/.test(l)) return l.slice(0, 400);
  }
  return '';
}
const BOILERPLATE = /read our|how to|http|click here|badge|shield/i;

// ---------- HTTP ----------
async function fetchJson(url, binary = false) {
  for (let i = 0; i < MAX_RETRIES; i++) {
    try {
      const r = await fetch(url, { headers: { 'User-Agent': 'Auralyne-catalog-repair' } });
      if (r.status === 429 || r.status >= 500) {
        await sleep(1500 * (i + 1)); continue;
      }
      if (!r.ok) return null;
      return binary ? await r.text() : await r.json();
    } catch {
      await sleep(1000 * (i + 1));
    }
  }
  return null;
}
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

// ---------- quant rebuild ----------
function rebuildQuants(treeFiles, repoId, rev) {
  const groups = new Map(); // shardKey -> {name, files[]}
  for (const f of treeFiles) {
    const fn = f.path || '';
    if (f.type !== 'file' || !isGguf(fn)) continue;
    if (isAuxiliary(fn) || isMmproj(fn)) continue;
    const size = f.size || 0;
    const name = detectQuant(fn);
    const key = shardKey(fn).toLowerCase();
    if (!groups.has(key)) groups.set(key, { name, files: [] });
    const g = groups.get(key);
    g.files.push({
      filename: fn,
      url: `${HF}/${repoId}/resolve/${rev}/${fn.split('/').map(encodeURIComponent).join('/')}`,
      size_bytes: size,
      revision: rev,
      sha256: null,
      format: 'gguf',
      is_shard: isShard(fn),
      is_mmproj: false,
    });
  }
  let quants = [...groups.values()].map(g => {
    g.files.sort((a, b) => a.filename.localeCompare(b.filename));
    return {
      name: g.name,
      files: g.files,
      recommended: false,
      total_bytes: g.files.reduce((s, x) => s + x.size_bytes, 0),
    };
  });
  quants.sort((a, b) => quantRank(b.name) - quantRank(a.name));

  // merge same-name quants: keep largest
  const merged = new Map();
  for (const q of quants) {
    if (!merged.has(q.name) || q.total_bytes > merged.get(q.name).total_bytes) merged.set(q.name, q);
  }
  quants = [...merged.values()];

  // size-ratio filter: <3% of max = stub
  if (quants.length) {
    const maxB = Math.max(...quants.map(q => q.total_bytes));
    quants = quants.filter(q => q.total_bytes >= Math.floor(maxB / 33));
  }
  // bytes-per-param contradiction filter (needs params — applied by caller)
  return quants;
}

function applyBppFilter(quants, paramsB) {
  if (!paramsB || !quants.length) return quants;
  const kept = quants.filter(q => q.total_bytes >= paramsB * minBpp(q.name) * 1e9);
  return kept.length ? kept : quants;
}

function pickRecommended(quants) {
  for (const p of PREF) {
    const q = quants.find(x => x.name === p);
    if (q) return q;
  }
  return quants.find(x => x.name !== 'unknown') || quants[0] || null;
}

// ---------- main ----------
async function pool(items, n, fn) {
  const out = new Array(items.length);
  let i = 0;
  await Promise.all(Array.from({ length: n }, async () => {
    while (i < items.length) {
      const idx = i++;
      out[idx] = await fn(items[idx], idx);
    }
  }));
  return out;
}

async function main() {
  const files = readdirSync(MODELS).filter(f => f.endsWith('.json')).sort();
  console.log(`Auditing ${files.length} catalog entries…`);

  const stats = { fixed: 0, unchanged: 0, fetchFail: 0, deleted: 0, quantsRebuilt: 0 };
  const toDelete = [];

  await pool(files, CONCURRENCY, async (fname) => {
    const path = join(MODELS, fname);
    let e;
    try { e = JSON.parse(readFileSync(path, 'utf-8')); }
    catch { stats.fetchFail++; return; }
    const repoId = e.repo_id;
    if (!repoId) { stats.unchanged++; return; }

    // tree + readme in parallel
    const [tree, readme] = await Promise.all([
      fetchJson(`${HF}/api/models/${repoId}/tree/main?recursive=true&expand=false`),
      fetch(`${HF}/${repoId}/raw/main/README.md`, { headers: { 'User-Agent': 'Auralyne' } })
        .then(r => r.ok ? r.text() : null).catch(() => null),
    ]);
    if (!Array.isArray(tree)) { stats.fetchFail++; return; }

    const rev = 'main';
    let quants = rebuildQuants(tree, repoId, rev);

    // params: name first, then readme, then keep existing
    const np = nameParams(e);
    let params = np.total;
    if (params == null) params = paramsFromReadme(readme);
    if (params == null) params = e.total_params_b ?? null;
    quants = applyBppFilter(quants, params);

    if (!quants.length) { toDelete.push(fname); stats.deleted++; return; }

    // recommended
    for (const q of quants) q.recommended = false;
    const rec = pickRecommended(quants);
    if (rec) rec.recommended = true;

    // desc: refresh when missing/boilerplate
    let desc = e.description || '';
    const rd = firstParagraph(readme || '');
    if ((!desc || desc.length < 30 || BOILERPLATE.test(desc)) && rd) desc = rd;

    // name: strip -GGUF suffix
    let name = e.name || repoId.split('/').pop();
    name = name.replace(/[-_\s]?gguf$/i, '').replace(/[-_\s]?gguf$/i, '');

    const quantsChanged = JSON.stringify(quants) !== JSON.stringify(e.quantizations);
    const changed =
      quantsChanged ||
      e.total_params_b !== params || e.description !== desc || e.name !== name ||
      e.recommended_quant !== (rec ? rec.name : null) ||
      e.active_params_b !== (np.active ?? e.active_params_b ?? null);

    if (!changed) { stats.unchanged++; return; }

    e.quantizations = quants;
    e.total_params_b = params;
    if (np.active != null) e.active_params_b = np.active;
    e.description = desc;
    e.name = name;
    e.recommended_quant = rec ? rec.name : null;
    e.repo_id = repoId;
    writeFileSync(path, JSON.stringify(e, null, 2) + '\n', 'utf-8');
    stats.fixed++;
    if (quantsChanged) stats.quantsRebuilt++;
  });

  for (const f of toDelete) {
    try { unlinkSync(join(MODELS, f)); } catch {}
  }

  // rebuild index
  const remaining = readdirSync(MODELS).filter(f => f.endsWith('.json')).sort();
  const idxPath = join(SRC, 'catalog-index.json');
  if (existsSync(idxPath)) {
    const idx = JSON.parse(readFileSync(idxPath, 'utf-8'));
    idx.models = remaining.map(f => `models/${f}`);
    idx.version = '2.1.0';
    idx.released_at = new Date().toISOString();
    idx.model_count = remaining.length;
    writeFileSync(idxPath, JSON.stringify(idx, null, 2) + '\n', 'utf-8');
  }

  console.log('DONE', JSON.stringify(stats), `| remaining: ${remaining.length}`);
}

main().catch(e => { console.error(e); process.exit(1); });
