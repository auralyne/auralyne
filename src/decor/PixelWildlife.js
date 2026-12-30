// PixelWildlife - ambient pixel-fauna layer for Auralyne.
// Ported from the "ASCII Animals" new-tab engine: animals are procedural
// shapes sampled onto a coarse cell grid — solid parts become tinted square
// cells, wispy parts (tentacles, antennae) become monospace glyphs, and
// fading ASCII trails are left behind as they swim.
// Differences vs. the original: mixed-species ecosystem (no picker UI),
// transparent background (composited over the CSS pixel decor), theme-aware
// grid lines, and auto-pause when the host layer is hidden.
"use strict";

import { TAU, WHITE, angleDiff, clamp, currentTheme, glyph, hash2, isLightTheme, lerp, mix, out, pick, rand } from './wildlife/math.js';
import { ANIMAL_BY_ID, SPECIES, SPECIES_EVENT, applyWildlifeAccent, currentSpecies, mixFor, setWildlifeSpecies } from './wildlife/species.js';
import { CONFIG } from './wildlife/config.js';
import { WILDLIFE_SPECIES, speciesPreviewDataURL } from './wildlife/preview.js';


/* =========================================================================
   Renderer — one engine instance per canvas host (chat layer + overlays).
   ========================================================================= */

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

// One shared scene for the whole app: the chat layer, overlay clones and
// the onboarding preview all adopt the same live canvases instead of each
// spawning an independent simulation (which is what made the animals
// "reset" on every panel open / onboarding finish).
let wildlifeShared = null;

function mountWildlife(host) {
    if (!host) return null;

    if (wildlifeShared && !wildlifeShared.destroyed()) {
        wildlifeShared.adopt(host);
        return wildlifeShared.handle;
    }

    const world = document.createElement("canvas");
    world.className = "pixel-wildlife-canvas pixel-wildlife-main";
    world.setAttribute("aria-hidden", "true");
    const bokehCanvas = document.createElement("canvas");
    bokehCanvas.className = "pixel-wildlife-canvas pixel-wildlife-bokeh";
    bokehCanvas.setAttribute("aria-hidden", "true");
    // z-index 1: above the pixel sky/bands/floor (z-auto) and, inside
    // .app-background clones, above the opaque ambient field (z-1, earlier
    // in DOM order) while staying under the veil (z-2) and leaf scene (z-3).
    host.appendChild(bokehCanvas);
    host.appendChild(world);

    const ctx = world.getContext("2d", { alpha: true });
    const bctx = bokehCanvas.getContext("2d");

    // Reflect a persisted "off" choice on the dedicated layer at mount,
    // and re-apply the persisted species accent (survives restarts).
    document.querySelector(".wildlife-layer")
        ?.classList.toggle("wildlife-off", currentSpecies() === "off");
    applyWildlifeAccent();

    const R = {
        dpr: 1, W: 0, H: 0,
        cell: 9, cols: 0, rows: 0, line: 1,
        lo: document.createElement("canvas"),
        loCtx: null, img: null, buf: null,
        slo: document.createElement("canvas"),
        sloCtx: null, simg: null,
        blo: document.createElement("canvas"),
        bloCtx: null, bimg: null, bbuf: null,
        overlay: document.createElement("canvas"),
        occ: null, tLife: null, tChar: null, tCol: null, tDecay: null,
        font: "",
        gridTheme: "",
    };
    R.loCtx = R.lo.getContext("2d");
    R.sloCtx = R.slo.getContext("2d");
    R.bloCtx = R.blo.getContext("2d");

    let mix = mixFor(currentSpecies());
    const onSpeciesEvent = (ev) => {
        mix = mixFor(ev.detail);
        // Fade out animals of species no longer selected.
        for (const e of entities.concat(bokehs)) {
            if (!mix.some((m) => m.A === e.A)) e.leaving = true;
        }
        syncPopulation();
    };
    window.addEventListener(SPECIES_EVENT, onSpeciesEvent);

    let entities = [];
    let bokehs = [];
    let foods = [];
    let ripples = [];
    let seedCounter = 1;
    let simTime = 0;
    const pointer = { x: -1e9, y: -1e9, active: false };
    let rafId = 0;
    let destroyed = false;
    let frameCost = 0;
    let throttled = false;
    let last = 0;

    // ---- Chat-zone flee -------------------------------------------------
    // When a message is sent, every animal inside the chat column scatters
    // outward on curved paths, then keeps a permanent soft repulsion so it
    // cannot drift back in.
    let chatZone = null; // {x,y,w,h} in host pixel space
    let fleePending = 0; // simTime deadline to (re)apply flee once zone exists
    const CHAT_FLEE_SECS = 7;
    // The chat column only exists once the conversation view is up — the
    // welcome screen's .chat-area spans the whole window, so the rect is
    // re-read every frame while any animal is shy/fleeing.

    function chatZoneRect() {
        // During onboarding the app is mounted but hidden — its layout
        // rects still resolve, which would shoo the preview animals away
        // from a phantom chat column.
        if (document.documentElement.classList.contains('onb-active')) return null;
        // The chat column = union of the message layout AND the composer
        // bar (a sibling of .conversation-layout, not a child) — animals
        // hovering over the input still read as "inside the chat".
        const els = [
            document.querySelector(".conversation-layout"),
            // .input-bar, not .conversation-input-container: the latter is
            // width:100% while the visible bar is the centered child.
            document.querySelector(".conversation-input-container .input-bar"),
        ].filter(Boolean);
        if (!els.length) return null;
        let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
        for (const el of els) {
            const r = el.getBoundingClientRect();
            if (r.width < 4 || r.height < 4) continue;
            x0 = Math.min(x0, r.left); y0 = Math.min(y0, r.top);
            x1 = Math.max(x1, r.right); y1 = Math.max(y1, r.bottom);
        }
        if (!isFinite(x0)) return null;
        const z = {
            x: (x0 - R.hostLeft) * R.dpr,
            y: (y0 - R.hostTop) * R.dpr,
            w: (x1 - x0) * R.dpr,
            h: (y1 - y0) * R.dpr,
        };
        // Welcome state: .chat-area spans the whole window — there is no
        // column to flee from, so treat it as no zone.
        if (z.w > R.W * 0.9 && z.h > R.H * 0.9) return null;
        return z;
    }

    function markFleeing() {
        const z = chatZone;
        if (!z) return;
        const t = simTime;
        // Bokeh animals get the exact same treatment — big background
        // creatures flee/dissolve too, not just the foreground ones.
        for (const e of entities.concat(bokehs)) {
            if (e.leaving) continue;
            if (e.A.zoneGhost) {
                // Ghost cranes never flee — crossing the column is a
                // positional dissolve (see step), not a scatter.
                continue;
            }
            e.fleeUntil = t + CHAT_FLEE_SECS * rand(0.8, 1.25);
            e.chatShy = true;
            e.fleeSeed = rand(0, TAU);
            // Kick the heading away from the zone center immediately.
            const kx = e.x - z.cx;
            const ky = e.y - z.cy;
            const kd = Math.hypot(kx, ky) || 1;
            e.scareX = kx / kd;
            e.scareY = ky / kd;
            e.scared = Math.max(e.scared, 0.8);
        }
    }

    function onChatSent() {
        const z = chatZoneRect();
        if (z) {
            z.cx = z.x + z.w / 2;
            z.cy = z.y + z.h / 2;
            chatZone = z;
            markFleeing();
        } else {
            // Send can land during the welcome->conversation fade before
            // the layout has a rect — retry from step() for a few seconds.
            fleePending = simTime + 4;
        }
    }
    window.addEventListener("auralyne:message-sent", onChatSent);

    function scaleFor(e) {
        const far = 1 - CONFIG.depth * 0.62;
        return CONFIG.size * (e.A.scale || 1) * lerp(far, 1.12, e.z) * (e.bokeh ? 1.7 : 1);
    }

    function makeEntity(A, opts = {}) {
        const tune = { direction: A.direction, spread: A.spread };
        const dirRad = ((tune.direction - 90) * Math.PI) / 180;
        // Once a chat column exists, newcomers are chat-shy from birth and
        // prefer spawning outside it — no post-send respawn may appear
        // inside the zone.
        let sx = opts.x, sy = opts.y;
        if (chatZone && sx === undefined) {
            for (let i = 0; i < 6; i++) {
                const px = rand(0, R.W), py = rand(0, R.H);
                if (px < chatZone.x || px > chatZone.x + chatZone.w ||
                    py < chatZone.y || py > chatZone.y + chatZone.h) { sx = px; sy = py; break; }
            }
        }
        const e = {
            A,
            x: sx ?? rand(0, R.W),
            y: sy ?? rand(0, R.H),
            z: opts.z ?? Math.pow(Math.random(), 0.85),
            seed: (seedCounter++ * 2654435761) >>> 16,
            pal: pick(A.variants),
            phase: rand(0, TAU),
            rateMul: rand(0.85, 1.15),
            speedMul: rand(0.75, 1.25),
            baseOff: rand(-1, 1),
            heading: 0,
            target: 0,
            retargetAt: 0,
            fade: opts.fade ?? 0,
            leaving: false,
            bokeh: !!opts.bokeh,
            speedMod: 1,
            phaseMod: 1,
            lastTrail: -1,
            trailFlip: 0,
            scared: 0,
            scareX: 0,
            scareY: 0,
            chatShy: !!chatZone && !A.zoneGhost,
            fleeUntil: chatZone && !A.zoneGhost ? simTime + CHAT_FLEE_SECS : undefined,
            fleeSeed: rand(0, TAU),
            ghost: 1,
        };
        // A ghost spawning inside the column starts dissolved — no flash.
        if (A.zoneGhost && chatZone &&
            e.x > chatZone.x && e.x < chatZone.x + chatZone.w &&
            e.y > chatZone.y && e.y < chatZone.y + chatZone.h) {
            e.ghost = 0;
        }
        e.heading = e.target = dirRad + (A.mode === "flow" ? e.baseOff * Math.PI * tune.spread * 0.35 : rand(-1, 1) * Math.PI * tune.spread);
        return e;
    }

    function desiredCount(A) {
        const area = (window.innerWidth * window.innerHeight) / (1440 * 900);
        const m = mix.find((x) => x.A === A);
        const base = m ? A.count * m.share : A.count;
        const n = Math.max(1, Math.round(base * CONFIG.density * clamp(area, 0.35, 2.2)));
        // Small species stay subtle — hard cap of 13. Cranes (the big
        // background birds) are exempt: fewer, larger, calmer.
        return A.id === "cranes" ? n : Math.min(13, n);
    }

    function syncPopulation() {
        for (const { A } of mix) {
            const live = entities.filter((e) => !e.leaving && e.A === A);
            const want = desiredCount(A);
            if (live.length < want) {
                for (let i = live.length; i < want; i++) entities.push(makeEntity(A));
            } else if (live.length > want) {
                live.slice(want).forEach((e) => (e.leaving = true));
            }
        }
        const bWant = mix.length && CONFIG.bokeh && !reducedMotion.matches ? 2 : 0;
        const liveB = bokehs.filter((b) => !b.leaving);
        if (liveB.length > bWant) liveB.slice(bWant).forEach((b) => (b.leaving = true));
        for (let i = liveB.length; i < bWant; i++) {
            bokehs.push(makeEntity(pick(mix).A, { bokeh: true, z: 1 }));
        }
    }

    function addRipple(x, y, opts = {}) {
        ripples.push({ x, y, age: 0, dur: opts.dur ?? 0.9, maxR: opts.maxR ?? 6, chars: opts.chars ?? "·", color: opts.color ?? [200, 210, 230] });
        if (ripples.length > 24) ripples.shift();
    }

    const INTERACTIVE = "button, a, input, textarea, select, label, [contenteditable='true'], [role='button'], [role='slider'], [role='switch'], .ws-modal, .skill-menu";

    function tap(x, y) {
        const reach = 220 * R.dpr;
        const A0 = mix[0] && mix[0].A;
        const sw = A0 && A0.swatch ? A0.swatch : [200, 210, 230];
        const pale = [lerp(sw[0], WHITE[0], 0.55), lerp(sw[1], WHITE[1], 0.55), lerp(sw[2], WHITE[2], 0.55)];
        // Only feeding species (koi) drop pellets — every other tap just
        // startles the animals with a single ripple, like the source repo.
        if (A0 && A0.feeds) {
            const n = 6 + ((Math.random() * 4) | 0);
            for (let i = 0; i < n; i++) {
                const a = rand(0, TAU);
                const r = Math.sqrt(Math.random()) * 2.6 * R.cell;
                const s = rand(0.3, 1.2) * R.cell;
                foods.push({ x: x + Math.cos(a) * r, y: y + Math.sin(a) * r, vx: Math.cos(a) * s, vy: Math.sin(a) * s, age: 0, life: rand(14, 18), tint: rand(0.85, 1.12) });
            }
            while (foods.length > 80) foods.shift();
            addRipple(x, y, { dur: 1.3, maxR: 7, chars: "~", color: [150, 185, 220] });
            return;
        }
        for (const e of entities) {
            if (e.leaving || e.bokeh) continue;
            const dx = e.x - x;
            const dy = e.y - y;
            const d = Math.hypot(dx, dy) || 1;
            const lim = reach + e.A.radius * scaleFor(e) * R.cell;
            if (d > lim) continue;
            const s = 0.45 + 0.55 * (1 - d / lim);
            e.scared = Math.max(e.scared, s);
            e.scareX = dx / d;
            e.scareY = dy / d;
            if (e.A.onScare) e.A.onScare(e);
        }
        addRipple(x, y, { dur: 0.75, maxR: Math.max(4, (reach / R.cell) * 0.45), chars: (A0 && A0.rippleChars) || "·", color: pale });
    }

    function onPointerDown(ev) {
        if (ev.button !== 0 || !ev.isPrimary) return;
        if (ev.target && ev.target.closest && ev.target.closest(INTERACTIVE)) return;
        tap((ev.clientX - R.hostLeft) * R.dpr, (ev.clientY - R.hostTop) * R.dpr);
    }
    function onPointerMove(ev) {
        pointer.x = (ev.clientX - R.hostLeft) * R.dpr;
        pointer.y = (ev.clientY - R.hostTop) * R.dpr;
        pointer.active = true;
    }
    function onPointerLeave() { pointer.active = false; }

    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("pointermove", onPointerMove);
    document.addEventListener("pointerleave", onPointerLeave);
    window.addEventListener("blur", onPointerLeave);
    // Coalesce resize storms: a window drag fires dozens of events per
    // second — one relayout per animation frame is enough and avoids
    // reallocating every buffer on each event.
    let resizeQueued = false;
    function scheduleResize() {
        if (resizeQueued || destroyed) return;
        resizeQueued = true;
        requestAnimationFrame(() => { resizeQueued = false; resize(); });
    }
    window.addEventListener("resize", scheduleResize);
    // The clone host resizes when the sidebar mode changes (--sidebar-w)
    // without a window resize event.
    const hostObserver = typeof ResizeObserver === "function"
        ? new ResizeObserver(() => scheduleResize())
        : null;
    if (hostObserver) hostObserver.observe(host);

    // Move the live canvases into a different host: appendChild reparents
    // them wholesale, so positions, trails and motion carry over untouched.
    // resize() then rescales entity coordinates into the new canvas space.
    function adopt(newHost) {
        if (!newHost || destroyed) return;
        if (newHost !== host) {
            host = newHost;
            newHost.appendChild(bokehCanvas);
            newHost.appendChild(world);
            if (hostObserver) {
                hostObserver.disconnect();
                hostObserver.observe(host);
            }
        }
        scheduleResize();
    }

    function drawOverlay() {
        const o = R.overlay;
        o.width = R.W;
        o.height = R.H;
        const g = o.getContext("2d");
        g.clearRect(0, 0, R.W, R.H);
        const light = isLightTheme();
        g.fillStyle = light ? "rgba(90, 74, 44, 0.10)" : "rgba(5, 6, 9, 0.55)";
        for (let i = 0; i <= R.cols; i++) g.fillRect(i * R.cell, 0, R.line, R.H);
        for (let j = 0; j <= R.rows; j++) g.fillRect(0, j * R.cell, R.W, R.line);
    }

    function resize() {
        // Size to the HOST, not the window: the .app-background clone is
        // wider than the viewport (extends under the sidebar strip), so
        // window-sized bitmaps would stretch.
        const rect = host.getBoundingClientRect();
        const oldW = R.W, oldH = R.H;
        const oldCell = R.cell, oldCols = R.cols, oldRows = R.rows;
        R.dpr = Math.min(window.devicePixelRatio || 1, 2);
        R.W = Math.max(2, Math.round(rect.width * R.dpr));
        R.H = Math.max(2, Math.round(rect.height * R.dpr));
        R.hostLeft = rect.left;
        R.hostTop = rect.top;
        R.cell = Math.max(4, Math.round(CONFIG.cell * R.dpr));
        R.line = Math.max(1, Math.round(R.dpr));
        R.cols = Math.ceil(R.W / R.cell) + 1;
        R.rows = Math.ceil(R.H / R.cell) + 1;

        // Mobile scroll fires resize events in bursts (URL bar collapse)
        // while the host size is unchanged — skip the full buffer realloc
        // and entity rescale when the grid is identical.
        if (R.W === oldW && R.H === oldH && R.cell === oldCell && R.cols === oldCols && R.rows === oldRows) {
            return;
        }

        for (const c of [world, bokehCanvas]) {
            c.width = R.W;
            c.height = R.H;
        }

        R.lo.width = R.blo.width = R.slo.width = R.cols;
        R.lo.height = R.blo.height = R.slo.height = R.rows;
        R.img = R.loCtx.createImageData(R.cols, R.rows);
        R.buf = new Uint32Array(R.img.data.buffer);
        R.simg = R.sloCtx.createImageData(R.cols, R.rows);
        R.bimg = R.bloCtx.createImageData(R.cols, R.rows);
        R.bbuf = new Uint32Array(R.bimg.data.buffer);

        const n = R.cols * R.rows;
        R.occ = new Int16Array(n);
        R.tLife = new Float32Array(n);
        R.tChar = new Uint16Array(n);
        R.tCol = new Uint8Array(n * 3);
        R.tDecay = new Float32Array(n);

        R.font = `600 ${Math.round(R.cell * 1.02)}px ui-monospace, "Cascadia Mono", Consolas, monospace`;
        R.gridTheme = currentTheme();
        drawOverlay();

        // Rescale entity positions into the new canvas: without this every
        // animal near an edge wrap-teleports (or clamps) mid-drag, which
        // reads as the whole scene flickering while the window resizes.
        if (oldW > 2 && oldH > 2 && (oldW !== R.W || oldH !== R.H)) {
            const sx = R.W / oldW, sy = R.H / oldH;
            for (const e of entities.concat(bokehs)) {
                e.x *= sx; e.y *= sy;
                if (e.fleeGoal) { e.fleeGoal.x *= sx; e.fleeGoal.y *= sy; }
            }
        }
        // No syncPopulation() here: step() already reconciles the count
        // twice a second, and mass spawn/despawn on every drag frame was
        // the main source of the resize flicker.
    }

    let lastPopSync = 0;

    function step(dt) {
        const motion = reducedMotion.matches ? 0.3 : 1;
        const sp = CONFIG.speed * motion;
        simTime += dt * motion;
        const t = simTime;
        // Population upkeep used to run only on resize/species change —
        // dissolved or faded animals never came back. Cheap enough to
        // run twice a second.
        if (t - lastPopSync > 0.5) { lastPopSync = t; syncPopulation(); }
        const all = entities.concat(bokehs);
        const reachPx = 220 * R.dpr;
        const CORNERS = [[0, 0], [R.W, 0], [0, R.H], [R.W, R.H]];

        // Refresh the zone rect while the flee is relevant — but NEVER
        // clear it once known: the layout can lose its rect during state
        // transitions, and dropping chatZone would switch off the whole
        // shy repulsion and let animals drift back inside.
        if (chatZone || entities.some((e) => e.chatShy || e.A.zoneGhost) ||
            bokehs.some((e) => e.chatShy || e.A.zoneGhost) || fleePending > t) {
            const zr = chatZoneRect();
            if (zr) {
                chatZone = { ...zr, cx: zr.x + zr.w / 2, cy: zr.y + zr.h / 2 };
                if (fleePending > t) { fleePending = 0; markFleeing(); }
            }
        }

        for (const f of foods) {
            f.age += dt;
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            f.vx *= Math.pow(0.12, dt);
            f.vy *= Math.pow(0.12, dt);
        }
        for (let i = foods.length - 1; i >= 0; i--) if (foods[i].age > foods[i].life || foods[i].eaten) foods.splice(i, 1);

        for (const r of ripples) r.age += dt;
        while (ripples.length && ripples[0].age > ripples[0].dur) ripples.shift();

        for (const e of all) {
            const A = e.A;
            const tune = { direction: A.direction, spread: A.spread };
            const dirRad = ((tune.direction - 90) * Math.PI) / 180;

            e.fade = e.leaving ? Math.max(0, e.fade - dt / 0.6) : Math.min(1, e.fade + dt / 0.9);
            if (e.scared > 0) e.scared = Math.max(0, e.scared - dt / 1.4);
            const scare = e.scared;

            e.speedMod = 1;
            e.phaseMod = 1;
            A.prep(e, CONFIG.sway, t);
            if (scare > 0) {
                e.speedMod = Math.max(e.speedMod, 0.9);
                e.phaseMod = Math.max(e.phaseMod, 1) * (1 + scare * 1.6);
            }
            e.phase += dt * A.phaseRate * e.rateMul * e.phaseMod * (0.55 + 0.45 * sp);

            if (A.mode === "flow") {
                e.target = dirRad + e.baseOff * Math.PI * tune.spread * 0.35 + (A.wobble ? A.wobble(e, t) * (0.4 + CONFIG.sway * 1.2) : 0);
            } else if (t >= e.retargetAt) {
                // Gentle course corrections around the preferred direction
                // instead of snapping to a random heading — glides like the
                // flow species rather than spinning in place.
                const pull = angleDiff(dirRad, e.heading) * 0.45;
                e.target = e.heading + pull + rand(-1, 1) * Math.PI * tune.spread * 0.55;
                e.retargetAt = t + rand(A.retarget[0], A.retarget[1]);
            }
            // Chat-shy animals permanently bias their course away from the
            // message column — structural guarantee they never drift back in.
            if (e.chatShy && chatZone) {
                // Only bias while inside/near the exclusion bubble — applied
                // globally it herded edge animals INTO the walls ("away from
                // zone" at the left rim points at the left wall).
                const qx = Math.max(chatZone.x - e.x, 0, e.x - (chatZone.x + chatZone.w));
                const qy = Math.max(chatZone.y - e.y, 0, e.y - (chatZone.y + chatZone.h));
                const qd = Math.hypot(qx, qy);
                const qrange = 340 * R.dpr;
                if (qd < qrange) {
                    const ax = e.x - chatZone.cx;
                    const ay = e.y - chatZone.cy;
                    const al = Math.hypot(ax, ay);
                    if (al > 1) {
                        const away = Math.atan2(ay, ax);
                        const bw = 0.12 * clamp(1 - qd / qrange, 0.15, 1);
                        e.target += angleDiff(away, e.target) * bw;
                    }
                }
            }

            let dx = Math.cos(e.target);
            let dy = Math.sin(e.target);
            const k = scaleFor(e);
            const reach = A.radius * k * R.cell;
            let boost = 1;
            let turnMul = 1;
            let crowd = 1.1;
            let fleeingNow = false;
            // Chat-shy animals cluster at the screen edges where the zone
            // repulsion parks them — full separation there creates a
            // tangential vortex (the 360 spin). They barely jostle instead.
            if (e.chatShy) crowd = 0.15;

            if (A.feeds && foods.length && !e.bokeh && !e.leaving) {
                const hx = e.x + Math.cos(e.heading) * 6.5 * k * R.cell;
                const hy = e.y + Math.sin(e.heading) * 6.5 * k * R.cell;
                const sense = reachPx * 2.6;
                let best = null;
                let bestD = sense;
                for (const f of foods) {
                    if (f.eaten) continue;
                    const d = Math.hypot(f.x - hx, f.y - hy);
                    if (d < bestD) { bestD = d; best = f; }
                }
                if (best) {
                    const close = clamp(1 - bestD / reachPx, 0, 1);
                    const far = bestD > reachPx;
                    const fx = (best.x - hx) / (bestD || 1);
                    const fy = (best.y - hy) / (bestD || 1);
                    const pull = far ? 2.2 : 3 + 5 * close;
                    dx += fx * pull;
                    dy += fy * pull;
                    boost = far ? 3.2 : 3.6 + 3.0 * close;
                    turnMul = far ? 2.2 : 2.6 + 3.5 * close;
                    crowd = far ? 0.8 : 0.35;
                    if (bestD < 3.5 * k * R.cell) boost *= 0.45;
                    if (bestD < (1.3 * k + 0.8) * R.cell && best.age > 0.4 && t >= (e.nextBite || 0)) {
                        best.eaten = true;
                        e.nextBite = t + rand(0.5, 0.9);
                        addRipple(best.x, best.y, { dur: 0.7, maxR: 2.5, chars: "°", color: [170, 200, 230] });
                        e.retargetAt = t + rand(0.4, 1.4);
                    }
                }
            }

            if (!e.bokeh) {
                for (const o of entities) {
                    if (o === e || o.leaving || Math.abs(o.z - e.z) > 0.35) continue;
                    const ox = e.x - o.x;
                    const oy = e.y - o.y;
                    const d = Math.hypot(ox, oy);
                    const lim = (reach + o.A.radius * scaleFor(o) * R.cell) * 0.75;
                    if (d > 0 && d < lim) {
                        const w = (1 - d / lim) * crowd;
                        dx += (ox / d) * w;
                        dy += (oy / d) * w;
                    }
                }
            }

            if (scare > 0 && !e.bokeh) {
                dx += e.scareX * 7 * scare;
                dy += e.scareY * 7 * scare;
                boost *= 1 + 2.2 * scare;
                turnMul *= 1 + 4 * scare;
            }

            if (A.hoverShy && pointer.active && !e.bokeh) {
                const px = e.x - pointer.x;
                const py = e.y - pointer.y;
                const d = Math.hypot(px, py);
                const lim = reach + 70 * R.dpr;
                if (d > 0 && d < lim) {
                    const w = (1 - d / lim) * 2.5;
                    dx += (px / d) * w;
                    dy += (py / d) * w;
                    boost *= 1 + (1 - d / lim) * 0.9;
                    turnMul *= 1.8;
                }
            }

            // ---- Chat-zone flee ------------------------------------------
            // Escape routing: each animal picks the zone exit nearest to its
            // current heading (a north-facing animal leaves through the top
            // edge, etc.) — arcs around the column, no U-turns. A wall guard
            // starts turning it away *before* it reaches the canvas edge.
            // Afterwards a permanent shy bubble keeps it from drifting back.
            // Ghost cranes dissolve crossing the chat column: fade out
            // on entry, invisible inside, re-form on exit — a portal
            // effect driven purely by position, on every pass.
            if (A.zoneGhost && chatZone) {
                const inside = e.x > chatZone.x && e.x < chatZone.x + chatZone.w &&
                               e.y > chatZone.y && e.y < chatZone.y + chatZone.h;
                const gTarget = inside ? 0 : 1;
                e.ghost = clamp(e.ghost + (gTarget > e.ghost ? dt : -dt) / 0.45, 0, 1);
            }

            if (chatZone && e.chatShy) {
                const zx = chatZone.x;
                const zy = chatZone.y;
                const zx1 = zx + chatZone.w;
                const zy1 = zy + chatZone.h;
                const inside = e.x > zx && e.x < zx1 && e.y > zy && e.y < zy1;
                // Fleeing never "times out" while still inside the column —
                // the timer only governs the approach/departure envelope.
                const fleeing = inside || (e.fleeUntil !== undefined && t < e.fleeUntil);
                // Safely clear of the column (zone + 70px margin)? Release
                // the goal BEFORE it can orbit — the exit point sits only
                // ~48px out, inside this margin, which caused spin-at-goal.
                const clearX = zx - 70 * R.dpr, clearX1 = zx1 + 70 * R.dpr;
                const clearY = zy - 70 * R.dpr, clearY1 = zy1 + 70 * R.dpr;
                const clearOfZone = !inside &&
                    (e.x < clearX || e.x > clearX1 || e.y < clearY || e.y > clearY1);
                if (clearOfZone) e.fleeGoal = null;
                if (fleeing && !clearOfZone) {
                    fleeingNow = true;
                    // Pick ONE exit per animal, once: nearest zone edge in
                    // its facing half-plane. It then flies that single
                    // heading with a gentle arc — no panicked re-picking,
                    // no spin cycle, and it resumes normal life after.
                    if (!e.fleeGoal) {
                        const M = 48 * R.dpr;
                        const ex0 = zx - M, ex1 = zx1 + M;
                        const ey0 = zy - M, ey1 = zy1 + M;
                        const hx = Math.cos(e.heading);
                        const hy = Math.sin(e.heading);
                        const cands = [
                            [ex0, clamp(e.y, ey0, ey1)],
                            [ex1, clamp(e.y, ey0, ey1)],
                            [clamp(e.x, ex0, ex1), ey0],
                            [clamp(e.x, ex0, ex1), ey1],
                        ].filter(([tx, ty]) =>
                            tx >= 8 && tx <= R.W - 8 && ty >= 8 && ty <= R.H - 8 &&
                            (tx < zx || tx > zx1 || ty < zy || ty > zy1));
                        let bx = 0, by = 0, gx = 0, gy = 0;
                        if (cands.length) {
                            let bestCost = Infinity;
                            for (const [tx, ty] of cands) {
                                const vx = tx - e.x, vy = ty - e.y;
                                const d = Math.hypot(vx, vy) || 1;
                                const align = (hx * vx + hy * vy) / d;
                                const cost = d - align * 300 * R.dpr;
                                if (cost < bestCost) { bestCost = cost; bx = vx / d; by = vy / d; gx = tx; gy = ty; }
                            }
                        } else {
                            const cx = e.x - chatZone.cx;
                            const cy = e.y - chatZone.cy;
                            const cl = Math.hypot(cx, cy) || 1;
                            bx = cx / cl; by = cy / cl;
                            gx = clamp(e.x + bx * 600 * R.dpr, 8, R.W - 8);
                            gy = clamp(e.y + by * 600 * R.dpr, 8, R.H - 8);
                        }
                        // Goal = the actual exit POINT just outside the zone
                        // (never a projected distance — a 600px ray from deep
                        // inside still lands inside the column).
                        e.fleeGoal = { x: gx, y: gy };
                    }
                    const gx = e.fleeGoal.x - e.x;
                    const gy = e.fleeGoal.y - e.y;
                    const gd = Math.hypot(gx, gy);
                    if (gd < 35 * R.dpr) {
                        e.fleeGoal = null;
                    } else {
                    const ux = gx / gd, uy = gy / gd;
                    const gw = clamp(gd / (90 * R.dpr), 0.25, 1);
                    const wob = Math.sin(t * 1.8 + e.fleeSeed) * 3 * gw;
                    dx += ux * 11 * gw - uy * wob;
                    dy += uy * 11 * gw + ux * wob;
                    boost *= 1.7;
                    // Calm escape turn: ~2.4 rad/s for everyone — decisive
                    // but no spin-out.
                    turnMul *= clamp(2.4 / Math.max(A.turn, 0.1), 1.2, 6);
                    // Arrived or safely clear -> release steering.
                    if (clearOfZone) e.fleeGoal = null;
                    // Anticipatory wall guard: repulsion ramps up over the
                    // outer 200px so the animal turns away BEFORE the edge —
                    // but never on an axis where it would fight the escape.
                    const wm = 200 * R.dpr;
                    let wvx = 0, wvy = 0;
                    if (e.x < wm) wvx = ((wm - e.x) / wm) * 20;
                    else if (e.x > R.W - wm) wvx = -((e.x - (R.W - wm)) / wm) * 20;
                    if (e.y < wm) wvy = ((wm - e.y) / wm) * 20;
                    else if (e.y > R.H - wm) wvy = -((e.y - (R.H - wm)) / wm) * 20;
                    if (wvx * ux >= 0) dx += wvx;
                    if (wvy * uy >= 0) dy += wvy;
                    }
                } else {
                    // Settled shy animals turn gently — any residual force
                    // noise at the walls reads as a calm drift, not a spin.
                    turnMul *= 0.5;
                    // Shy bubble: soft permanent repulsion so it cannot
                    // settle back inside the column.
                    const nx = clamp(e.x, zx, zx1);
                    const ny = clamp(e.y, zy, zy1);
                    const ox = e.x - nx;
                    const oy = e.y - ny;
                    const od = Math.hypot(ox, oy);
                    const range = 230 * R.dpr;
                    if (inside || od < range) {
                        let ux, uy;
                        if (od > 1) { ux = ox / od; uy = oy / od; }
                        else {
                            const cx = e.x - chatZone.cx;
                            const cy = e.y - chatZone.cy;
                            const cl = Math.hypot(cx, cy) || 1;
                            ux = cx / cl; uy = cy / cl;
                        }
                        const prox = inside ? 1 : clamp(1 - od / range, 0, 1);
                        // Weight dies smoothly to ZERO at the bubble rim:
                        // a nonzero floor kept pushing animals outward until
                        // the wall caught them, parking them on the rim where
                        // bubble-vs-wall force fighting caused the spins.
                        const w = inside ? 8 : (2 + 5 * prox) * clamp(prox * 3, 0, 1);
                        dx += ux * w;
                        dy += uy * w;
                        boost *= 1 + 0.5 * prox;
                    }
                    // Permanent soft wall for shy animals: the bubble pushes
                    // them toward the screen edges — without this they hug
                    // the border and wrap-teleport off-screen.
                    const sw = 100 * R.dpr;
                    if (e.x < sw) dx += ((sw - e.x) / sw) * 16;
                    else if (e.x > R.W - sw) dx -= ((e.x - (R.W - sw)) / sw) * 16;
                    if (e.y < sw) dy += ((sw - e.y) / sw) * 16;
                    else if (e.y > R.H - sw) dy -= ((e.y - (R.H - sw)) / sw) * 16;
                    // Corner pocket: near a canvas corner the "away from
                    // zone" course points INTO the corner while the edge
                    // walls push back — the desired heading whipsaws and
                    // the animal spins in place. Push diagonally inward so
                    // it slides along the edge toward open space instead.
                    const cm = 230 * R.dpr;
                    for (const [ccx, ccy] of CORNERS) {
                        const cdx = e.x - ccx;
                        const cdy = e.y - ccy;
                        const cd = Math.hypot(cdx, cdy);
                        if (cd > 0 && cd < cm) {
                            const cw = Math.pow((cm - cd) / cm, 0.7) * 18;
                            dx += (cdx / cd) * cw;
                            dy += (cdy / cd) * cw;
                        }
                    }
                }
            }

            let desired = Math.atan2(dy, dx);
            // Force dead-zone: where opposing shy/wall forces cancel, the
            // net vector is ~0 and atan2 flips ~180°/frame — the animal
            // spins in place. Below the threshold keep the previous desired
            // heading so it keeps flying out of the pocket instead.
            if (e.chatShy) {
                const fm = Math.hypot(dx, dy);
                if (fm < 1.4) desired = e.heading;
            }
            e._dbgForce = { dx, dy, desired, t: e.target };
            const err = angleDiff(desired, e.heading);
            const turn = A.turn * turnMul * dt;
            e.heading += clamp(err, -turn, turn);

            // Alignment-coupled speed: full cruise when the heading matches
            // the desired direction, bleeding off through sharp turns —
            // cos(err) ∈ [-1,1] mapped to a [0.35,1] throttle.
            const align = Math.cos(clamp(err, -Math.PI, Math.PI));
            // Fleeing animals keep most of their speed through turns —
            // panic dashes shouldn't crawl around corners.
            const turnDrag = fleeingNow
                ? 0.6 + 0.4 * clamp(align, 0, 1)
                : 0.35 + 0.65 * clamp(align, 0, 1);

            const parallax = e.bokeh ? 0.55 : 0.55 + 0.45 * e.z;
            const v = A.speed * e.speedMul * e.speedMod * sp * parallax * boost * turnDrag * R.cell * k * 0.6;
            e.x += Math.cos(e.heading) * v * dt;
            e.y += Math.sin(e.heading) * v * dt;

            const m = reach + 4 * R.cell;
            if (e.chatShy) {
                // Chat-shy animals never leave the screen: reflect off the
                // edge instead of wrap-teleporting (which could also dump
                // them straight back into the zone).
                if (e.x < -m) { e.x = -m; e.heading = Math.PI - e.heading; e.target = e.heading; }
                else if (e.x > R.W + m) { e.x = R.W + m; e.heading = Math.PI - e.heading; e.target = e.heading; }
                if (e.y < -m) { e.y = -m; e.heading = -e.heading; e.target = e.heading; }
                else if (e.y > R.H + m) { e.y = R.H + m; e.heading = -e.heading; e.target = e.heading; }
            } else {
                if (e.x < -m) { e.x = R.W + m; e.y = rand(0, R.H); }
                else if (e.x > R.W + m) { e.x = -m; e.y = rand(0, R.H); }
                if (e.y < -m) { e.y = R.H + m; e.x = rand(0, R.W); }
                else if (e.y > R.H + m) { e.y = -m; e.x = rand(0, R.W); }
            }
        }

        entities = entities.filter((e) => !(e.leaving && e.fade <= 0));
        bokehs = bokehs.filter((e) => !(e.leaving && e.fade <= 0));
    }

    const glyphs = [];

    function rasterize(e, order, buf) {
        const A = e.A;
        const k = scaleFor(e);
        const cx = e.x / R.cell;
        const cy = e.y / R.cell;
        const rad = A.radius * k;
        const i0 = Math.max(0, Math.floor(cx - rad));
        const i1 = Math.min(R.cols - 1, Math.ceil(cx + rad));
        const j0 = Math.max(0, Math.floor(cy - rad));
        const j1 = Math.min(R.rows - 1, Math.ceil(cy + rad));
        if (i0 > i1 || j0 > j1) return;

        const ang = e.heading + (A.facing || 0);
        const cs = Math.cos(ang) / k;
        const sn = Math.sin(ang) / k;
        const bright = e.bokeh ? 1 : lerp(0.38, 1, e.z);
        const fade = e.fade * (e.ghost ?? 1);
        const tick = (simTime * 5) | 0;
        const cols = R.cols;
        const occ = R.occ;
        const transparent = e.bokeh;

        for (let j = j0; j <= j1; j++) {
            const dy = j + 0.5 - cy;
            for (let i = i0; i <= i1; i++) {
                const dx = i + 0.5 - cx;
                const u = dx * cs + dy * sn;
                const v = -dx * sn + dy * cs;
                if (!A.sample(u, v, e)) continue;
                const idx = j * cols + i;
                const a = out.a * fade;
                if (a <= 0.01) continue;

                if (out.ch) {
                    // wispy parts: skip solid pixels on the bokeh pass but
                    // keep the glyph for the main pass either way
                    if (transparent) continue;
                    const set = out.ch;
                    const ch = set.length > 1 ? set[(hash2(i, j, e.seed + tick) * set.length) | 0] : set;
                    glyphs.push(i, j, order, out.r * bright, out.g * bright, out.b * bright, a * (0.45 + 0.55 * bright), ch);
                    continue;
                }

                const jit = 0.86 + 0.28 * hash2(i, j, e.seed);
                let r = out.r * jit;
                let g = out.g * jit;
                let b = out.b * jit;
                if (out.shine && hash2(i, j, e.seed ^ 77) < out.shine * 0.18) {
                    r = lerp(r, 245, 0.65);
                    g = lerp(g, 248, 0.65);
                    b = lerp(b, 255, 0.65);
                }

                if (transparent) {
                    const al = clamp(a * 255, 0, 255) | 0;
                    buf[idx] = (al << 24) | (clamp(b, 0, 255) << 16) | (clamp(g, 0, 255) << 8) | clamp(r, 0, 255);
                    continue;
                }

                // transparent background: write alpha directly so the CSS
                // pixel decor shows through everywhere the animal isn't
                const al = clamp(a * bright * 255, 0, 255) | 0;
                buf[idx] = (al << 24) | (clamp(b, 0, 255) << 16) | (clamp(g, 0, 255) << 8) | clamp(r, 0, 255);
                if (a > 0.5) occ[idx] = order;
            }
        }
    }

    function emitTrails(e) {
        if (!CONFIG.trails || e.bokeh || e.fade * (e.ghost ?? 1) < 0.5) return;
        const tr = e.A.trail;
        if (!tr) return;
        const k = scaleFor(e);
        const ang = e.heading + (e.A.facing || 0);
        const c = Math.cos(ang);
        const s = Math.sin(ang);
        e.trailFlip = (e.trailFlip + 1) % tr.at.length;
        const [tu, tv] = tr.at[e.trailFlip];
        const wx = e.x / R.cell + (tu * c - tv * s) * k;
        const wy = e.y / R.cell + (tu * s + tv * c) * k;
        const i = Math.floor(wx);
        const j = Math.floor(wy);
        if (i < 0 || j < 0 || i >= R.cols || j >= R.rows) return;
        const idx = j * R.cols + i;
        if (idx === e.lastTrail) return;
        e.lastTrail = idx;
        if (Math.random() > 0.75) return;
        const bright = lerp(0.35, 0.9, e.z);
        R.tLife[idx] = bright;
        R.tChar[idx] = tr.chars.charCodeAt((Math.random() * tr.chars.length) | 0);
        R.tCol[idx * 3] = tr.color[0];
        R.tCol[idx * 3 + 1] = tr.color[1];
        R.tCol[idx * 3 + 2] = tr.color[2];
        R.tDecay[idx] = 1 / tr.life;
    }

    const FOOD = [204, 126, 58];

    function drawFood(buf) {
        for (const f of foods) {
            const i = Math.floor(f.x / R.cell);
            const j = Math.floor(f.y / R.cell);
            if (i < 0 || j < 0 || i >= R.cols || j >= R.rows) continue;
            const pop = clamp(f.age / 0.18, 0, 1);
            const a = pop * clamp((f.life - f.age) / 2.5, 0, 1);
            if (a <= 0.02) continue;
            const idx = j * R.cols + i;
            const p = buf[idx];
            const r = clamp(lerp(p & 255, FOOD[0] * f.tint, a), 0, 255) | 0;
            const g = clamp(lerp((p >>> 8) & 255, FOOD[1] * f.tint, a), 0, 255) | 0;
            const b = clamp(lerp((p >>> 16) & 255, FOOD[2] * f.tint, a), 0, 255) | 0;
            const al = Math.max(p >>> 24, clamp(a * 255, 0, 255) | 0);
            buf[idx] = (al << 24) | (b << 16) | (g << 8) | r;
            R.occ[idx] = 32000;
        }
    }

    function drawRipples(half) {
        for (const rp of ripples) {
            const p = clamp(rp.age / rp.dur, 0, 1);
            const radius = 0.6 + rp.maxR * (1 - Math.pow(1 - p, 2.2));
            const alpha = Math.pow(1 - p, 1.3) * 0.8;
            if (alpha <= 0.02) continue;
            const ci = rp.x / R.cell;
            const cj = rp.y / R.cell;
            const n = Math.max(8, Math.ceil(TAU * radius * 1.15));
            const seen = new Set();
            ctx.fillStyle = `rgba(${rp.color[0] | 0},${rp.color[1] | 0},${rp.color[2] | 0},${alpha.toFixed(3)})`;
            for (let q = 0; q < n; q++) {
                const a = (q / n) * TAU;
                const i = Math.floor(ci + Math.cos(a) * radius);
                const j = Math.floor(cj + Math.sin(a) * radius);
                const key = i * 65536 + j;
                if (seen.has(key) || i < 0 || j < 0 || i >= R.cols || j >= R.rows) continue;
                seen.add(key);
                ctx.fillText(rp.chars[q % rp.chars.length], i * R.cell + half, j * R.cell + half);
            }
        }
    }

    function render(dt) {
        // Species set to "off" (or nothing alive): keep the canvases clean
        // instead of painting the grid overlay alone.
        if (mix.length === 0 && entities.length === 0 && bokehs.length === 0) {
            ctx.clearRect(0, 0, R.W, R.H);
            bctx.clearRect(0, 0, R.W, R.H);
            return;
        }
        const buf = R.buf;
        buf.fill(0);
        R.occ.fill(-1);
        glyphs.length = 0;

        const sorted = entities.slice().sort((a, b) => a.z - b.z);
        for (let n = 0; n < sorted.length; n++) {
            rasterize(sorted[n], n, buf);
            emitTrails(sorted[n]);
        }
        drawFood(buf);

        R.loCtx.putImageData(R.img, 0, 0);
        ctx.imageSmoothingEnabled = false;
        ctx.clearRect(0, 0, R.W, R.H);
        if (isLightTheme()) {
            // Light theme: bake a dark edge into the low-res silhouette instead
            // of a full-canvas CSS drop-shadow (which forces a costly GPU
            // recomposite of the whole layer every frame).
            const sd = R.simg.data;
            sd.set(R.img.data);
            for (let k = 0; k < sd.length; k += 4) {
                if (sd[k + 3] === 0) continue;
                sd[k] = 42; sd[k + 1] = 35; sd[k + 2] = 26;
            }
            R.sloCtx.putImageData(R.simg, 0, 0);
            ctx.globalAlpha = 0.5;
            ctx.drawImage(R.slo, R.cell * 0.7, R.cell * 0.7, R.cols * R.cell, R.rows * R.cell);
            ctx.globalAlpha = 1;
        }
        ctx.drawImage(R.lo, 0, 0, R.cols * R.cell, R.rows * R.cell);
        ctx.drawImage(R.overlay, 0, 0);

        ctx.font = R.font;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        const half = R.cell / 2 + R.line / 2;
        const life = R.tLife;
        const decay = dt;
        const occ = R.occ;
        for (let idx = 0; idx < life.length; idx++) {
            const l = life[idx];
            if (l <= 0) continue;
            const nl = l - decay * R.tDecay[idx];
            life[idx] = nl;
            if (nl <= 0.02 || occ[idx] >= 0) continue;
            const i = idx % R.cols;
            const j = (idx / R.cols) | 0;
            ctx.fillStyle = `rgba(${R.tCol[idx * 3]},${R.tCol[idx * 3 + 1]},${R.tCol[idx * 3 + 2]},${(nl * 0.55).toFixed(3)})`;
            ctx.fillText(String.fromCharCode(R.tChar[idx]), i * R.cell + half, j * R.cell + half);
        }

        for (let g = 0; g < glyphs.length; g += 8) {
            const i = glyphs[g];
            const j = glyphs[g + 1];
            const order = glyphs[g + 2];
            if (occ[j * R.cols + i] > order) continue;
            ctx.fillStyle = `rgba(${glyphs[g + 3] | 0},${glyphs[g + 4] | 0},${glyphs[g + 5] | 0},${glyphs[g + 6].toFixed(3)})`;
            ctx.fillText(glyphs[g + 7], i * R.cell + half, j * R.cell + half);
        }

        drawRipples(half);

        bctx.clearRect(0, 0, R.W, R.H);
        if (bokehs.length) {
            R.bbuf.fill(0);
            for (const b of bokehs) rasterize(b, 0, R.bbuf);
            R.bloCtx.putImageData(R.bimg, 0, 0);
            bctx.imageSmoothingEnabled = false;
            bctx.drawImage(R.blo, 0, 0, R.cols * R.cell, R.rows * R.cell);
        }
    }

    function hostVisible() {
        if (destroyed || !world.isConnected) return false;
        // checkVisibility() ignores viewport occlusion: a host scrolled
        // off-screen (site hero is one viewport tall) kept rendering every
        // frame — wasted GPU and visible scroll jank on phones. Bail when
        // the canvas rect no longer intersects the viewport.
        const r = world.getBoundingClientRect();
        if (r.bottom <= 0 || r.right <= 0 || r.top >= window.innerHeight || r.left >= window.innerWidth) return false;
        if (typeof world.checkVisibility === "function") {
            return world.checkVisibility({ checkVisibilityCSS: true, checkOpacity: false });
        }
        return world.getClientRects().length > 0;
    }

    function frame(now) {
        if (destroyed) return;
        rafId = requestAnimationFrame(frame);
        if (!hostVisible()) {
            last = 0;
            // Host left the DOM or was hidden (overlay closed, panel
            // dismissed): hand the scene back to the main chat layer so
            // the animals never park inside a dead clone.
            const fb = document.querySelector(".wildlife-layer");
            if (fb && fb !== host) {
                const fbVisible = typeof fb.checkVisibility === "function"
                    ? fb.checkVisibility({ checkVisibilityCSS: true, checkOpacity: false })
                    : fb.getClientRects().length > 0;
                if (fbVisible) adopt(fb);
            }
            return;
        }
        if (throttled && last && now - last < 31) return;
        const dt = last ? clamp((now - last) / 1000, 0, 0.05) : 0.016;
        last = now;
        const t0 = performance.now();
        // theme can flip without a resize — rebuild the grid overlay as
        // soon as it changes (a string compare per frame is free; the old
        // every-64-frames gate left dark grids on screen ~1s after a
        // light/dark switch).
        if (R.gridTheme !== currentTheme()) {
            R.gridTheme = currentTheme();
            drawOverlay();
        }
        step(dt);
        render(dt);
        frameCost = lerp(frameCost, performance.now() - t0, 0.05);
        // Wider hysteresis than before: phones hover near the threshold and
        // the throttle flag was oscillating every other frame, which read as
        // the animals flickering.
        if (!throttled && frameCost > 14) throttled = true;
        else if (throttled && frameCost < 6) throttled = false;
    }

    // Test/diagnostic hook: per-entity positions + flee state, readable via
    // document.querySelector('.pixel-wildlife-main').__wildlifeDebug().
    world.__wildlifeDebug = () => ({
        W: R.W, H: R.H, dpr: R.dpr, simTime,
        chatZone: chatZone ? { ...chatZone } : null,
        entities: entities.map((e) => ({
            id: e.A.id, x: e.x, y: e.y, heading: e.heading, target: e.target,
            f: e._dbgForce ? { dx: +e._dbgForce.dx.toFixed(2), dy: +e._dbgForce.dy.toFixed(2), desired: +e._dbgForce.desired.toFixed(2) } : null,
            fleeing: e.fleeUntil !== undefined && simTime < e.fleeUntil,
            shy: !!e.chatShy, leaving: e.leaving, bokeh: e.bokeh, ghost: +(e.ghost ?? 1).toFixed(2),
            goal: e.fleeGoal ? { x: Math.round(e.fleeGoal.x), y: Math.round(e.fleeGoal.y) } : null,
        })),
        bokehs: bokehs.map((e) => ({
            id: e.A.id, x: e.x, y: e.y, heading: e.heading,
            shy: !!e.chatShy, leaving: e.leaving, ghost: +(e.ghost ?? 1).toFixed(2),
            fleeing: e.fleeUntil !== undefined && simTime < e.fleeUntil,
        })),
    });

    resize();
    syncPopulation();
    rafId = requestAnimationFrame(frame);

    const handle = {
        adopt,
        // Hand the scene back to the main chat layer without killing the
        // simulation — used when a temporary host (onboarding preview)
        // goes away and the animals should resume on .wildlife-layer.
        release() {
            const fb = document.querySelector(".wildlife-layer");
            if (fb && fb !== host) adopt(fb);
        },
        destroy() {
            destroyed = true;
            wildlifeShared = null;
            cancelAnimationFrame(rafId);
            window.removeEventListener("pointerdown", onPointerDown);
            window.removeEventListener("pointermove", onPointerMove);
            document.removeEventListener("pointerleave", onPointerLeave);
            window.removeEventListener("blur", onPointerLeave);
            window.removeEventListener("resize", scheduleResize);
            window.removeEventListener(SPECIES_EVENT, onSpeciesEvent);
            window.removeEventListener("auralyne:message-sent", onChatSent);
            if (hostObserver) hostObserver.disconnect();
            world.remove();
            bokehCanvas.remove();
        },
    };
    wildlifeShared = { adopt, handle, destroyed: () => destroyed };
    return handle;
}

export { mountWildlife, setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL };
