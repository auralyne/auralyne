// Species picker metadata + deterministic animal thumbnails for
// the Settings/onboarding cards (offscreen rasterize, PNG data URL).
"use strict";

import { ANIMAL_BY_ID, SPECIES } from './species.js';
import { clamp, lerp, out } from './math.js';
import { CONFIG } from './config.js';

const WILDLIFE_SPECIES = SPECIES.map((s) => ({
    id: s.id,
    label: ANIMAL_BY_ID[s.id] ? ANIMAL_BY_ID[s.id].label : s.id,
}));

/* =========================================================================
   Species preview: render one animal pose to a tiny offscreen canvas and
   return a PNG data URL for the Settings cards. Replicates the rasterize
   transform (cell grid + heading rotation) with a fixed seed/phase so the
   thumbnail is deterministic and chunky-pixel like the live layer.
   ========================================================================= */

const previewCache = new Map();

function speciesPreviewDataURL(id, cellPx = 7) {
    if (previewCache.has(id)) return previewCache.get(id);
    const A = ANIMAL_BY_ID[id];
    if (!A || typeof document === "undefined") return null;

    // Fixed pose: mid-flap phase, centered, slight heading for dynamism.
    const e = {
        A,
        pal: A.variants[A.variants.length >> 1] || A.variants[0],
        phase: 1.9,
        seed: 1234,
        z: 0.8,
        fade: 1,
        bokeh: false,
        scared: 0,
        speedMod: 1,
        phaseMod: 1,
        heading: -0.35,
        x: 0, y: 0,
    };
    if (A.prep) A.prep(e, CONFIG.sway, 2.0);

    // Same scale math as scaleFor() for a non-bokeh mid-depth entity.
    const k = CONFIG.size * (A.scale || 1) * lerp(1 - CONFIG.depth * 0.62, 1.12, e.z);
    const rad = A.radius * k + 2.5;
    const cells = Math.ceil(rad * 2);
    const size = cells * cellPx;
    const cv = document.createElement("canvas");
    cv.width = cv.height = size;
    const g = cv.getContext("2d");
    g.fillStyle = "rgba(0,0,0,0)";
    g.clearRect(0, 0, size, size);

    const cc = cells / 2;
    const ang = e.heading + (A.facing || 0);
    const cs = Math.cos(ang) / k;
    const sn = Math.sin(ang) / k;
    const bright = lerp(0.38, 1, e.z);

    for (let j = 0; j < cells; j++) {
        const dy = j + 0.5 - cc;
        for (let i = 0; i < cells; i++) {
            const dx = i + 0.5 - cc;
            const u = dx * cs + dy * sn;
            const v = -dx * sn + dy * cs;
            if (!A.sample(u, v, e)) continue;
            const a = clamp(out.a * bright, 0, 1);
            if (a <= 0.02) continue;
            const r = clamp(out.r, 0, 255) | 0;
            const gg = clamp(out.g, 0, 255) | 0;
            const b = clamp(out.b, 0, 255) | 0;
            // Wispy glyph parts render as smaller centered squares.
            const inset = out.ch ? cellPx * 0.22 : 0;
            g.fillStyle = `rgba(${r},${gg},${b},${a.toFixed(3)})`;
            g.fillRect(i * cellPx + inset, j * cellPx + inset, cellPx - inset * 2, cellPx - inset * 2);
        }
    }
    const url = cv.toDataURL("image/png");
    previewCache.set(id, url);
    return url;
}


export { WILDLIFE_SPECIES, speciesPreviewDataURL };
