// Wildlife species — procedural animal samplers, the species
// picker state (localStorage + SPECIES_EVENT) and the accent bridge.
"use strict";

import { TAU, WHITE, clamp, ell, glyph, hit, lerp, mix, segDist, sq, vnoise, isLightTheme } from './math.js';

/* =========================================================================
   Animals — procedural samplers, sprite units: +u = facing direction.
   ========================================================================= */

const ANIMALS = [
    {
        id: "butterflies",
        label: "Butterfly",
        swatch: [50, 135, 255],
        radius: 10,
        count: 14,
        speed: 6.5,
        turn: 1.5,
        phaseRate: 9,
        mode: "flow",
        hoverShy: true,
        direction: 30,
        spread: 0.3,
        trail: { chars: ".'`·", color: [90, 150, 255], life: 1.1, at: [[-4, 0]] },
        variants: [
            { wing: [50, 135, 255], inner: [24, 64, 170], edge: [12, 22, 56] },
            { wing: [92, 176, 255], inner: [38, 92, 200], edge: [16, 30, 70] },
            { wing: [42, 96, 236], inner: [20, 46, 140], edge: [10, 15, 46] },
        ],
        prep(e) {
            const c = 0.5 + 0.5 * Math.cos(e.phase);
            e.f = 0.14 + 0.86 * Math.pow(c, 0.75);
        },
        wobble(e, t) {
            return 0.55 * Math.sin(t * 1.7 + e.seed * 5) + 0.25 * Math.sin(t * 3.3 + e.seed);
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            if (ell(u, v, 5.0, 0, 1.15, 1.0) < 1) return hit([30, 40, 72]);
            if (av < 0.7 && u > -5.2 && u < 4.4) return hit([38, 50, 88]);
            if (u > 5.8 && u < 9.3) {
                const cv = 0.45 + (u - 5.8) * 0.5;
                if (Math.abs(av - cv) < 0.5) return glyph(u > 8.4 ? "o" : ".", [150, 180, 240], 0.9);
            }
            if (av < 0.6) return false;
            const w = (av - 0.6) / e.f;
            const d1 = sq((u - 0.8 - 0.42 * w) / 3.7) + sq((w - 4.4) / 4.7);
            const d2 = sq((u + 3.1 + 0.15 * w) / 3.1) + sq((w - 3.3) / 3.7);
            const d = Math.min(d1, d2);
            if (d >= 1) return false;
            const shade = 0.58 + 0.42 * e.f;
            if (d > 0.7) {
                if (vnoise(u * 1.1 + 3, w * 1.1, e.seed) > 0.7) return hit(WHITE, 1, 0, shade);
                return hit(P.edge, 1, 0, shade);
            }
            const c = w < 1.3 ? P.inner : mix(P.inner, P.wing, clamp((w - 1.3) / 2.4, 0, 1));
            return hit(c, 1, 0.35, shade);
        },
    },
    {
        id: "koi",
        label: "Koi",
        swatch: [244, 196, 44],
        radius: 13,
        count: 12,
        speed: 6.0,
        turn: 0.8,
        phaseRate: 5,
        mode: "wander",
        feeds: true,
        retarget: [3.5, 7],
        direction: 0,
        spread: 0.65,
        trail: { chars: "~-~=", color: [150, 175, 210], life: 1.8, at: [[-10, 0]] },
        variants: [
            { base: [236, 232, 226], patch: [214, 48, 36], thr: 0.5 },
            { base: [236, 232, 226], patch: [205, 45, 35], thr: 0.55, dark: [30, 30, 34] },
            { base: [244, 196, 44], patch: [250, 150, 30], thr: 0.72 },
            { base: [240, 118, 38], patch: [255, 172, 72], thr: 0.68 },
            { base: [214, 220, 228], patch: [176, 186, 202], thr: 0.6 },
        ],
        prep(e, sway) {
            e.amp = 1.3 * (0.35 + sway);
        },
        sample(u, v, e) {
            if (u < -12.6 || u > 8.4) return false;
            const P = e.pal;
            const tw = clamp((8 - u) / 20, 0, 1);
            const vv = v - e.amp * Math.sin(e.phase - u * 0.34) * tw * tw * 1.6;
            const av = Math.abs(vv);
            let hw = 0;
            if (u > 3.6) hw = 3.0 * Math.sqrt(Math.max(0, 1 - sq((u - 3.6) / 4.7)));
            else if (u > -8) hw = 0.75 + 2.25 * Math.pow((u + 8) / 11.6, 1.25);
            if (av < hw) {
                if (u > 5.5 && u < 6.9 && av > hw - 1.15 && av < hw - 0.2) return hit([22, 22, 26]);
                const n = vnoise(u * 0.3 + e.seed * 7, vv * 0.42, e.seed);
                let c = n > P.thr ? P.patch : P.base;
                if (P.dark && vnoise(u * 0.45, vv * 0.5 + 9, e.seed + 3) > 0.68) c = P.dark;
                const k = hw - av < 0.65 ? 0.78 : av < 0.5 ? 1.05 : 1;
                return hit(c, 1, 0.2, k);
            }
            const fin = mix(P.base, WHITE, 0.25);
            if (u > 0.2 && u < 3.4 && ell(u + (av - hw) * 0.45, av, 1.6, hw + 1.1, 1.3, 1.3) < 1) return hit(fin, 0.55);
            if (u <= -7.4) {
                const t = -7.4 - u;
                const fw = 0.55 + t * 0.72;
                if (av < fw && !(t > 3.7 && av < (t - 3.7) * 1.1)) return hit(fin, 0.62);
            }
            return false;
        },
    },
    {
        id: "jellyfish",
        label: "Jellyfish",
        swatch: [232, 56, 182],
        scale: 1.35,
        radius: 17,
        count: 9,
        speed: 3.2,
        turn: 0.6,
        phaseRate: 2.6,
        mode: "flow",
        rippleChars: "°",
        direction: 0,
        spread: 0.12,
        trail: { chars: "°.o", color: [220, 120, 210], life: 1.4, at: [[-15, -2], [-15, 2]] },
        variants: [
            { bell: [232, 56, 182], core: [255, 172, 230], arm: [240, 112, 202] },
            { bell: [168, 78, 240], core: [226, 182, 255], arm: [190, 122, 250] },
            { bell: [255, 96, 142], core: [255, 192, 208], arm: [255, 132, 172] },
        ],
        prep(e) {
            const c = Math.pow(Math.max(0, Math.sin(e.phase)), 2);
            e.c = c;
            e.Rw = 5.4 * (1 - 0.2 * c);
            e.H = 4.6 * (1 + 0.18 * c);
            e.speedMod = 0.35 + 1.4 * c;
        },
        onScare(e) {
            // start a fresh contraction right away
            e.phase = Math.floor(e.phase / TAU) * TAU + TAU + 0.1;
        },
        wobble(e, t) {
            return 0.18 * Math.sin(t * 0.4 + e.seed * 3);
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            if (u >= -0.5) {
                const d = sq(Math.max(u, 0) / e.H) + sq(v / e.Rw);
                if (d < 1) {
                    if (u < 0 && ((Math.floor((v + 40) * 0.8) & 1) === 1)) return false;
                    const glow = 1 + 0.35 * e.c;
                    if (d < 0.32) return hit(P.core, 0.95, 0.2, glow);
                    if (d > 0.78) return hit(P.bell, 0.95, 0, 0.72 * glow);
                    return hit(P.bell, 0.95, 0.15, glow);
                }
                return false;
            }
            const depth = -u;
            if (depth > 16) return false;
            const armW = 1.5 + 0.5 * Math.sin(e.phase * 0.8 + depth * 0.6);
            if (depth < 8.5 && av < armW * (1 - depth / 12)) return glyph("$§%&", P.arm, 0.95 - depth * 0.05);
            const pull = 1 - 0.12 * e.c;
            for (let k = -4.3; k <= 4.4; k += 2.15) {
                if (Math.abs(k) < 1) continue;
                const cx = k * pull + 0.9 * Math.sin(e.phase * 0.7 + depth * 0.42 + k) * (depth / 12);
                if (Math.abs(v - cx) < 0.6) return glyph("()|:", P.arm, 0.85 * (1 - depth / 16), 0.8);
            }
            return false;
        },
    },
    {
        id: "dragonflies",
        label: "Dragonfly",
        swatch: [50, 220, 120],
        radius: 13,
        count: 7,
        speed: 10,
        turn: 1.8,
        phaseRate: 38,
        mode: "wander",
        hoverShy: true,
        retarget: [1.6, 4.5],
        direction: 60,
        spread: 0.4,
        trail: { chars: ".·", color: [120, 230, 170], life: 0.9, at: [[-12, 0]] },
        variants: [
            { body: [50, 220, 120], band: [24, 118, 90], eye: [30, 150, 110] },
            { body: [56, 200, 150], band: [20, 96, 80], eye: [24, 130, 100] },
            { body: [62, 170, 255], band: [24, 70, 150], eye: [40, 110, 200] },
        ],
        prep(e, sway, t) {
            e.beat = 0.8 + 0.2 * Math.cos(e.phase);
            const dart = 0.5 + 0.5 * Math.sin(t * 1.3 + e.seed * 9);
            e.speedMod = 0.12 + 1.7 * dart * dart;
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            if (ell(u, v, 2.6, 0, 1.0, 1.5) < 1) return av > 0.5 ? hit(P.eye) : hit(P.body, 1, 0, 0.8);
            if (ell(u, v, 0.4, 0, 1.9, 1.15) < 1) return hit(P.body, 1, 0.2, 0.9);
            if (u < -1 && u > -12.5 && av < (u > -3 ? 0.62 : 0.5)) {
                return hit(((-u * 0.75) | 0) & 1 ? P.band : P.body, 1, 0.15);
            }
            if (av > 0.6) {
                const w = (av - 0.6) / e.beat;
                for (let k = 0; k < 2; k++) {
                    const base = k ? -0.3 : 1.1;
                    const tilt = k ? -0.12 : 0.22;
                    const len = k ? 5.8 : 6.4;
                    const perp = u - base - tilt * w;
                    const d = sq((w - len * 0.5 - 0.2) / (len * 0.55)) + sq(perp / 1.15);
                    if (d < 1) {
                        if (w > len * 0.86 && Math.abs(perp) < 0.6) return hit([70, 84, 98], 0.9);
                        return hit([196, 232, 255], d > 0.6 ? 0.55 : 0.38);
                    }
                }
            }
            return false;
        },
    },
    {
        id: "frogs",
        label: "Frog",
        swatch: [104, 184, 76],
        radius: 11,
        count: 10,
        speed: 5.0,
        turn: 1.1,
        phaseRate: 3.2,
        mode: "wander",
        rippleChars: "o°",
        retarget: [3, 7],
        direction: 0,
        spread: 0.7,
        trail: { chars: "o°.", color: [120, 190, 150], life: 1.5, at: [[-6, 0]] },
        variants: [
            { skin: [104, 184, 76], spot: [52, 110, 40], eye: [196, 224, 112] },
            { skin: [150, 170, 70], spot: [82, 96, 36], eye: [214, 214, 120] },
            { skin: [72, 170, 130], spot: [30, 100, 80], eye: [170, 226, 160] },
        ],
        prep(e) {
            const s = Math.max(0, Math.sin(e.phase));
            e.ext = 0.5 + 0.5 * Math.sin(e.phase - 0.5);
            e.speedMod = 0.08 + 2.6 * s * s * s;
        },
        onScare(e) {
            // kick off a leap immediately
            e.phase = Math.floor(e.phase / TAU) * TAU + TAU + 0.05;
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            if (ell(u, av, 3.1, 1.85, 1.0, 1.0) < 1) {
                if (ell(u, av, 3.25, 2.0, 0.48, 0.48) < 1) return hit([16, 22, 16]);
                return hit(P.eye);
            }
            const rv = 3.0 * (1 - 0.28 * Math.max(0, (u - 0.4) / 4.6));
            if (ell(u, v, 0.4, 0, 4.6, rv) < 1) {
                if (vnoise(u * 0.55 + 4, v * 0.55, e.seed) > 0.68) return hit(P.spot);
                return hit(P.skin, 1, 0.15, av < 0.6 ? 1.08 : 1);
            }
            const x = e.ext;
            const kx = lerp(-1.2, -5.2, x);
            const ky = lerp(4.8, 3.4, x);
            const fx = lerp(-4.4, -9.8, x);
            const fy = lerp(4.6, 2.9, x);
            if (segDist(u, av, -2.6, 2.0, kx, ky) < 0.95 || segDist(u, av, kx, ky, fx, fy) < 0.7) return hit(P.skin, 1, 0, 0.84);
            if (ell(u, av, fx - 0.6, fy, 1.3, 1.1) < 1) return hit(P.skin, 0.9, 0, 0.72);
            const hx = lerp(3.8, 3.2, x);
            const hy = lerp(4.2, 4.4, x);
            if (segDist(u, av, 2.0, 2.3, hx, hy) < 0.55) return hit(P.skin, 1, 0, 0.84);
            return false;
        },
    },
    {
        id: "cranes",
        label: "Crane",
        swatch: [214, 220, 238],
        scale: 1.15,
        radius: 15,
        count: 8,
        speed: 5.5,
        turn: 0.5,
        phaseRate: 3.4,
        mode: "flow",
        // Ghost flock: cranes share one heading and never flee — the ones
        // inside the chat column dissolve on send, the rest slip
        // underneath it and reappear on the far side.
        zoneGhost: true,
        direction: 315,
        spread: 0.12,
        trail: { chars: "'`.", color: [190, 200, 225], life: 1.0, at: [[-9, 0]] },
        variants: [
            { white: [226, 230, 240], black: [44, 46, 54], feather: [78, 82, 96], crown: [222, 42, 42] },
            { white: [214, 220, 238], black: [50, 54, 62], feather: [88, 92, 106], crown: [210, 52, 52] },
            { white: [172, 180, 196], black: [64, 68, 78], feather: [98, 104, 120], crown: [200, 56, 56] },
        ],
        prep(e) {
            e.f = 0.55 + 0.45 * Math.cos(e.phase);
            e.span = 3.5 + 9.5 * e.f;
        },
        wobble(e, t) {
            return 0.08 * Math.sin(t * 0.5 + e.seed * 2);
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            if (u > 9.0 && u < 10.8 && av < 0.34) return hit([196, 186, 136]);
            if (ell(u, v, 8.3, 0, 0.95, 0.78) < 1) return u > 8.3 && av < 0.42 ? hit(P.crown) : hit(P.black);
            if (u > 2.3 && u <= 8.3 && av < 0.5) return hit(u > 4.6 ? P.black : P.white);
            if (ell(u, v, -1, 0, 3.8, 1.45) < 1) return hit(P.white, 1, 0.1);
            if (u < -4.4 && u > -6.0 && av < 0.9) return hit(P.black);
            if (u <= -5.6 && u > -10.5 && Math.abs(av - 0.45) < 0.32) return glyph(":|", [130, 130, 136], 0.8);
            if (av >= 1.1 && av < 1.1 + e.span) {
                const w = av - 1.1;
                const s = w / e.span;
                const uf = 1.5 - 1.7 * s - (s > 0.82 ? sq((s - 0.82) * 9) * 0.5 : 0);
                const ub = -2.5 - 1.0 * s + (s > 0.74 ? sq((s - 0.74) * 6.5) : 0);
                if (u < uf && u > ub) {
                    if (u - ub < 0.55 && ((w * 1.4) | 0) & 1) return false;
                    const shade = 0.72 + 0.28 * e.f;
                    if (s > 0.84 || (s < 0.74 && u - ub < (uf - ub) * 0.4)) return hit(P.feather, 1, 0, shade);
                    return hit(P.white, 1, 0.1, shade);
                }
            }
            return false;
        },
    },
    {
        id: "crabs",
        label: "Crab",
        swatch: [204, 82, 52],
        scale: 1.2,
        radius: 11,
        count: 10,
        speed: 4.5,
        turn: 1.1,
        phaseRate: 14,
        mode: "wander",
        hoverShy: true,
        rippleChars: ":.",
        retarget: [3, 8],
        direction: 90,
        spread: 0.7,
        facing: Math.PI / 2,
        trail: { chars: ":.;", color: [200, 160, 120], life: 1.6, at: [[0, -5], [0, 5]] },
        variants: [
            { shell: [204, 82, 52], dark: [120, 40, 26], claw: [226, 110, 70] },
            { shell: [226, 124, 48], dark: [140, 64, 26], claw: [240, 150, 80] },
            { shell: [170, 56, 50], dark: [96, 28, 26], claw: [200, 84, 70] },
        ],
        prep(e, sway, t) {
            const walk = 0.5 + 0.5 * Math.sin(t * 0.7 + e.seed * 11);
            e.walk = e.scared > 0 ? 1 : walk > 0.3 ? walk : 0;
            e.speedMod = 1.3 * e.walk;
            e.phaseMod = e.walk;
            e.open = 0.5 + 0.5 * Math.sin(t * 1.7 + e.seed * 4);
        },
        sample(u, v, e) {
            const av = Math.abs(v);
            const P = e.pal;
            const d = ell(u, v, 0, 0, 3.0, 5.0);
            if (d < 1 && u < 3.0) {
                if (vnoise(u * 0.7, v * 0.7 + 5, e.seed) > 0.72) return hit(P.dark);
                if (d > 0.75) return hit(mix(P.shell, P.dark, 0.45));
                return hit(P.shell, 1, 0.15, u > 1 && av < 2 ? 1.15 : 1);
            }
            if (u >= 3.0 && u < 4.4 && Math.abs(av - 1.3) < 0.4) return u > 3.8 ? hit([20, 20, 20]) : hit(P.dark);
            if (segDist(u, av, 2.2, 3.0, 4.2, 4.0) < 0.7) return hit(P.claw, 1, 0, 0.9);
            if (ell(u, av, 5.6, 4.1, 1.9, 1.5) < 1) {
                if (u > 5.9 && Math.abs(av - 4.1) < 0.5 * e.open) return false;
                return hit(P.claw, 1, 0.2);
            }
            const side = v > 0 ? 0 : Math.PI;
            for (let i = 0; i < 4; i++) {
                const ub = 1.0 - i * 1.2;
                const ab = 4.5 - Math.abs(i - 1.5) * 0.2;
                const jig = 0.6 * Math.sin(e.phase + i * 1.9 + side);
                const ku = ub * 1.3 + 0.3 + jig * 0.5;
                const ut = ub * 1.85 - 0.6 + jig;
                if (segDist(u, av, ub, ab, ku, 7.3) < 0.5) return hit(P.shell, 1, 0, 0.85);
                if (segDist(u, av, ku, 7.3, ut, 9.8) < 0.45) return hit(P.dark, 1, 0, 1.15);
            }
            return false;
        },
    },
];

const ANIMAL_BY_ID = Object.fromEntries(ANIMALS.map((a) => [a.id, a]));

// Species picker: one animal at a time — a mixed school was unreadable.
// Persisted in localStorage; Settings dispatches SPECIES_EVENT on change
// and every mounted engine (chat layer + overlay clones) follows live.
const SPECIES_KEY = "auralyne_wildlife";
const SPECIES_EVENT = "auralyne:wildlife-species";
// accent: signature color applied to the app's --accent while the species
// is selected (Off restores the theme default). Colors mirror each animal's
// `swatch` in the source repo (Ascii-Animals-extension/newtab.js); cranes
// use their crown red since the crane swatch is near-white.
const SPECIES = [
    { id: "butterflies", share: 1.0, accent: "#3287ff" },
    { id: "koi", share: 1.0, accent: "#f4c42c" },
    { id: "dragonflies", share: 1.0, accent: "#32dc78" },
    { id: "frogs", share: 1.0, accent: "#68b84c" },
    { id: "jellyfish", share: 1.0, accent: "#e838b6" },
    { id: "cranes", share: 1.0, accent: "#de2a2a" },
    { id: "crabs", share: 1.0, accent: "#cc5234" },
];

function storedSpecies() {
    try {
        const v = localStorage.getItem(SPECIES_KEY);
        if (v === "off") return "off";
        if (SPECIES.some((s) => s.id === v)) return v;
    } catch (_) { /* storage unavailable */ }
    return "butterflies";
}

function mixFor(species) {
    if (species === "off") return [];
    const s = SPECIES.find((x) => x.id === species);
    return s && ANIMAL_BY_ID[s.id] ? [{ A: ANIMAL_BY_ID[s.id], share: s.share }] : [];
}

function hexToRgba(hex, alpha) {
    const n = parseInt(hex.slice(1), 16);
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${alpha})`;
}

// Push the selected species' signature color onto the app accent. "off"
// (or an unknown id) removes the override so the theme default returns.
function applyWildlifeAccent() {
    const root = document.documentElement;
    if (!root) return;
    const species = storedSpecies();
    const s = SPECIES.find((x) => x.id === species);
    if (!s) {
        root.style.removeProperty("--accent");
        root.style.removeProperty("--accent-subtle");
        return;
    }
    const subtleAlpha = isLightTheme() ? 0.20 : 0.15;
    root.style.setProperty("--accent", s.accent);
    root.style.setProperty("--accent-subtle", hexToRgba(s.accent, subtleAlpha));
}

function setWildlifeSpecies(id) {
    const valid = id === "off" || SPECIES.some((s) => s.id === id);
    if (!valid) return;
    try { localStorage.setItem(SPECIES_KEY, id); } catch (_) { /* ignore */ }
    // Hide the dedicated layer outright when fauna is off.
    document.querySelectorAll(".wildlife-layer").forEach((el) =>
        el.classList.toggle("wildlife-off", id === "off"));
    applyWildlifeAccent();
    window.dispatchEvent(new CustomEvent(SPECIES_EVENT, { detail: id }));
}

function currentSpecies() {
    return storedSpecies();
}

export { ANIMALS, ANIMAL_BY_ID, SPECIES_KEY, SPECIES_EVENT, SPECIES, storedSpecies, mixFor, applyWildlifeAccent, setWildlifeSpecies, currentSpecies };
