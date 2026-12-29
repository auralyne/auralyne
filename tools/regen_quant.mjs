// Regenerate the `quantizations` block of a catalog entry from live HF data,
// mirroring tools/build_catalog.py extract_quants().
// Usage: node regen_quant.mjs <catalog-json-path> <repo_id>
import { readFileSync, writeFileSync } from 'fs';

const [,, catPath, repo] = process.argv;
const HF = 'https://huggingface.co';
const KNOWN_QUANTS = [
  "TQ4_0","TQ3_0","TQ2_0","TQ1_0","PQ2_0","PQ1_0",
  "Q8_K_XL","Q6_K_XL","Q5_K_XL","Q4_K_XL","Q3_K_XL","Q2_K_XL",
  "NVFP4","FP8",
  "IQ4_XS","IQ4_NL","IQ3_XXS","IQ3_XS","IQ3_S","IQ3_M",
  "IQ2_M","IQ2_XXS","IQ2_XS","IQ2_S","IQ1_S","IQ1_M",
  "Q2_K_S","Q2_K","Q3_K_S","Q3_K_M","Q3_K_L","Q3_K",
  "Q4_0","Q4_1","Q4_K_S","Q4_K_M","Q4_K",
  "Q5_0","Q5_1","Q5_K_S","Q5_K_M","Q5_K",
  "Q6_K","Q8_0","MXFP4","F16","BF16","F32",
];
const isGguf = f => f.toLowerCase().endsWith('.gguf');
const isMmproj = f => f.toLowerCase().includes('mmproj');
const isDraft = fn => {
  const s = fn.split('/').pop().toLowerCase();
  if (s.startsWith('dflash-') || s.startsWith('dspark-') || s.startsWith('draft-')) return true;
  if (s.includes('-dspark-') || s.includes('-dflash-') || s.includes('-draft-')) return true;
  if (s.includes('dfly')) return true;
  for (const m of s.matchAll(/eagle/g)) { const i = m.index; if (i + 5 < s.length && /\d/.test(s[i+5])) return true; }
  return false;
};
const draftRank = fn => {
  const n = fn.toLowerCase();
  if (n.includes('q8_0')) return 0;
  if (n.includes('q4_k_m')) return 1;
  if (n.includes('q4_k')) return 2;
  if (/q4_0|q4_1|int4|nvfp4|q5|q6/.test(n)) return 3;
  if (/bf16|f16|f32/.test(n)) return 5;
  return 4;
};
const mmprojRank = fn => {
  const n = fn.toLowerCase();
  if (n.includes('f16')) return 0;
  if (n.includes('bf16')) return 1;
  if (n.includes('f32')) return 3;
  return 2;
};
const pickBest = (files, rank) => {
  if (!files.length) return 0;
  const best = files.reduce((a,b)=> (rank(a.filename)*1e15+(a.size_bytes||0)) <= (rank(b.filename)*1e15+(b.size_bytes||0)) ? a : b);
  return best.size_bytes || 0;
};
const isAux = fn => {
  const s = fn.split('/').pop().toLowerCase();
  if (s.startsWith('dflash-') || s.startsWith('dspark-') || s.startsWith('draft-') || s.startsWith('mtp-')) return true;
  if (s.includes('-dspark-') || s.includes('-dflash-') || s.includes('-draft-')) return true;
  if (s.includes('dfly') || s.includes('-vision-') || s.startsWith('vision-')) return true;
  for (const m of s.matchAll(/eagle/g)) { const i = m.index; if (i + 5 < s.length && /\d/.test(s[i+5])) return true; }
  return false;
};
const shardKey = fn => fn.replace(/[-_.]?\d{4,}-of-\d{4,}/i, '');
const detectQuant = fn => {
  const up = (fn.endsWith('.gguf') ? fn.slice(0,-5) : fn).toUpperCase();
  for (const q of KNOWN_QUANTS) {
    for (const m of up.matchAll(new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g,'\\$&'),'g'))) {
      const b=m.index, e=b+q.length;
      if ((b===0||!/[A-Z0-9]/.test(up[b-1])) && (e>=up.length||!/[A-Z0-9]/.test(up[e]))) return q;
    }
  }
  return 'unknown';
};
const rank = q => {
  if (q.endsWith('_K_XL')) return ({Q8:82,Q6:72,Q5:62,Q4:52,Q3:37,Q2:22}[q.slice(0,2)] ?? 32);
  if (q.startsWith('IQ4')) return 45;
  if (q.startsWith('IQ3')) return 35;
  if (q.startsWith('IQ2')) return 20;
  if (q.startsWith('IQ1')) return 10;
  if (q.startsWith('IQ')) return 30;
  if (q.startsWith('TQ')||q.startsWith('PQ')) return ({'1':15,'2':20,'3':30,'4':45}[q[2]] ?? 20);
  return ({BF16:90,F32:90,F16:90,FP8:75,Q8_0:80,Q6_K:70,MXFP4:65,NVFP4:55,Q5_K_M:60,Q5_K_S:60,Q5_K:60,Q5_1:60,Q5_0:60,Q4_K_M:50,Q4_K_S:50,Q4_K:50,Q4_1:50,Q4_0:50,Q3_K_L:35,Q3_K_M:35,Q3_K_S:35,Q3_K:35,Q2_K:20,Q2_K_S:20}[q] ?? 0);
};

const detail = await (await fetch(`${HF}/api/models/${repo}?blobs=true&full=true`)).json();
const rev = detail.sha || 'main';
const ENGRAM_SIZE = 11520258240; // shared n-gram shard for this repo (verified identical across quants)
const groups = {}, mmproj = [], drafts = [];
for (const s of detail.siblings || []) {
  const fn = s.rfilename;
  if (!isGguf(fn)) continue;
  const qf = { filename: fn, url: `${HF}/${repo}/resolve/${rev}/${encodeURI(fn)}`, size_bytes: s.size || (s.lfs&&s.lfs.size) || 0,
    sha256: null, format: 'gguf', is_shard: /\d{4,}-of-\d{4,}/i.test(fn), is_mmproj: isMmproj(fn), is_draft: isDraft(fn) };
  if (qf.size_bytes === ENGRAM_SIZE) qf.is_engram = true;
  if (isDraft(fn)) { drafts.push(qf); continue; }
  if (isAux(fn)) continue;
  if (isMmproj(fn)) { mmproj.push(qf); continue; }
  const key = shardKey(fn).toLowerCase();
  const g = groups[key] ||= { name: detectQuant(fn), files: [] };
  g.files.push(qf);
}
const quants = Object.values(groups).map(g => {
  g.files.sort((a,b)=>a.filename<b.filename?-1:1);
  return { name: g.name, files: g.files, recommended: false, total_bytes: g.files.reduce((a,f)=>a+f.size_bytes,0) };
});
quants.sort((a,b)=>rank(b.name)-rank(a.name));
const PREF = ["Q4_K_M","Q5_K_M","Q6_K","MXFP4","Q5_K_S","Q4_K_S","Q8_0","IQ4_XS","IQ4_NL","Q4_K","Q5_K","Q4_0","Q4_1","Q3_K_M","Q3_K_S","Q3_K_L","Q3_K","IQ3_M","IQ3_S","Q2_K","Q2_K_S","F16","BF16"];
const rec = PREF.map(p=>quants.find(q=>q.name===p)).find(Boolean) || quants.find(q=>q.name!=='unknown');
if (rec) rec.recommended = true;
const comp = pickBest(mmproj, mmprojRank) + pickBest(drafts, draftRank);

const entry = JSON.parse(readFileSync(catPath, 'utf8'));
entry.quantizations = quants;
entry.recommended_quant = rec ? rec.name : entry.recommended_quant;
entry.companion_bytes = comp || null;
const minQ = Math.min(...quants.map(q=>q.total_bytes).filter(b=>b>0), Infinity);
entry.hardware_min_ram_gb = Number.isFinite(minQ) ? Math.max(4, Math.floor((minQ+comp)/1e9)+2) : entry.hardware_min_ram_gb;
entry.hardware_rec_vram_gb = Number.isFinite(minQ) ? Math.max(4, Math.floor((minQ+comp)/1e9)+4) : entry.hardware_rec_vram_gb;
writeFileSync(catPath, JSON.stringify(entry, null, 2) + '\n');
console.log('quants:', quants.map(q=>`${q.name}(${(q.total_bytes/1e9).toFixed(1)}GB)${q.recommended?'*':''}`).join(' '));
console.log('mmproj:', mmproj.length, 'drafts:', drafts.map(d=>d.filename).join(', '), 'companion:', (comp/1e9).toFixed(2)+'GB');
