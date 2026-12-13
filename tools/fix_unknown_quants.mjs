// Re-detect quantization names for catalog entries whose quant groups
// ended up "unknown". Each FILE is classified individually, then files
// are regrouped by detected quant (a single "unknown" group may hide
// several real quants). Names not matching any pattern stay "unknown".
import fs from 'node:fs';
import path from 'node:path';

const DIR = 'catalog-release/models';

// Ordered: first match wins. Returns canonical quant name or null.
const PATTERNS = [
    // Ternary/custom quants FIRST — their names contain a "Q" that
    // would otherwise be caught by the generic Q-patterns.
    [/tq([0-9])_([0-9])/i, m => `TQ${m[1]}_${m[2]}`],
    [/pq([0-9])_([0-9])/i, m => `PQ${m[1]}_${m[2]}`],
    [/ud[-_]?q([0-9])_k_xl\b/i, m => `Q${m[1]}_K_XL`],
    [/q([0-9])_k_xl\b/i, m => `Q${m[1]}_K_XL`],
    [/iq([0-9])_(xxs|xs|s|m)\b/i, m => `IQ${m[1]}_${m[2].toUpperCase()}`],
    [/q([0-9])_k_[mls]\b/i, m => `Q${m[1]}_K_${m[2].toUpperCase()}`],
    [/q([0-9])_k\b/i, m => `Q${m[1]}_K`],
    [/q([0-9])_([01])\b/i, m => `Q${m[1]}_${m[2]}`],
    // exotic single-digit quants used by some repos (e.g. prism-ml Q1_0)
    [/q([0-9])_([0-9])\b/i, m => `Q${m[1]}_${m[2]}`],
    [/iq([0-9])\b/i, m => `IQ${m[1]}_XS`],
    [/mxfp4\b/i, () => 'MXFP4'],
    [/nvfp4\b/i, () => 'NVFP4'],
    [/fp8/i, () => 'FP8'],
    [/bf16|bfloat16/i, () => 'BF16'],
    [/f16|fp16/i, () => 'F16'],
    [/f32|fp32/i, () => 'F32'],
    // bare Qn at end-ish of name: -Q4, -Q2 etc. Guard against matching
    // the "Q" inside TQ*/IQ*/UD-Q* tokens.
    [/(?<![a-z])q([0-9])\b(?!.*k_xl)/i, m => ({ '2': 'Q2_K', '3': 'Q3_K', '4': 'Q4_K_M', '5': 'Q5_K_M', '6': 'Q6_K', '8': 'Q8_0' })[m[1]] || `Q${m[1]}_K`],
    [/([0-9])bit\b/i, m => ({ '2': 'Q2_K', '3': 'Q3_K', '4': 'Q4_K_M', '5': 'Q5_K_M', '6': 'Q6_K', '8': 'Q8_0' })[m[1]] || null],
];

function detect(filename) {
    for (const [re, fn] of PATTERNS) {
        const m = filename.match(re);
        if (m) { const r = fn(m); if (r) return r; }
    }
    return null;
}

let touched = 0, renamed = 0, regrouped = 0, stillUnknown = 0;
const changes = [];

for (const f of fs.readdirSync(DIR).filter(f => f.endsWith('.json'))) {
    const p = path.join(DIR, f);
    const d = JSON.parse(fs.readFileSync(p, 'utf8'));
    const quants = d.quantizations || [];
    // Valid canonical names — anything else (incl. bogus names written
    // by a previous pass, e.g. "Q3_0" from TQ3_0) gets re-detected.
    const VALID = /^(BF16|F16|F32|MXFP4|NVFP4|FP8|Q[2-8]_K(_[MLS])?|Q[2-8]_K_XL|Q[45]_[01]|Q8_0|Q1_0|IQ[1-4]_(XXS|XS|S|M|NL)|TQ[0-9]_[0-9]|PQ[0-9]_[0-9])$/;
    const needsFix = q => !q.name || q.name === 'unknown' || !VALID.test(q.name);
    if (!quants.some(needsFix)) continue;

    // Re-classify every file inside unknown/invalid groups.
    const known = quants.filter(q => q.name && !needsFix(q));
    const byName = new Map(); // name -> {files,total_bytes,recommended}
    for (const q of known) {
        byName.set(q.name, { files: [...(q.files || [])], total_bytes: q.total_bytes || 0, recommended: !!q.recommended });
    }
    let anyChange = false;
    for (const q of quants.filter(needsFix)) {
        for (const file of q.files || []) {
            const det = detect(file.filename || '');
            const name = det || 'unknown';
            if (det) anyChange = true;
            const g = byName.get(name) || { files: [], total_bytes: 0, recommended: false };
            // avoid duplicate file entries when merging into an existing group
            if (!g.files.some(x => x.filename === file.filename)) g.files.push(file);
            g.total_bytes = g.files.reduce((s, x) => s + (x.size_bytes || 0), 0);
            if (q.recommended && name !== 'unknown') g.recommended = true;
            byName.set(name, g);
        }
    }
    if (!anyChange) { stillUnknown += quants.filter(needsFix).length; continue; }

    const out = [...byName.entries()].map(([name, g]) => ({
        name,
        total_bytes: g.total_bytes,
        files: g.files,
        recommended: g.recommended,
        sha256: null,
        compatibility: null,
    })).filter(q => q.files.length > 0);

    // If the old recommended quant disappeared, flag the best remaining.
    if (!out.some(q => q.recommended) && out.length) {
        const rank = n => ({ MXFP4: 65, BF16: 90, F16: 90, Q8_0: 80, Q6_K: 70, Q5_K_M: 60, Q5_K_S: 60, Q5_K: 60, Q4_K_M: 50, Q4_K_S: 50, Q4_K: 50, Q4_K_XL: 52, Q4_0: 45, Q4_1: 48, F32: 90, FP8: 75, NVFP4: 55 }[n]
            ?? (n.startsWith('IQ4') ? 45 : n.startsWith('IQ3') ? 35 : n.startsWith('IQ2') ? 20 : n.startsWith('IQ1') ? 10 : n.startsWith('Q3') ? 35 : n.startsWith('Q2') ? 20 : n.startsWith('TQ') ? 25 : n.startsWith('PQ') ? 20 : 0));
        out.sort((a, b) => rank(b.name) - rank(a.name) || b.total_bytes - a.total_bytes);
        out[0].recommended = true;
    }

    const before = quants.map(q => q.name).join(',');
    const after = out.map(q => q.name).join(',');
    if (before !== after) changes.push(`${d.name}: [${before}] -> [${after}]`);
    d.quantizations = out;
    fs.writeFileSync(p, JSON.stringify(d, null, 2) + '\n');
    touched++; regrouped++;
}

console.log('files touched:', touched, '| groups re-detected:', regrouped, '| still unknown groups:', stillUnknown);
fs.writeFileSync('tools/quant_regroup_changes.txt', changes.join('\n'));
console.log('changes logged:', changes.length);
changes.slice(0, 40).forEach(c => console.log(' ', c.slice(0, 150)));
