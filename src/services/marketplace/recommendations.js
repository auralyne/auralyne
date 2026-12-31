// Shared model recommendations — single source of truth for the
// "one generalist, one coder, one fast" picks shown on the Marketplace
// home AND in the first-run onboarding wizard.
//
// Pure functions over an `mp_discover` payload: no DOM, no services
// state, so both UIs always agree on the same three models.
import { bestCompat } from './MarketplaceService.js';
import { t } from '../../i18n/index.js';

// Base-model key: strip quant/edition suffixes so that
// "gemma-4-12B-it", "gemma-4-12b-it-qat" and "…-q4_0" collapse
// into one recommendation slot.
export function baseModelKey(m) {
    const STOP = new Set(['gguf', 'qat', 'mtp', 'it', 'instruct', 'uncensored',
        'abliterated', 'heretic', 'neo', 'imatrix', 'max', 'gguf']);
    const toks = (m?.name || '').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    while (toks.length) {
        const t = toks[toks.length - 1];
        if (STOP.has(t) || /^q[0-9]/.test(t) || /^iq[0-9]/.test(t) || /^\d+$/.test(t)) toks.pop();
        else break;
    }
    return toks.join('-') || (m?.name || '').toLowerCase();
}

// Scored pool from a discover payload: pool_models + top_models +
// new_models + light_models + section picks, deduped by model id then
// collapsed to one slot per base model — `keep`-passing variants win,
// then highest score.
export function recommendedPool(discover, keep) {
    const d = discover;
    if (!d) return [];
    const seen = new Set();
    const pool = [];
    const push = (s) => {
        const m = s?.model || s;
        if (m?.id && !seen.has(m.id)) { seen.add(m.id); pool.push(s); }
    };
    (d.pool_models || d.top_models || []).forEach(push);
    (d.top_models || []).forEach(push);
    (d.new_models || []).forEach(push);
    (d.light_models || []).forEach(push);
    (d.sections || []).forEach(sec => { if (sec.model) push(sec.model); });
    const best = new Map();
    for (const s of pool) {
        const m = s?.model || s;
        if (!m) continue;
        const k = baseModelKey(m);
        const sc = s?.score ?? 0;
        const ok = keep ? (keep(m) ? 1 : 0) : 0;
        const cur = best.get(k);
        if (!cur || ok > cur.ok || (ok === cur.ok && sc > cur.sc)) {
            best.set(k, { s, ok, sc });
        }
    }
    return [...best.values()]
        .sort((a, b) => b.sc - a.sc)
        .map(x => x.s)
        .slice(0, 80);
}

// Home/onboarding recommendations: one generalist, one coder, one fast
// model. Section picks come from mp_discover (best_generalist /
// best_coding / best_lightweight); fallbacks scan the scored pool by
// category. Only flagship models from official editors/quantizers are
// eligible — no random community merges or uncensored fine-tunes.
// Returns [{ model, tag }] — tag is 'General' | 'Code' | 'Fast'.
export function topRecommended(discover) {
    // unsloth only: it publishes the widest range of GGUF quants
    // per model, so it maximizes the chance a quant fits the
    // user's VRAM + quality-floor rules.
    const OFFICIAL_PUBS = new Set([
        'unsloth', 'unslothai',
    ]);
    const COMMUNITY_NAME = /uncensored|abliterated|heretic|nsfw|roleplay|\brp\b|fable|fusion|brilliance|meromero|euryale|stheno|noromaid|orthia|humanlike|defiance|defiant|hivemind|orcarouter|dolphin|jailbreak|venice|parable|cold-fusion|twin-turbo|jumbo|dwarfstar|dark-champion|neo-max|neo-coder|neo-imatrix|\bmtp\b|\bturbo\b/i;
    const pubKey = (p) => (p || '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
    const isOfficialModel = (m) => {
        if (!m) return false;
        if (!OFFICIAL_PUBS.has(pubKey(m.publisher))) return false;
        return !COMMUNITY_NAME.test(m.name || '');
    };
    const secs = discover?.sections || [];
    const secPick = (id) => secs.find(s => s.id === id)?.model;
    const pool = recommendedPool(discover, isOfficialModel)
        .filter(s => isOfficialModel(s?.model ? s.model : s));

    // ---- VRAM-aware sizing -------------------------------------
    const GB = 1e9;
    const vramBytes = (discover?.hardware?.gpus || [])
        .reduce((a, g) => a + (g.usable_vram_bytes || g.dedicated_vram_bytes || 0), 0);
    const vramGb = vramBytes / GB;
    // Estimated Q4_K_M footprint: ~4.8 bits/param ≈ 0.62 B/param.
    const q4kmBytes = (m) => {
        const q = (m.quantizations || []).find(q => q.name === 'Q4_K_M');
        if (q?.total_bytes) return q.total_bytes;
        return m.total_params_b ? m.total_params_b * 0.62 * GB : null;
    };
    // MoE detection mirrors Rust is_moe_model: catalog flag + params
    // ratio + well-known MoE family names (gpt-oss, GLM-Air, REAP
    // prunes…).
    const isMoeModel = (m) => {
        if (!m) return false;
        if (m.is_moe) return true;
        const t = m.total_params_b, a = m.active_params_b;
        if (t > 1 && a > 0 && a < t * 0.7) return true;
        const nl = (m.name || '').toLowerCase();
        const NAMES = ['mixtral', 'gpt-oss', 'deepseek-v3', 'deepseek-r1', 'deepseek-v2',
            'glm-4.5-air', 'glm-4.6', 'qwen3-next', 'olmoe', 'snowflake-arctic',
            'jetmoe', 'openmoe', 'xverse', 'dbrx'];
        return NAMES.some(k => nl.includes(k))
            || nl.includes('a2.7b')
            || nl.split(/[^a-z0-9]+/).some(tk => tk === 'moe' || tk === 'a3b');
    };
    // Generalist/coder picks should stretch the GPU: dense models stay
    // near dedicated VRAM ([-6 GB, +6 GB]), while low-active MoE models
    // can exceed VRAM comfortably via --n-cpu-moe + --moe-cache-mib.
    const inWindow = (m) => {
        if (!vramBytes) return true; // no GPU → size window meaningless
        const s = q4kmBytes(m);
        if (!s) return true; // unknown size → don't penalize
        const upperPad = isMoeModel(m) ? 10 * GB : 6 * GB;
        return s >= vramBytes - 6 * GB && s <= vramBytes + upperPad;
    };

    // Code-specialist models (Qwen*-Coder, CodeLlama, Devstral…) win
    // coding sections but are not all-rounders — keep them out of the
    // generalist slot even when tagged "generalist" in the catalog.
    // "coder" only counts as a whole token so "encoder"/"decoder"
    // utility models don't false-positive.
    const CODE_SPECIALIST_SUB = /codestral|codellama|codegemma|starcoder|devstral|wizardcoder|octocoder|incoder|codet5|code-t5|codegen|deepseek-coder|code-llama|code llama/i;
    const isCodeSpecialist = (m) => {
        const nl = (m?.name || '').toLowerCase();
        return nl.split(/[^a-z0-9]+/).includes('coder') || CODE_SPECIALIST_SUB.test(nl);
    };
    // "Fast" = MoE when the GPU has ≥12 GB VRAM (speed comes from
    // few active params, not small size — no category constraint);
    // below that, prefer light dense models.
    const fastIsMoe = vramGb >= 12;
    const ROLES = [
        { sec: 'best_generalist', cats: ['generalist', 'general'], tag: 'Generalist', noCode: true, dense: true },
        { sec: 'best_coding', cats: ['coding', 'code'], tag: 'Code', big: true },
        { sec: 'best_lightweight', cats: fastIsMoe ? null : ['lightweight'], tag: 'Fast', moe: fastIsMoe, dense: !fastIsMoe },
    ];
    const compatOk = (m) => {
        if (!m?.recommended_quant) return false; // skipped by VRAM quality floor
        const bc = bestCompat(m?.model || m);
        if (!bc) return false;
        // "limited" = CPU/RAM-only — acceptable only when the machine
        // has no usable GPU at all; with a GPU, a pure-CPU model is
        // a bad pick (scoring penalizes it but it can still win a
        // sparse role slot).
        const lvl = bc.c.level;
        if (vramBytes > 0) return lvl === 'excellent' || lvl === 'compatible';
        return ['excellent', 'compatible', 'limited'].includes(lvl);
    };
    // Quant quality rank (mirrors Rust quant_rank) — used to prefer
    // recommendations whose suggested quant is actually decent.
    const qRank = (n) => {
        n = (n || '').toUpperCase();
        if (n.endsWith('_K_XL')) return qRank(n.slice(0, -5)) + 2;
        if (n.startsWith('IQ4')) return 45;
        if (n.startsWith('IQ3')) return 35;
        if (n.startsWith('IQ2')) return 20;
        if (n.startsWith('IQ1')) return 10;
        if (n.startsWith('TQ') || n.startsWith('PQ')) {
            const d = parseInt(n[2], 10);
            return d >= 4 ? 45 : d === 3 ? 30 : d === 2 ? 20 : 15;
        }
        const m = n.match(/^Q([1-8])(?:_(?:K_XL|K_S|K_M|K_L|K|S|M|L|0|1))?$/);
        if (m) return { 8: 80, 6: 70, 5: 60, 4: 50, 3: 35, 2: 20, 1: 10 }[m[1]] || 10;
        if (['BF16', 'F16', 'F32'].includes(n)) return 90;
        if (n === 'FP8') return 75;
        if (n === 'MXFP4') return 65;
        if (n === 'NVFP4') return 55;
        return 0;
    };
    const recQuant = (m) => (m.quantizations || []).find(q => q.name === m.recommended_quant)
        || (m.quantizations || [])[0];
    const recRank = (m) => qRank(recQuant(m)?.name);
    const recBytes = (m) => recQuant(m)?.total_bytes || 0;
    const catOk = (m, r) => !r.cats || (m.categories || []).some(c => r.cats.includes(c));
    const shapeOk = (m, r) => (!r.moe || isMoeModel(m)) && (!r.dense || !isMoeModel(m));
    const roleOk = (m, r) => catOk(m, r) && shapeOk(m, r);
    // CPU-only machines: only small models (<10 GB) at a Q4-tier
    // suggested quant — a 27B at IQ2 is never a pick, even as filler.
    const cpuOk = (m) => vramBytes > 0
        || (recRank(m) >= 40 && recBytes(m) < 10 * GB);
    const keyOf = (m) => baseModelKey(m?.model ? m.model : m);
    const unwrap = (m) => (m?.model ? m.model : m);
    const used = new Set();
    const out = [];
    const push = (raw, tag) => {
        const m = unwrap(raw);
        if (!m || used.has(keyOf(m)) || !compatOk(m) || !isOfficialModel(m) || !cpuOk(m)) return false;
        used.add(keyOf(m));
        out.push({ model: m, tag });
        return true;
    };
    // Gather EVERY candidate matching a role (section pick + scored
    // pool), dedupe by base model keeping the best score, then pick
    // the winner — no "first good score" shortcut.
    const pickRole = (r, useWindow) => {
        const cands = new Map(); // baseKey -> {m, score, gq}
        const consider = (raw) => {
            const m = unwrap(raw);
            if (!m || used.has(keyOf(m)) || !roleOk(m, r)) return;
            if (r.noCode && isCodeSpecialist(m)) return;
            if (!cpuOk(m)) return;
            if (useWindow && !inWindow(m)) return;
            const k = keyOf(m);
            const sc = raw?.score ?? m.score ?? 0;
            const gq = recRank(m) >= 40; // decent (≥Q4/IQ4) suggested quant
            const prev = cands.get(k);
            if (!prev || sc > prev.score) cands.set(k, { m, score: sc, gq });
        };
        consider(secPick(r.sec));
        for (const s of pool) consider(s);
        const eligible = [...cands.values()]
            .filter(c => compatOk(c.m) && isOfficialModel(c.m));
        // Prefer candidates whose suggested quant is ≥Q4/IQ4 tier —
        // a 30B at IQ2/Q3 is worse than a smaller model at Q4.
        const goodQ = eligible.filter(c => c.gq);
        let finalists = goodQ.length ? goodQ : eligible;
        // "big" roles (code) prefer genuinely large models — but only
        // when the GPU is big enough to run them properly (≥12 GB);
        // below that a 30B mostly-in-RAM is worse than a 14B at Q4.
        const bigEnough = (c) => (c.m.total_params_b || c.m.active_params_b || 0) >= 20;
        if (r.big && vramGb >= 12) {
            const big = finalists.filter(bigEnough);
            if (big.length) finalists = big;
        }
        let best = null;
        for (const c of finalists) {
            if (!best || c.score > best.score) best = c;
        }
        return best ? best.m : null;
    };
    ROLES.forEach(r => {
        if (out.length >= 3) return;
        let m = pickRole(r, true);   // VRAM window first
        if (!m) m = pickRole(r, false); // then relax the size window
        if (m) {
            used.add(keyOf(m));
            out.push({ model: m, tag: t(r.tag) });
        }
    });
    for (const s of pool) {
        if (out.length >= 3) break;
        push(s?.model || s, null);
    }
    return out.slice(0, 3);
}
