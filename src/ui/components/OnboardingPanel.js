// OnboardingPanel - first-run setup wizard.
//
// Shown exactly once (localStorage `auralyne_onboarded`), only when the
// app has no model installed and the backend is available. Flow:
//
//   welcome  — "Welcome to Auralyne" slow reveal, Start button.
//              The runtime scan and catalog sync are kicked off right
//              away so data is warm by the time the user clicks.
//   runtime  — live progress of the llama.cpp runtime (GitHub release
//              scan + download + activation) via `runtime_status_changed`.
//   models   — 3 recommended catalog models (hardware-scored by the
//              marketplace engine), checkbox selection, parallel
//              downloads with per-model progress bars.
//   done     — "Welcome to Auralyne" again, slow reveal of the app,
//              then the app auto-loads the first downloaded model with
//              Vision + Thinking enabled (AuralyneApp.completeFirstRunSetup).
//
// Everything here is presentation + orchestration: all business logic
// stays in the existing services (runtime manager, marketplace, models).
import { tauriClient } from '../../backend/TauriClient.js';
import { marketplaceService, formatBytes, formatSpeed, formatEta, compatBadge } from '../../services/marketplace/MarketplaceService.js';
import { topRecommended } from '../../services/marketplace/recommendations.js';
import { t } from '../../i18n/index.js';
import { WILDLIFE_SPECIES, speciesPreviewDataURL, setWildlifeSpecies, currentSpecies, mountWildlife } from '../../decor/PixelWildlife.js';

// v2: bumped so installs that already ran the wizard (or dev sessions that
// set the old key) get a fresh first-run experience.
const FLAG_DONE = 'auralyne_onboarded_v2';
// One-shot debug escape hatch: set localStorage 'auralyne_onboarding_force'='1'
// then reload — bypasses both the done flag and the model check, and clears
// itself so it cannot loop.
const FLAG_FORCE = 'auralyne_onboarding_force';
const CATALOG_POLL_MS = 2500;
const CATALOG_TIMEOUT_MS = 120000;
const RUNTIME_STALL_NOTE_MS = 90000;

// Runtime states that mean "work in progress, keep waiting".
const RUNTIME_BUSY = new Set(['CHECKING', 'UPDATE_AVAILABLE', 'DOWNLOADING', 'VERIFYING', 'EXTRACTING', 'ACTIVATING', 'CLEANING']);

function esc(s) {
    return String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

class OnboardingPanel {
    constructor() {
        this.isActive = false;
        this.phase = null;
        this.onFinish = null;
        this.runtimeStatus = null;
        this._unlisteners = [];
        this._timers = [];
        this._phaseStartedAt = 0;
        // models phase
        this.catalogModels = [];   // top 3 card descriptors
        this.catalogState = 'loading'; // loading | ready | empty | error
        this.downloads = new Map(); // download_id -> { cardIdx, state, progress }
        this._downloadSettled = 0;
        this._downloadTotal = 0;
        this._downloadStarted = false;
        this._wildEngine = null; // live wildlife preview on the picker phase
    }

    // ------------------------------------------------------------------
    // Lifecycle
    // ------------------------------------------------------------------

    async init(onFinish) {
        this.onFinish = onFinish || (() => {});
        if (!window.__TAURI__) { this.releaseApp(); return; } // browser preview: no backend
        const force = localStorage.getItem(FLAG_FORCE) === '1';
        if (force) localStorage.removeItem(FLAG_FORCE);
        if (!force && localStorage.getItem(FLAG_DONE) === '1') { this.releaseApp(); return; }

        // Warm the backend immediately: runtime scan + catalog sync run
        // while the (possibly still hidden) window finishes loading.
        this.kickoffBackground();

        // Existing installs (any model already present) skip onboarding.
        if (!force) try {
            const models = await tauriClient.discoverModels();
            if (models && models.length > 0) {
                this.markDone();
                this.releaseApp();
                return;
            }
        } catch (e) {
            console.warn('[ONBOARDING] model probe failed, continuing:', e);
        }

        this.bindEvents();
        // The window stays hidden while automatic downloads run — hold
        // the wizard's mount (and its whole entrance choreography) until
        // the surface is actually visible, so the animation is never
        // spent on a hidden window.
        await this.waitForWindowVisible();
        this.build();
        this.show();
        // Default accent = butterflies blue — the welcome Start button and
        // every accent-tinted element are blue before any pick happens.
        try { setWildlifeSpecies(currentSpecies()); } catch (_) { /* noop */ }
        this.goWelcome();
    }

    // Resolves when the OS window becomes visible: either the backend's
    // `auralyne-window-shown` event or the page visibility flipping.
    // The failsafe is deliberately longer than the Rust-side 30-minute
    // download cap so the event always wins in normal operation.
    waitForWindowVisible() {
        return new Promise((resolve) => {
            if (document.visibilityState === 'visible') { resolve(); return; }
            let done = false;
            let unlisten = null;
            const finish = () => {
                if (done) return;
                done = true;
                clearInterval(poll);
                clearTimeout(failsafe);
                try { unlisten && unlisten(); } catch (e) { /* noop */ }
                resolve();
            };
            const poll = setInterval(() => {
                if (document.visibilityState === 'visible') finish();
            }, 500);
            const failsafe = setTimeout(finish, 40 * 60 * 1000);
            if (window.__TAURI__?.event?.listen) {
                window.__TAURI__.event.listen('auralyne-window-shown', finish)
                    .then(u => { unlisten = u; })
                    .catch(() => {});
            }
        });
    }

    build() {
        let root = document.getElementById('onboarding-root');
        if (!root) {
            root = document.createElement('div');
            root.id = 'onboarding-root';
            root.className = 'onboarding-root hidden';
            root.setAttribute('aria-hidden', 'true');
            document.body.appendChild(root);
        }
        // No botanical decor here on purpose: the wizard runs while the
        // backend is still warming up, so it stays a calm, uniform themed
        // surface. The full leaf garden only exists in the real app.
        if (!root.querySelector('.onb-stage')) {
            const stage = document.createElement('div');
            stage.className = 'onb-stage';
            root.appendChild(stage);
        }
        // Live wildlife layer behind EVERY phase (welcome -> wildlife ->
        // runtime -> models): the animals are part of the install story,
        // and it keeps the model screens from feeling empty. It lives on
        // the root (not the stage) so phase innerHTML swaps never touch it.
        if (!root.querySelector('#onb-wild-live')) {
            const live = document.createElement('div');
            live.id = 'onb-wild-live';
            live.className = 'onb-wild-canvas';
            live.setAttribute('aria-hidden', 'true');
            root.appendChild(live);
        }
    }

    show() {
        const root = document.getElementById('onboarding-root');
        if (!root) return;
        root.classList.remove('hidden');
        root.setAttribute('aria-hidden', 'false');
        this.isActive = true;
        // The wizard paints its own full botanical backdrop — hide the
        // app underneath so we never composite two leaf scenes/motes
        // (that double paint was the arrival jank on large screens).
        // The class lives on <html>: the head script may already have
        // pre-hidden the app before this panel existed.
        document.documentElement.classList.add('onb-active');
        this.mountWildPreview();
    }

    // Undo the pre-paint hide when onboarding turns out unnecessary
    // (models already installed, no backend, flag already set).
    releaseApp() {
        document.documentElement.classList.remove('onb-active');
    }

    hide() {
        this.unmountWildPreview();
        const root = document.getElementById('onboarding-root');
        // Reveal the app beneath the 1.8s overlay fade — removing the
        // guard here (not after) is what makes the exit a crossfade.
        this.releaseApp();
        if (root) {
            root.classList.add('onb-leaving');
            const el = root;
            setTimeout(() => {
                el.classList.add('hidden');
                el.classList.remove('onb-leaving');
                el.innerHTML = '';
                el.querySelector('.app-background')?.remove();
            }, 1500);
        }
        this.isActive = false;
    }

    markDone() {
        localStorage.setItem(FLAG_DONE, '1');
    }

    // ------------------------------------------------------------------
    // Background warm-up: runtime scan + catalog sync start immediately,
    // before the user even clicks Start.
    // ------------------------------------------------------------------

    kickoffBackground() {
        // Runtime: the app already runs a check at startup; calling again
        // is a no-op while one is in flight, and forces one when idle.
        tauriClient.runtimeCheckNow().catch(() => {});
        // Catalog: force a sync so the model cards are ready faster.
        marketplaceService.syncCatalog().catch(() => {});
    }

    bindEvents() {
        const listen = (name, fn) => {
            if (!window.__TAURI__?.event?.listen) return;
            window.__TAURI__.event.listen(name, fn).then(un => this._unlisteners.push(un)).catch(() => {});
        };
        listen('runtime_status_changed', (e) => this.onRuntimeStatus(e.payload));
        listen('mp_download_progress', (e) => this.onModelProgress(e.payload));
        listen('mp_download_completed', (e) => this.onModelDone(e.payload));
        listen('mp_download_failed', (e) => this.onModelDone(e.payload));
        listen('mp_download_cancelled', (e) => this.onModelDone(e.payload));
    }

    destroy() {
        this.unmountWildPreview();
        this._unlisteners.forEach(u => { try { u(); } catch (e) { /* noop */ } });
        this._unlisteners = [];
        this._timers.forEach(t => clearTimeout(t));
        this._timers = [];
    }

    // ------------------------------------------------------------------
    // Phase navigation
    // ------------------------------------------------------------------

    setPhase(phase) {
        this.phase = phase;
        this._phaseStartedAt = Date.now();
        const root = document.getElementById('onboarding-root');
        if (root) {
            const stage = root.querySelector('.onb-stage');
            if (stage) stage.classList.remove('onb-phase-in');
            void stage?.offsetWidth; // restart the entrance animation
            stage?.classList.add('onb-phase-in');
        }
        this.render();
    }

    goWelcome() {
        this.setPhase('welcome');
        // The wizard's own choreography is slower (leaves -> headline ->
        // Start), so the button is released once its fade has landed.
        this._timers.push(setTimeout(() => {
            document.getElementById('onb-start')?.classList.add('onb-ready');
            const b = document.getElementById('onb-start');
            if (b) b.disabled = false;
        }, 3100));
    }

    goWildlife() {
        // Re-assert the persisted species (butterflies by default on a
        // fresh install) so the accent color and the live preview below
        // always match what the user is about to pick.
        try { setWildlifeSpecies(currentSpecies()); } catch (_) { /* noop */ }
        this.setPhase('wildlife');
    }

    goRuntime() {
        const b = document.getElementById('onb-start');
        if (b) { b.disabled = true; b.textContent = t('Starting…'); }
        // Pre-flight the runtime status before showing anything: if a
        // usable runtime already exists (or is one activation away), the
        // runtime screen is skipped entirely — no flash of a card that
        // would instantly be replaced.
        const begin = (s) => {
            // Reachable from welcome (Start pre-flight) AND from the
            // wildlife picker's Continue — guard on both.
            if (this.phase !== 'welcome' && this.phase !== 'wildlife') return;
            if (s && s.state === 'ACTIVE') { this.goModels(); return; }
            // UP_TO_DATE is NOT proof of a usable runtime: a staged
            // (pending) runtime still reports pendingVersion and must be
            // activated before any model can load.
            if (s && (s.state === 'PENDING_ACTIVATION'
                || (s.pendingVersion && (s.state === 'UP_TO_DATE' || s.state === 'NOT_INSTALLED')))) {
                this.activateRuntime(); return;
            }
            if (s && s.state === 'UP_TO_DATE') { this.goModels(); return; }
            this.showRuntimePhase(s);
        };
        tauriClient.runtimeGetStatus().then(begin).catch(() => begin(null));
        // If the status read stalls, still show the runtime screen.
        this._timers.push(setTimeout(() => begin(this.runtimeStatus || null), 4000));
    }

    showRuntimePhase(s) {
        this.setPhase('runtime');
        if (s) { this.onRuntimeStatus(s); return; }
        // No snapshot yet — fetch it, then ride the event stream.
        tauriClient.runtimeGetStatus()
            .then(st => {
                if (this.phase !== 'runtime') return;
                if (!st) {
                    this.runtimeStatus = { state: 'ERROR', error: t('Runtime manager unavailable') };
                    this.render();
                    return;
                }
                this.onRuntimeStatus(st);
            })
            .catch(() => {
                if (this.phase !== 'runtime') return;
                this.runtimeStatus = { state: 'ERROR', error: t('Could not read runtime status') };
                this.render();
            });
        // Stall note: if nothing moves for 90s, reassure the user.
        this._timers.push(setTimeout(() => {
            if (this.phase === 'runtime' && this.runtimeStatus?.state !== 'PENDING_ACTIVATION') {
                const msg = document.getElementById('onb-runtime-msg');
                if (msg && !msg.dataset.stalled) {
                    msg.dataset.stalled = '1';
                    msg.textContent += ' ' + t('This can take a while on slow connections.');
                }
            }
        }, RUNTIME_STALL_NOTE_MS));
    }

    goModels() {
        this.setPhase('models');
        this.loadCatalogCards();
    }

    goDone(modelName) {
        this.markDone();
        this._finalModel = modelName || null;
        this.setPhase('done');
        this._timers.push(setTimeout(() => this.finish(), 2600));
    }

    finish() {
        const model = this._finalModel || null;
        const cb = this.onFinish;
        this.destroy();
        this.hide();
        try { cb(model); } catch (e) { console.error('[ONBOARDING] finish callback failed:', e); }
    }

    // ------------------------------------------------------------------
    // Runtime phase logic
    // ------------------------------------------------------------------

    onRuntimeStatus(s) {
        if (!s) return;
        this.runtimeStatus = s;
        if (this.phase !== 'runtime') return;

        const state = s.state;
        if (state === 'ACTIVE') { this.goModels(); return; }
        if (state === 'PENDING_ACTIVATION'
            || (s.pendingVersion && (state === 'UP_TO_DATE' || state === 'NOT_INSTALLED'))) {
            this.activateRuntime(); return;
        }
        if (state === 'UP_TO_DATE') { this.goModels(); return; }
        if (state === 'OFFLINE' || state === 'ERROR') { this.render(); return; }
        this.render(); // progress tick
    }

    async activateRuntime() {
        if (this._activating) return; // PENDING_ACTIVATION events repeat
        this._activating = true;
        const msg = document.getElementById('onb-runtime-msg');
        if (msg) msg.textContent = t('Activating your runtime…');
        try {
            const status = await tauriClient.runtimeActivateNow();
            this._activating = false;
            this.runtimeStatus = status || this.runtimeStatus;
            // Only move on when a usable runtime actually exists — a
            // rejected activation returns NOT_INSTALLED + the reason.
            if (status && (status.state === 'ACTIVE' || status.source === 'legacy')) {
                this.goModels();
                return;
            }
            const reason = status?.error || t('The runtime could not be activated on this machine.');
            this.runtimeStatus = { ...(this.runtimeStatus || {}), state: 'ERROR', error: reason };
            if (this.phase === 'welcome') {
                this.showRuntimePhase(this.runtimeStatus);
                return;
            }
            this.render();
        } catch (e) {
            console.error('[ONBOARDING] runtime activation failed:', e);
            this._activating = false;
            if (this.phase === 'welcome') {
                // Activation was triggered from the Start pre-flight —
                // surface the error on the runtime screen instead.
                this.runtimeStatus = { ...(this.runtimeStatus || {}), state: 'ERROR', error: String(e?.message || e) };
                this.showRuntimePhase(this.runtimeStatus);
                return;
            }
            const err = document.getElementById('onb-runtime-error');
            if (err) {
                err.textContent = t('Activation failed:') + ' ' + String(e?.message || e);
                err.classList.remove('hidden');
            }
            // Stay on the runtime screen; the status event stream will
            // keep updating. User can retry or continue without runtime.
        }
    }

    runtimeRetry() {
        tauriClient.runtimeCheckNow().catch(() => {});
        const err = document.getElementById('onb-runtime-error');
        if (err) err.classList.add('hidden');
    }

    // ------------------------------------------------------------------
    // Models phase logic
    // ------------------------------------------------------------------

    async loadCatalogCards() {
        this.catalogState = 'loading';
        this.render();

        const deadline = Date.now() + CATALOG_TIMEOUT_MS;
        let discover = null;
        let recs = [];
        let firstOkAt = 0; // first successful poll that returned picks
        let polls = 0;
        let failures = 0;
        let lastSource = null;
        while (Date.now() < deadline) {
            polls++;
            try {
                discover = await marketplaceService.discover();
                failures = 0;
                lastSource = discover?.catalog_status?.source || null;
                // Only trust the real catalog: while the GitHub zip is
                // still downloading, discover() serves the small built-in
                // fallback — recommending those would show picks that are
                // not the official catalog selections. Sources: "cache"
                // (synced remote catalog on disk), "local" (dev dir),
                // "fallback" (built-in stub — NOT ready).
                const catalogReady = lastSource === 'cache' || lastSource === 'local' || lastSource === 'remote';
                // Same picks as the Marketplace home: one generalist,
                // one coder, one fast — hardware-scored, official pubs only.
                recs = catalogReady ? topRecommended(discover) : [];
                if (recs.length >= 3) break;
                if (recs.length >= 1) {
                    // Enough cards for a usable choice — give the sync a
                    // few extra seconds to fill the third slot, then go.
                    if (!firstOkAt) firstOkAt = Date.now();
                    if (Date.now() - firstOkAt > 8000) break;
                }
            } catch (e) {
                failures++;
                console.warn('[ONBOARDING] catalog poll failed:', e);
            }
            await new Promise(r => setTimeout(r, CATALOG_POLL_MS));
            if (this.phase !== 'models') return; // user skipped mid-poll
        }
        if (this.phase !== 'models') return;

        if (!recs.length) {
            // Distinguish "catalog unreachable" from "nothing compatible" —
            // both used to dead-end on a screen with no way out. A poll
            // that only ever saw the fallback means the sync never landed.
            const syncPending = lastSource === 'fallback';
            this.catalogState = (failures > 0 && failures >= polls) || syncPending ? 'error' : 'empty';
            this.render();
            return;
        }

        this.catalogModels = recs.slice(0, 3).map((pick, i) => {
            const m = pick.model || pick;
            const quantName = m.recommended_quant
                || (m.quantizations || []).find(q => q.recommended)?.name
                || (m.quantizations || [])[0]?.name;
            const quant = (m.quantizations || []).find(q => q.name === quantName)
                || (m.quantizations || [])[0];
            const LEVELS = { excellent: 5, compatible: 4, limited: 3, discouraged: 2, incompatible: 1, unknown: 0 };
            const compat = (m.quantizations || [])
                .map(q => q.compatibility?.level)
                .filter(Boolean)
                .sort((a, b) => (LEVELS[b] || 0) - (LEVELS[a] || 0))[0] || 'unknown';
            return {
                idx: i,
                pick,
                tag: pick.tag || null,
                model: m,
                quantName,
                quantBytes: quant?.total_bytes ?? null,
                compat,
                modalities: m.extra?.modalities || [],
                checked: true,
                downloadId: null,
                state: 'idle', // idle | downloading | completed | failed
                progress: null,
            };
        });
        this.catalogState = 'ready';
        // Full render, not just the body: the Download/Skip action row
        // lives in modelsHTML and must appear the moment cards are ready.
        this.render();
    }

    catalogRetry() {
        this.lastDownloadError = null;
        this._downloadStarted = false;
        this.loadCatalogCards();
    }

    selectedCards() {
        return this.catalogModels.filter(c => c.checked && (c.state === 'idle' || c.state === 'failed'));
    }

    startModelDownloads() {
        const cards = this.selectedCards();
        if (!cards.length || this._downloadStarted) return;
        if (typeof navigator !== 'undefined' && navigator.onLine === false) {
            this.catalogState = 'offline';
            this._downloadStarted = false;
            this.renderModelsBody();
            return;
        }
        this._downloadStarted = true;
        this._downloadTotal = cards.length;
        this._downloadSettled = 0;

        for (const card of cards) {
            card.state = 'downloading';
            const source = card.model.source === 'huggingface' ? 'hf' : 'catalog';
            const modelId = card.model.source === 'huggingface'
                ? card.model.repo_id
                : String(card.model.id || '').replace(/^catalog:/, '');
            marketplaceService.downloadModel({
                source,
                model_id: modelId,
                quant_name: card.quantName,
                include_mmproj: true,
            }).then(res => {
                card.downloadId = res?.download_id || null;
                if (card.downloadId) this.downloads.set(card.downloadId, { card });
                this.renderModelsBody();
            }).catch(e => {
                console.error('[ONBOARDING] download start failed:', e);
                card.state = 'failed';
                card.error = String(e?.message || e);
                this.lastDownloadError = card.error;
                this._downloadSettled++;
                this.renderModelsBody();
                this.checkDownloadsDone();
            });
        }
        // Full render: the action row lives outside #onb-models-body and
        // must disappear the moment downloads begin.
        this.render();
    }

    onModelProgress(p) {
        if (!p) return;
        const rec = this.downloads.get(p.download_id);
        if (!rec) return;
        rec.progress = p;
        // Patch the bar in place — progress ticks are frequent.
        // data-dl lives on .onb-progress-bar itself (see modelsBodyHTML).
        const bar = document.querySelector(`.onb-progress-bar[data-dl="${CSS.escape(p.download_id)}"]`);
        if (bar && p.total_bytes) {
            bar.style.width = `${Math.min(100, (p.downloaded_bytes / p.total_bytes) * 100)}%`;
        }
        const meta = document.querySelector(`.onb-dl-meta[data-dl="${CSS.escape(p.download_id)}"]`);
        if (meta) {
            meta.textContent = `${formatBytes(p.downloaded_bytes)} / ${formatBytes(p.total_bytes)} · ${formatSpeed(p.speed_bps)} · ${formatEta(p.eta_seconds)}`;
        }
    }

    onModelDone(payload) {
        if (!payload?.id) return;
        const rec = this.downloads.get(payload.id);
        if (!rec) return;
        this.downloads.delete(payload.id);
        const card = rec.card;
        if (payload.status === 'completed' || payload.status === 'failed' || payload.status === 'cancelled') {
            card.state = payload.status === 'completed' ? 'completed' : 'failed';
            card.error = payload.error ? String(payload.error) : null;
            if (card.error) this.lastDownloadError = card.error;
            this._downloadSettled++;
            this.renderModelsBody();
            this.checkDownloadsDone();
        } else {
            // verifying etc. — keep the bar, refresh label
            this.renderModelsBody();
        }
    }

    checkDownloadsDone() {
        if (this._downloadSettled < this._downloadTotal) return;
        const done = this.catalogModels.filter(c => c.state === 'completed');
        if (done.length) {
            // Resolve the actual GGUF file name for the first completed
            // model so the app can load it without a picker round-trip.
            this.resolveFirstModelName(done[0]).then(name => this.goDone(name));
        } else {
            this.catalogState = 'download-error';
            this._downloadStarted = false;
            this.renderModelsBody();
        }
    }

    friendlyDownloadError(raw) {
        const s = String(raw || '');
        if (/not enough space|disk full|os error 112|error 112/i.test(s)) {
            return t('Not enough free disk space. Free up some room and try again.');
        }
        if (/timed?\s*out|timeout|connection|network|dns|unreachable|offline/i.test(s)) {
            return t('No internet connection — check your network and try again.');
        }
        return s || t('The download failed for an unknown reason.');
    }

    async resolveFirstModelName(card) {
        // Preferred: re-read the catalog — mark_installed sets
        // installed_file once the GGUF landed on disk. Recommendation
        // picks can come from any discover pool, so scan them all.
        try {
            const discover = await marketplaceService.discover();
            const pools = [
                ...(discover?.pool_models || []),
                ...(discover?.top_models || []),
                ...(discover?.new_models || []),
                ...(discover?.light_models || []),
                ...((discover?.sections || []).map(s => s.model).filter(Boolean)),
            ];
            const match = pools.find(t => {
                const m = t.model || t;
                return m.id === card.model.id || m.name === card.model.name;
            });
            const mm = match?.model || match;
            if (mm?.installed_file) return mm.installed_file;
        } catch (e) { /* fall through */ }
        // Fallback: whatever the backend sees as installed.
        try {
            const models = await tauriClient.discoverModels();
            if (models?.length) return models[0].name;
        } catch (e) { /* fall through */ }
        return null;
    }

    // ------------------------------------------------------------------
    // Rendering
    // ------------------------------------------------------------------

    render() {
        const stage = document.querySelector('#onboarding-root .onb-stage');
        if (!stage) return;
        if (this.phase === 'welcome') stage.innerHTML = this.welcomeHTML();
        else if (this.phase === 'wildlife') stage.innerHTML = this.wildlifeHTML();
        else if (this.phase === 'runtime') stage.innerHTML = this.runtimeHTML();
        else if (this.phase === 'models') stage.innerHTML = this.modelsHTML();
        else if (this.phase === 'done') stage.innerHTML = this.doneHTML();
        this.bindPhaseEvents();
        if (this.phase === 'models') { this.renderModelsBody(); this.syncDlButton(); }
        this.resolveLogos(stage);
    }

    // Live animal render behind the whole wizard: the same engine that
    // powers the chat backdrop. Mounted once on show(), species switches
    // live via the picker cards ('off' clears the scene).
    mountWildPreview() {
        this.unmountWildPreview();
        const host = document.getElementById('onb-wild-live');
        if (!host) return;
        try { this._wildEngine = mountWildlife(host); }
        catch (e) { console.warn('[ONBOARDING] wildlife preview failed:', e); }
    }

    unmountWildPreview() {
        const e = this._wildEngine;
        this._wildEngine = null;
        try {
            // release() hands the shared scene back to the chat layer —
            // the animals keep flying instead of resetting on finish.
            if (e && typeof e.release === 'function') e.release();
            else e?.destroy?.();
        } catch (_) { /* noop */ }
    }

    // Catalog media (model family logos): <img data-media> placeholders
    // resolved lazily to data:/https URLs via the marketplace service.
    resolveLogos(root) {
        root.querySelectorAll('img[data-media]').forEach(img => {
            const ref = img.dataset.media;
            if (!ref || img.dataset.resolving) return;
            img.dataset.resolving = '1';
            marketplaceService.mediaUrl(ref).then(url => {
                if (url) img.src = url;
                else img.style.display = 'none';
            }).catch(() => { img.style.display = 'none'; });
        });
    }

    bindPhaseEvents() {
        const start = document.getElementById('onb-start');
        if (start) start.onclick = () => this.goWildlife();

        const wildContinue = document.getElementById('onb-wild-continue');
        if (wildContinue) wildContinue.onclick = () => this.goRuntime();
        const stage = document.querySelector('#onboarding-root .onb-stage');
        stage?.querySelectorAll('.onb-wild-card').forEach(card => {
            card.onclick = () => {
                const id = card.dataset.species;
                setWildlifeSpecies(id);
                stage.querySelectorAll('.onb-wild-card').forEach(c => c.classList.toggle('selected', c === card));
            };
        });

        const retry = document.getElementById('onb-runtime-retry');
        if (retry) retry.onclick = () => this.runtimeRetry();
        const skipRt = document.getElementById('onb-runtime-skip');
        if (skipRt) skipRt.onclick = () => this.goModels();

        const dl = document.getElementById('onb-dl');
        if (dl) dl.onclick = () => this.startModelDownloads();
        const skip = document.getElementById('onb-models-skip');
        if (skip) skip.onclick = () => this.goDone(null);
        const retryDl = document.getElementById('onb-dl-retry');
        if (retryDl) retryDl.onclick = () => {
            this._downloadStarted = false;
            this.lastDownloadError = null;
            this.catalogState = 'ready';
            this.render();
        };
        const skip2 = document.getElementById('onb-models-skip2');
        if (skip2) skip2.onclick = () => this.goDone(null);
        const catRetry = document.getElementById('onb-catalog-retry');
        if (catRetry) catRetry.onclick = () => this.catalogRetry();
        const skip3 = document.getElementById('onb-models-skip3');
        if (skip3) skip3.onclick = () => this.goDone(null);

        document.querySelectorAll('.onb-card input[type="checkbox"]').forEach(cb => {
            cb.onchange = () => {
                const card = this.catalogModels.find(c => c.idx === Number(cb.dataset.idx));
                if (card) { card.checked = cb.checked; this.syncDlButton(); }
            };
        });
    }

    syncDlButton() {
        const btn = document.getElementById('onb-dl');
        if (btn) btn.textContent = t('Download ({n})', { n: this.selectedCards().length });
    }

    renderModelsBody() {
        const body = document.getElementById('onb-models-body');
        if (!body) return;
        body.innerHTML = this.modelsBodyHTML();
        // Fresh <img data-media> placeholders need their src resolved —
        // without this every progress tick blanks the model logos.
        this.resolveLogos(body);
        this.bindPhaseEvents();
        this.syncDlButton();
    }

    // ---- HTML fragments (injected into the persistent .onb-stage) ----

    shellHTML(inner) {
        return inner;
    }

    welcomeHTML() {
        // Same welcome language as the New Chat screen: greeting, serif
        // title and subtitle reuse the app's own welcome-* classes, so the
        // typography and the fade-in cadence are identical.
        return this.shellHTML(`
            <div class="onb-welcome">
                <div class="onb-heading" data-tauri-drag-region>
                    <p class="welcome-greeting">${t('Your private garden for ideas.')}</p>
                    <h1 class="welcome-title">${t('Welcome to Auralyne')}</h1>
                    <p class="welcome-subtitle">${t('A quiet space for ideas, discoveries and creations.')}</p>
                </div>
                <div class="onb-actions onb-enter">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-start" disabled>${t('Start')}</button>
                </div>
            </div>`);
    }

    wildlifeHTML() {
        const cur = currentSpecies();
        const cards = WILDLIFE_SPECIES.map((s, i) => `
            <button type="button" class="onb-wild-card ${cur === s.id ? 'selected' : ''}" data-species="${s.id}" style="animation-delay:${0.15 + i * 0.09}s">
                <img class="onb-wild-preview" src="${speciesPreviewDataURL(s.id)}" alt="" />
                <span class="onb-wild-name">${esc(t(s.label || s.id))}</span>
            </button>`).join('') + `
            <button type="button" class="onb-wild-card ${cur === 'off' ? 'selected' : ''}" data-species="off" style="animation-delay:${0.15 + WILDLIFE_SPECIES.length * 0.09}s">
                <span class="onb-wild-preview onb-wild-preview--off" aria-hidden="true">
                    <svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><path d="M6.5 17.5 17.5 6.5"/></svg>
                </span>
                <span class="onb-wild-name">${esc(t('Off'))}</span>
            </button>`;
        return this.shellHTML(`
            <div class="onb-welcome">
                <div class="onb-heading">
                    <p class="welcome-greeting">${t('Pick your wildlife')}</p>
                    <h1 class="welcome-title" style="font-size:clamp(28px,3.4vw,40px)">${t('Choose your pixel companions')}</h1>
                    <p class="welcome-subtitle">${t('One species drifts behind your chats — and tints the whole app with its color.')}</p>
                </div>
                <div class="onb-wild-grid">${cards}</div>
                <div class="onb-actions">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-wild-continue">${t('Continue')}</button>
                </div>
            </div>`);
    }

    runtimeHTML() {
        const s = this.runtimeStatus;
        const state = s?.state || 'CHECKING';
        let msg = t('Checking your hardware…');
        let pct = null;
        let meta = '';
        let badges = '';
        if (s?.available_backend || s?.installed_backend) {
            const backend = s.available_backend || s.installed_backend;
            badges = `<span class="onb-chip">${esc(backend)}</span>`;
            if (s.available_version || s.installed_version) {
                badges += `<span class="onb-chip">${esc((s.available_version || s.installed_version || '').replace(/^v/, ''))}</span>`;
            }
        }
        if (state === 'CHECKING' || state === 'NOT_INSTALLED') {
            msg = t('Scanning for a compatible llama.cpp runtime…');
        } else if (state === 'UPDATE_AVAILABLE') {
            msg = t('Compatible runtime found — preparing download…');
        } else if (state === 'DOWNLOADING') {
            msg = t('Downloading your runtime');
            if (s.total_bytes) pct = Math.min(100, (s.downloaded_bytes / s.total_bytes) * 100);
            meta = `${formatBytes(s.downloaded_bytes)} / ${formatBytes(s.total_bytes)}`;
        } else if (state === 'VERIFYING' || state === 'EXTRACTING' || state === 'CLEANING') {
            msg = t('Verifying and installing your runtime…');
        } else if (state === 'PENDING_ACTIVATION') {
            msg = t('Activating your runtime…');
        } else if (state === 'OFFLINE') {
            msg = t('No internet connection — the runtime cannot be downloaded right now.');
        } else if (state === 'ERROR') {
            msg = t('The runtime download failed.');
        }

        const showError = state === 'OFFLINE' || state === 'ERROR' || state === 'ACTIVATING';
        const showBar = RUNTIME_BUSY.has(state) && state !== 'CHECKING' && state !== 'UPDATE_AVAILABLE';

        return this.shellHTML(`
            <div class="onb-card">
                <h2 class="onb-h2">${t('Setting up your runtime')}</h2>
                <p class="onb-msg" id="onb-runtime-msg">${esc(msg)}</p>
                ${showBar ? `
                <div class="onb-progress"><div class="onb-progress-bar ${pct == null ? 'onb-indeterminate' : ''}" id="onb-runtime-bar" style="${pct != null ? `width:${pct}%` : ''}"></div></div>
                ${meta ? `<p class="onb-meta">${esc(meta)}</p>` : ''}` : ''}
                ${badges ? `<div class="onb-badges">${badges}</div>` : ''}
                ${showError ? `
                <p class="onb-error" id="onb-runtime-error">${esc(s?.error || '')}</p>
                <div class="onb-actions">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-runtime-retry">${t('Retry')}</button>
                    <button type="button" class="onb-btn onb-btn-ghost" id="onb-runtime-skip">${t('Continue without runtime')}</button>
                </div>` : ''}
            </div>`);
    }

    modelsHTML() {
        // Action row: visible while picking (ready) and while the catalog
        // is still scanning (Skip only). Vanishes the moment downloads
        // start — _downloadStarted drops the whole row on re-render.
        const showActions = !this._downloadStarted
            && (this.catalogState === 'ready' || this.catalogState === 'loading');
        return this.shellHTML(`
            <div class="onb-card onb-card-wide">
                <h2 class="onb-h2">${t('Download your first model')}</h2>
                <p class="onb-msg">${t('Pick the models you want to start with — you can always add more from the Marketplace.')}</p>
                <div id="onb-models-body">${this.modelsBodyHTML()}</div>
                ${showActions ? `
                <div class="onb-actions onb-actions-wide" id="onb-models-actions">
                    ${this.catalogState === 'ready' ? `<button type="button" class="onb-btn onb-btn-primary" id="onb-dl">${t('Download ({n})', { n: 0 })}</button>` : ''}
                    <button type="button" class="onb-btn onb-btn-ghost" id="onb-models-skip">${t('Skip for now')}</button>
                </div>` : ''}
            </div>`);
    }

    modelsBodyHTML() {
        if (this.catalogState === 'loading') {
            return `<div class="onb-loading">
                <div class="onb-skel onb-skel-title"></div>
                <div class="onb-skel onb-skel-line"></div>
                <div class="onb-models">
                    ${[0, 1, 2].map(() => `<div class="onb-model-card onb-skel-card"><div class="onb-skel onb-skel-name"></div><div class="onb-skel onb-skel-line"></div></div>`).join('')}
                </div>
                <p class="onb-meta">${t('Scanning the catalog for models that fit your machine…')}</p>
            </div>`;
        }
        if (this.catalogState === 'empty' || this.catalogState === 'error') {
            const unreachable = this.catalogState === 'error';
            return `<div class="onb-empty">
                <p>${unreachable ? t('The model catalog could not be reached.') : t('No compatible model found right now.')}</p>
                <p class="onb-meta">${unreachable ? t('Check your connection and try again.') : t('You can browse the Marketplace once setup is complete.')}</p>
                <div class="onb-actions">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-catalog-retry">${t('Retry')}</button>
                    <button type="button" class="onb-btn onb-btn-ghost" id="onb-models-skip3">${t('Skip for now')}</button>
                </div>
            </div>`;
        }
        if (this.catalogState === 'download-error') {
            return `<div class="onb-empty">
                <p>${t('The downloads did not complete.')}</p>
                <p class="onb-meta">${esc(this.friendlyDownloadError(this.lastDownloadError))}</p>
                <div class="onb-actions">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-dl-retry">${t('Retry')}</button>
                    <button type="button" class="onb-btn onb-btn-ghost" id="onb-models-skip2">${t('Skip for now')}</button>
                </div>
            </div>`;
        }
        if (this.catalogState === 'offline') {
            return `<div class="onb-empty">
                <p>${t('You appear to be offline.')}</p>
                <p class="onb-meta">${t('Model downloads need an internet connection. Connect and try again.')}</p>
                <div class="onb-actions">
                    <button type="button" class="onb-btn onb-btn-primary" id="onb-dl-retry">${t('Retry')}</button>
                    <button type="button" class="onb-btn onb-btn-ghost" id="onb-models-skip2">${t('Skip for now')}</button>
                </div>
            </div>`;
        }
        if (!this.catalogModels.length) return '';

        const offline = typeof navigator !== 'undefined' && navigator.onLine === false;
        const offlineBanner = offline ? `<div class="onb-offline">${t('No internet connection — downloads will fail until you are back online.')}</div>` : '';

        const rows = this.catalogModels.map(c => {
            const m = c.model;
            const vision = c.modalities.some(x => /vision|image|mmproj/i.test(String(x)));
            const reasons = (c.scored?.reasons || []).slice(0, 2).join(' · ');
            let aside;
            if (c.state === 'downloading') {
                const dlId = c.downloadId;
                const p = dlId ? this.downloads.get(dlId)?.progress : null;
                const pct = p?.total_bytes ? Math.min(100, (p.downloaded_bytes / p.total_bytes) * 100) : 0;
                aside = dlId ? `
                    <div class="onb-dl-side">
                        <div class="onb-progress onb-dl-progress"><div class="onb-progress-bar" data-dl="${esc(dlId)}" style="width:${pct}%"></div></div>
                        <p class="onb-meta onb-dl-meta" data-dl="${esc(dlId)}">${p ? `${formatBytes(p.downloaded_bytes)} / ${formatBytes(p.total_bytes)} · ${formatSpeed(p.speed_bps)} · ${formatEta(p.eta_seconds)}` : t('Starting…')}</p>
                    </div>`
                    : `<p class="onb-meta">${t('Starting download…')}</p>`;
            } else if (c.state === 'completed') {
                aside = `<p class="onb-meta onb-dl-ok">✓ ${t('Downloaded')}</p>`;
            } else if (c.state === 'failed') {
                aside = `<div class="onb-dl-side"><p class="onb-meta onb-dl-fail">${esc(this.friendlyDownloadError(c.error))}</p>
                    <label class="onb-card-check"><input type="checkbox" data-idx="${c.idx}" ${c.checked ? 'checked' : ''} ${this._downloadStarted ? 'disabled' : ''} /><span class="onb-check-box"></span></label></div>`;
            } else {
                aside = `<label class="onb-card-check"><input type="checkbox" data-idx="${c.idx}" ${c.checked ? 'checked' : ''} ${this._downloadStarted ? 'disabled' : ''} /><span class="onb-check-box"></span></label>`;
            }
            return `<div class="onb-model-card ${c.state}">
                <div class="onb-model-logo">${m.logo ? `<img class="mp-model-logo" data-media="${esc(m.logo)}" alt="" loading="lazy" draggable="false">` : ''}</div>
                <div class="onb-model-info">
                    <div class="onb-model-head">
                        <b>${esc(m.name || m.id)}</b>
                        ${c.tag ? `<span class="onb-chip onb-chip-tag">${esc(c.tag)}</span>` : ''}
                        ${vision ? `<span class="onb-chip onb-chip-vision">${t('Vision')}</span>` : ''}
                        ${compatBadge(c.compat)}
                    </div>
                    <span class="onb-model-sub">${esc(m.publisher || '')}${m.total_params_b ? ` · ${m.total_params_b}B` : ''}${c.quantBytes ? ` · ${esc(c.quantName)} ${formatBytes(c.quantBytes)}` : ''}</span>
                    ${reasons ? `<span class="onb-model-reason">${esc(reasons)}</span>` : ''}
                </div>
                ${aside}
            </div>`;
        }).join('');

        return `${offlineBanner}<div class="onb-models">${rows}</div>`;
    }

    doneHTML() {
        // Pure transition on the plain themed surface: the overlay simply
        // dissolves into the app, whose own garden is already alive
        // underneath. No text, no mark, no halos.
        return this.shellHTML(`<div class="onb-done"></div>`);
    }
}

export const onboardingPanel = new OnboardingPanel();
