// SettingsPanel - Settings page component
// Sections: recent model stats, inference profiles, assistant behavior,
// per-model inference configuration.
import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

const VIEW_MAIN = 'main';
const VIEW_ALL_MODELS = 'all-models';
const VIEW_MODEL_CONFIG = 'model-config';
const VIEW_GPU_CONFIG = 'gpu-config';
const VIEW_PROVIDER_FORM = 'provider-form';

// Auto theme: light between 07:00 and 20:00 local time, dark otherwise.
// The nature/plain decor variant is remembered separately so switching
// to Auto keeps the user's decor preference.
const AUTO_DAY_START_HOUR = 7;
const AUTO_NIGHT_START_HOUR = 20;

function resolveAutoTheme() {
    const variant = localStorage.getItem('auralyne_theme_variant') || 'nature';
    const h = new Date().getHours();
    const base = (h >= AUTO_DAY_START_HOUR && h < AUTO_NIGHT_START_HOUR) ? 'light' : 'dark';
    return `${base}-${variant}`;
}

// Soft diagonal sage gradient that sweeps the screen on theme change,
// masking the instant CSS-variable swap. Reused singleton, restarted
// per call; skipped entirely under prefers-reduced-motion.
function playThemeWipe() {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    let el = document.getElementById('theme-wipe');
    if (!el) {
        el = document.createElement('div');
        el.id = 'theme-wipe';
        el.className = 'theme-wipe';
        el.setAttribute('aria-hidden', 'true');
        document.body.appendChild(el);
    }
    el.classList.remove('play');
    void el.offsetWidth; // restart the animation
    el.classList.add('play');
}


// While Auto is selected, flip data-theme at the day/night boundaries.
// Cheap no-op the rest of the time (one localStorage read per minute).
setInterval(() => {
    if ((localStorage.getItem('auralyne_theme') || '') !== 'auto') return;
    const resolved = resolveAutoTheme();
    if (document.documentElement.dataset.theme !== resolved) {
        document.documentElement.dataset.theme = resolved;
        playThemeWipe();
    }
}, 60 * 1000);

// Per-model inference parameters. `slider: false` renders a numeric field only
// (huge or special-value ranges where a slider is meaningless).
// `restart: true` marks parameters that require a llama-server reload.
const MODEL_PARAM_FIELDS = {
    temperature:      { label: 'Temperature',    min: 0,    max: 2,      step: 0.01,  hint: 'Output randomness. 0 = fully deterministic (same prompt, same answer), 2 = maximum creativity. Recommended: 0.6–0.9 for chat, 0.2–0.5 for code and factual answers.' },
    top_p:            { label: 'Top P',          min: 0,    max: 1,      step: 0.01,  hint: 'Nucleus sampling: only the smallest set of tokens covering this cumulative probability is considered. Lower = more focused, higher = more diverse. Typical: 0.9–0.95.' },
    top_k:            { label: 'Top K',          min: 1,    max: 500,    step: 1,     hint: 'Considers only the K most probable tokens at each step. 0 or very high = effectively disabled. Typical: 20–80. Works together with Top P and Min P.' },
    min_p:            { label: 'Min P',          min: 0,    max: 1,      step: 0.01,  hint: 'Drops tokens whose probability is below this fraction of the top token\'s probability. Filters nonsense without being as aggressive as Top K. Typical: 0.02–0.1.' },
    repeat_penalty:   { label: 'Repeat penalty', min: 0.5,  max: 2,      step: 0.01,  hint: 'Penalizes tokens already generated, reducing repetitions. 1.0 = no penalty, >1 = less repetition (can hurt code), <1 = encourages repetition. Typical: 1.05–1.15.' },
    repeat_last_n:    { label: 'Repeat last N',  min: 0,    max: 4096,   step: 1,     hint: 'How many recent tokens the repetition penalty looks back at. 0 disables the penalty entirely. Higher = penalty applies further back in the text.' },
    presence_penalty: { label: 'Presence penalty', min: -2,  max: 2,      step: 0.01,  hint: 'Penalizes tokens that already appear anywhere in the text, encouraging new topics and vocabulary. Positive = more novelty, negative = more repetition. Typical: 0–0.5.' },
    max_tokens:       { label: 'Max tokens',     min: -1,   max: 200000, step: 1,     slider: false, hint: 'Maximum number of tokens the model may generate per response. -1 = unlimited (stops at natural end or context limit). Raise it for long documents, lower it for quick answers.' },
    seed:             { label: 'Seed',           min: -1,   max: 2147483647, step: 1, slider: false, hint: 'Random seed for reproducible generations. Same seed + same prompt = same output. -1 = new random seed every generation (recommended for chat).' },
    context_size:     { label: 'Context size',   min: 512,  max: 262144, step: 1024, restart: true, hint: 'Total token window shared by the prompt, conversation history and the response. Larger = longer memories but slower prefill and more VRAM. Match it to your GPU memory.' },
    gpu_layers:       { label: 'GPU layers',     min: -1,   max: 200,    step: 1,     slider: false, restart: true, hint: 'Number of model layers offloaded to the GPU. -1 = llama.cpp decides automatically. Increase if you have spare VRAM; decrease if the model does not fit.' },
    threads:          { label: 'Threads',        min: -1,   max: 64,     step: 1,     restart: true, hint: 'CPU threads used during generation. -1 = automatic (all physical cores). Only matters for the CPU-offloaded part of the model.' },
    threads_batch:    { label: 'Batch threads',  min: -1,   max: 64,     step: 1,     restart: true, hint: 'CPU threads dedicated to prompt/batch processing. -1 = automatic. Raising it speeds up long prompts on CPU-heavy setups.' },
    batch_size:       { label: 'Batch size',     min: 64,    max: 8192,   step: 64,    restart: true, hint: 'Tokens processed per batch during prompt ingestion. Larger = faster prefill but more memory. Must be >= Micro batch.' },
    micro_batch_size: { label: 'Micro batch',    min: 64,    max: 2048,   step: 64,    restart: true, hint: 'Sub-batch (ubatch) size for prompt processing. Smaller = less VRAM spike, slightly slower. Must be <= Batch size.' },
};

const KV_CACHE_TYPES = ['f16', 'bf16', 'q8_0', 'q5_0', 'q4_0', 'q4_1'];

const MODEL_CONFIG_SECTIONS = [
    {
        title: 'Sampling',
        restart: false,
        fields: ['temperature', 'top_p', 'top_k', 'min_p'],
    },
    {
        title: 'Penalties',
        restart: false,
        fields: ['repeat_penalty', 'repeat_last_n', 'presence_penalty'],
    },
    {
        title: 'Generation',
        restart: false,
        fields: ['max_tokens', 'seed'],
    },
    {
        title: 'Context',
        restart: true,
        fields: ['context_size'],
    },
    {
        title: 'KV cache',
        restart: true,
        selects: [
            { key: 'cache_type_k', label: 'K cache type', hint: 'Quantization of the key cache. q8_0 is a good speed/quality balance; f16 is lossless but uses more VRAM; q4_0 saves the most memory at a small quality cost.' },
            { key: 'cache_type_v', label: 'V cache type', hint: 'Quantization of the value cache. Same trade-offs as K cache. Keep both equal unless you need to fine-tune memory usage. Note: a quantized V cache requires Flash attention (auto-enabled).' },
        ],
    },
    {
        title: 'Performance & engine',
        restart: true,
        fields: ['gpu_layers', 'threads', 'threads_batch', 'batch_size', 'micro_batch_size'],
        toggle: { key: 'flash_attention', label: 'Flash attention', hint: 'Faster attention computation on compatible GPUs/CPUs. Usually keep enabled; disable only if you see artifacts or instability.' },
    },
];

const FLOAT_PARAM_KEYS = new Set(['temperature', 'top_p', 'min_p', 'repeat_penalty', 'presence_penalty']);

const DEFAULT_MODEL_SETTINGS = {
    temperature: 0.8,
    top_p: 0.95,
    top_k: 40,
    min_p: 0.05,
    presence_penalty: 0.0,
    repeat_penalty: 1.0,
    repeat_last_n: 64,
    max_tokens: -1,
    seed: -1,
    context_size: 0,
    batch_size: 2048,
    micro_batch_size: 512,
    gpu_layers: -1,
    flash_attention: false,
    threads: -1,
    threads_batch: -1,
    cache_type_k: 'q8_0',
    cache_type_v: 'q8_0',
    backend: 'auto',
};

export class SettingsPanel {
    constructor() {
        this.isOpen = false;
        this.userSettings = null;
        this.inferenceProfiles = [];
        this.modelStats = [];
        this.installedModels = [];
        this.view = VIEW_MAIN;
        this.configModel = null;
        this.configSettings = null;   // raw settings for the edited model
        this.configDirty = false;
        this.loading = false;
        // GPU Manager state
        this.gpuDevices = [];
        this.gpuStats = null;          // last GpuStatsSnapshot
        this.gpuStatsMap = {};         // dxgi_index -> GpuDynamicStats
        this.gpuAllocation = null;     // CurrentAllocation for loaded model
        this.gpuProfiles = [];
        this.gpuModelPlacements = {};  // model_name -> ModelGpuConfig
        this.gpuLoading = false;
        this.gpuModel = null;          // model edited in VIEW_GPU_CONFIG
        this.gpuDraft = null;          // GpuPlacement being edited
        this.gpuReport = null;         // last PlacementReport
        this.gpuListenersReady = false;
        // llama.cpp runtime manager state
        this.runtimeStatus = null;
        this.runtimeListenersReady = false;
        // BYOK provider state
        this.providers = [];
        this.providerPresets = [];
        this.expandedProviders = new Set();
        this.providerModels = {};      // provider_id -> ApiModelInfo[]
        this.providerForm = null;      // { mode: 'add'|'edit', provider, presetSlug }
    }

    async init() {
        console.log('[Settings] Initializing Settings panel');
        await this.loadUserSettings();
        this.bindEvents();
        this.bindGpuEvents();
        this.bindRuntimeEvents();
        this.loadRuntimeStatus();
    }

    // Runtime update manager: backend pushes `runtime_status_changed` on
    // every state transition; we re-render the Runtime section in place.
    bindRuntimeEvents() {
        if (this.runtimeListenersReady || !window.__TAURI__?.event) return;
        this.runtimeListenersReady = true;
        window.__TAURI__.event.listen('runtime_status_changed', (event) => {
            this.runtimeStatus = event.payload;
            if (this.isOpen && this.view === VIEW_MAIN) this.render();
        }).catch(() => {});
    }

    async loadRuntimeStatus() {
        try {
            this.runtimeStatus = await tauriClient.runtimeGetStatus();
        } catch (e) {
            console.error('[Runtime] status fetch failed:', e);
        }
    }

    renderRuntimeSection() {
        const s = this.runtimeStatus;
        if (!s) {
            return `
                <div class="settings-section">
                    <h2 class="settings-section-title">${t('Runtime')}</h2>
                    <p class="settings-section-desc">${t('llama.cpp engine updates — checking…')}</p>
                </div>`;
        }
        const stateLabels = {
            NOT_INSTALLED: t('Not installed'),
            CHECKING: t('Checking for updates…'),
            UP_TO_DATE: t('Up to date'),
            UPDATE_AVAILABLE: t('Update available'),
            DOWNLOADING: t('Downloading update…'),
            VERIFYING: t('Verifying download…'),
            EXTRACTING: t('Extracting…'),
            PENDING_ACTIVATION: t('Update ready'),
            ACTIVATING: t('Activating…'),
            ACTIVE: t('Active'),
            CLEANING: t('Cleaning up…'),
            OFFLINE: t('Offline — will retry next launch'),
            ERROR: t('Error'),
        };
        const label = stateLabels[s.state] || s.state;
        const pct = s.totalBytes > 0
            ? Math.min(100, Math.round((s.downloadedBytes / s.totalBytes) * 100))
            : null;
        const rows = [
            [t('Installed'), s.installedVersion ? `${s.installedVersion} (${s.installedBackend || '?'}, ${s.installedArch || '?'})` : t('none')],
            [t('Source'), s.source === 'managed' ? t('managed runtime') : (s.source === 'legacy' ? t('bundled runtime') : t('none'))],
            [t('Last check'), s.lastCheckAt ? new Date(s.lastCheckAt).toLocaleString() : t('never')],
            [t('Available'), s.availableVersion ? `${s.availableVersion} (${s.availableBackend || '?'})` : '—'],
        ];
        return `
            <div class="settings-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('Runtime')}</h2>
                    <span class="settings-badge ${s.state === 'ERROR' || s.state === 'OFFLINE' ? 'settings-badge-muted' : ''}">${this.escapeHtml(label)}</span>
                </div>
                <p class="settings-section-desc">${t('llama.cpp engine. Updates download in the background and apply on next launch — your current session is never interrupted.')}</p>
                <div class="settings-global-context">
                    ${rows.map(([k, v]) => `
                        <div class="settings-param-head">
                            <span class="settings-param-name"><span class="settings-param-label">${k}</span></span>
                            <span class="settings-param-value">${this.escapeHtml(String(v))}</span>
                        </div>`).join('')}
                    ${pct != null ? `
                        <div class="settings-param-head">
                            <span class="settings-param-name"><span class="settings-param-label">${t('Download')}</span></span>
                            <span class="settings-param-value">${pct}% — ${this.formatBytes(s.downloadedBytes)} / ${this.formatBytes(s.totalBytes)}</span>
                        </div>
                        <div class="marketplace-progress-bar"><div class="marketplace-progress-fill" style="width:${pct}%"></div></div>` : ''}
                    ${s.state === 'PENDING_ACTIVATION' ? `
                        <p class="settings-hint">${t("Une mise à jour llama.cpp est prête. Elle sera appliquée au prochain démarrage d'Auralyne.")}</p>` : ''}
                    ${s.error ? `<p class="settings-hint" style="color:var(--danger,#e5534b)">${this.escapeHtml(s.error)}</p>` : ''}
                    <div class="settings-param-head">
                        <span class="settings-param-name"><span class="settings-param-label">${t('Manual check')}</span></span>
                        <button type="button" class="settings-btn" id="settings-runtime-check">${t('Check now')}</button>
                    </div>
                </div>
            </div>`;
    }

    // Live GPU stats: the backend pushes `gpu-stats` every ~2s; we patch the
    // card DOM in place so sliders/inputs elsewhere are never disturbed.
    bindGpuEvents() {
        if (this.gpuListenersReady || !window.__TAURI__?.event) return;
        this.gpuListenersReady = true;
        gpuService.onStats((snapshot) => this.onGpuStats(snapshot)).catch(() => {});
        gpuService.onDevicesChanged(() => {
            this.loadGpuDevices().then(() => {
                if (this.isOpen && this.view === VIEW_MAIN) this.render();
            });
        }).catch(() => {});
    }

    onGpuStats(snapshot) {
        if (!snapshot) return;
        this.gpuStats = snapshot;
        this.gpuStatsMap = {};
        for (const d of snapshot.devices || []) this.gpuStatsMap[d.dxgi_index] = d;
        // Patch existing card nodes (main view or gpu config view)
        for (const [idx, st] of Object.entries(this.gpuStatsMap)) {
            const setText = (id, txt) => {
                const el = document.getElementById(id);
                if (el) el.textContent = txt;
            };
            const fmt = (v, suffix = '') => v == null ? t('Unavailable') : `${v}${suffix}`;
            const bytes = (v) => v == null ? t('Unavailable') : this.formatBytes(v);
            setText(`gpu-used-${idx}`, bytes(st.vram_used_bytes));
            setText(`gpu-avail-${idx}`, bytes(st.vram_available_bytes));
            setText(`gpu-util-${idx}`, fmt(st.utilization_percent == null ? null : `${Math.round(st.utilization_percent)} %`));
            setText(`gpu-temp-${idx}`, fmt(st.temperature_celsius == null ? null : `${Math.round(st.temperature_celsius)} °C`));
            setText(`gpu-power-${idx}`, fmt(st.power_watts == null ? null : `${Math.round(st.power_watts)} W`));
            const bar = document.getElementById(`gpu-vram-bar-${idx}`);
            const total = (this.gpuDevices.find(d => d.dxgi_index === Number(idx)) || {}).vram_total_bytes;
            if (bar && st.vram_used_bytes != null && total > 0) {
                bar.style.width = `${Math.min(100, (st.vram_used_bytes / total) * 100)}%`;
            }
        }
        const sysMem = document.getElementById('gpu-sysmem');
        if (sysMem && snapshot.system_memory) {
            const m = snapshot.system_memory;
            const used = m.total_phys_bytes - (m.avail_phys_bytes || 0);
            sysMem.textContent = `${t('System RAM')}: ${this.formatBytes(used)} / ${this.formatBytes(m.total_phys_bytes)}`;
        }
    }

    async loadGpuData() {
        this.gpuLoading = true;
        try {
            const [devices, alloc, profiles, placements] = await Promise.all([
                gpuService.listDevices().catch(e => { console.error('[GPU] listDevices:', e); return []; }),
                gpuService.getCurrentAllocation().catch(() => null),
                gpuService.listProfiles().catch(() => []),
                Promise.all((this.installedModels || []).map(m =>
                    gpuService.getModelPlacement(m.name).catch(() => null)
                )).then(list => {
                    const map = {};
                    list.forEach((cfg, i) => { if (cfg) map[this.installedModels[i].name] = cfg; });
                    return map;
                }),
            ]);
            this.gpuDevices = devices || [];
            this.gpuAllocation = alloc;
            this.gpuProfiles = profiles || [];
            this.gpuModelPlacements = placements || {};
            // Prime stats once; events keep it fresh afterwards.
            gpuService.getStats().then(s => this.onGpuStats(s)).catch(() => {});
        } finally {
            this.gpuLoading = false;
        }
    }

    async loadGpuDevices() {
        try {
            this.gpuDevices = await gpuService.listDevices();
        } catch (e) {
            console.error('[GPU] device refresh failed:', e);
        }
    }

    async loadUserSettings() {
        try {
            this.userSettings = await settingsService.getUserSettings();
            console.log('[Settings] User settings loaded:', this.userSettings);
        } catch (error) {
            console.error('[Settings] Failed to load user settings:', error);
            this.userSettings = {
                custom_instructions: '',
                use_default_instructions: true,
                developer_mode: false,
                inference_profile: 'custom',
                default_context_size: 12000,
                max_image_dimension: 1536,
                nickname: '',
                llama_autostart: false,
                llama_idle_timeout_minutes: 5,
                chat_retention_days: 30,
                language: ''
            };
        }
        // Backend-persisted language wins over a stale localStorage pick.
        const savedLang = this.userSettings?.language;
        if (savedLang && LANGS.includes(savedLang) && savedLang !== getLang()) {
            setLang(savedLang);
        }
    }

    async loadInferenceData() {
        this.loading = true;
        try {
            const [stats, profiles, models] = await Promise.all([
                settingsService.getModelInferenceStats().catch(e => {
                    console.error('[Settings] Failed to load inference stats:', e);
                    return [];
                }),
                settingsService.getInferenceProfiles().catch(e => {
                    console.error('[Settings] Failed to load inference profiles:', e);
                    return [];
                }),
                modelService.discover().catch(e => {
                    console.error('[Settings] Failed to discover models:', e);
                    return [];
                }),
            ]);
            this.modelStats = stats || [];
            this.inferenceProfiles = profiles || [];
            this.installedModels = models || [];
            console.log('[Settings] Loaded stats:', this.modelStats.length,
                'profiles:', this.inferenceProfiles.length,
                'installed:', this.installedModels.length);
        } finally {
            this.loading = false;
        }
    }

    bindEvents() {
    }

    // ---------- Modal ----------

    showModal({ title, message, actions }) {
        return new Promise((resolve) => {
            const overlay = document.createElement('div');
            overlay.className = 'settings-modal-overlay';
            overlay.innerHTML = `
                <div class="settings-modal" role="dialog" aria-modal="true">
                    <h3 class="settings-modal-title"></h3>
                    <p class="settings-modal-message"></p>
                    <div class="settings-modal-actions"></div>
                </div>`;
            overlay.querySelector('.settings-modal-title').textContent = title;
            overlay.querySelector('.settings-modal-message').textContent = message;
            const box = overlay.querySelector('.settings-modal-actions');
            const done = (value) => { overlay.remove(); resolve(value); };
            for (const a of actions) {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className = `settings-btn ${a.primary ? 'settings-btn-primary' : 'settings-btn-secondary'}`;
                btn.textContent = a.label;
                btn.addEventListener('click', () => done(a.value));
                box.appendChild(btn);
            }
            overlay.addEventListener('click', (e) => { if (e.target === overlay) done(null); });
            document.body.appendChild(overlay);
        });
    }

    // window.prompt() is unreliable in the WebView2 shell — use a real
    // modal with a text input instead.
    showInputModal({ title, label, initialValue, confirmLabel }) {
        return new Promise((resolve) => {
            const overlay = document.createElement('div');
            overlay.className = 'settings-modal-overlay';
            overlay.innerHTML = `
                <div class="settings-modal" role="dialog" aria-modal="true">
                    <h3 class="settings-modal-title"></h3>
                    <label class="settings-modal-label"></label>
                    <input type="text" class="settings-modal-input" />
                    <div class="settings-modal-actions"></div>
                </div>`;
            overlay.querySelector('.settings-modal-title').textContent = title;
            overlay.querySelector('.settings-modal-label').textContent = label;
            const input = overlay.querySelector('.settings-modal-input');
            input.value = initialValue || '';
            const box = overlay.querySelector('.settings-modal-actions');
            const done = (value) => { overlay.remove(); resolve(value); };
            const mk = (text, value, primary) => {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className = `settings-btn ${primary ? 'settings-btn-primary' : 'settings-btn-secondary'}`;
                btn.textContent = text;
                btn.addEventListener('click', () => done(value === 'confirm' ? input.value : value));
                box.appendChild(btn);
                return btn;
            };
            mk(t('Cancel'), null);
            const okBtn = mk(confirmLabel || t('Save'), 'confirm', true);
            input.addEventListener('keydown', (e) => {
                if (e.key === 'Enter') { e.preventDefault(); done(input.value); }
                if (e.key === 'Escape') done(null);
            });
            overlay.addEventListener('click', (e) => { if (e.target === overlay) done(null); });
            document.body.appendChild(overlay);
            input.focus();
            input.select();
        });
    }

    async guardUnsavedChanges(navigate) {
        if (!this.configDirty) { navigate(); return; }
        const choice = await this.showModal({
            title: t('Unsaved changes'),
            message: t('You have unsaved changes for {model}. Save them before leaving?', { model: this.displayModelName(this.configModel) }),
            actions: [
                { label: t('Cancel'), value: null },
                { label: t('Discard'), value: 'discard' },
                { label: t('Save & leave'), value: 'save', primary: true },
            ],
        });
        if (choice === 'save') {
            try { await this.saveModelConfig(); } catch (e) { console.error('[Settings] Save before leave failed:', e); }
            navigate();
        } else if (choice === 'discard') {
            navigate();
        }
    }

    async requestClose() {
        if (this.view === VIEW_MODEL_CONFIG && this.configModel) {
            await this.guardUnsavedChanges(() => this.close());
            return;
        }
        this.close();
    }

    async open() {
        console.log('[Settings] Opening Settings page');
        this.isOpen = true;
        this.view = VIEW_MAIN;
        this.configModel = null;
        this.gpuModel = null;
        this.gpuDraft = null;
        this.gpuReport = null;

        // Show the page instantly — data loads in the background and the
        // view re-renders once it arrives. Never block the UI on I/O.
        const chatContainer = document.querySelector('.chat-container');
        if (chatContainer) chatContainer.classList.add('hidden');
        // The sidebar stays visible: navigation happens through it.
        document.getElementById('app')?.classList.add('overlay-open');

        const settingsPage = document.getElementById('settings-page');
        if (settingsPage) {
            mountAppBackground(settingsPage);
            settingsPage.classList.remove('hidden');
        }

        try {
            this.render();
            await Promise.all([this.loadUserSettings(), this.loadInferenceData()]);
            this.loadGpuData().then(() => { if (this.isOpen && this.view === VIEW_MAIN) this.render(); });
            if (this.isOpen) this.render();
        } catch (e) {
            // Never leave the app stuck with the chat hidden and the panel
            // flagged open — rapid nav clicks must always be recoverable.
            console.error('[Settings] open() failed:', e);
            this.close();
        }
    }

    close() {
        console.log('[Settings] Closing Settings page');
        this.isOpen = false;
        this.view = VIEW_MAIN;
        this.configModel = null;
        this.gpuModel = null;
        this.gpuDraft = null;
        this.gpuReport = null;

        const chatContainer = document.querySelector('.chat-container');
        const sidebar = document.querySelector('.sidebar');
        if (chatContainer) chatContainer.classList.remove('hidden');
        if (sidebar) sidebar.classList.remove('hidden');
        document.getElementById('app')?.classList.remove('overlay-open');

        const settingsPage = document.getElementById('settings-page');
        if (settingsPage) settingsPage.classList.add('hidden');

        this.saveSettings();
    }

    async saveSettings() {
        if (this.userSettings) {
            try {
                await settingsService.updateUserSettings(this.userSettings);
                console.log('[Settings] User settings saved');
                // Let the app refresh derived UI (welcome greeting nickname).
                window.dispatchEvent(new CustomEvent('auralyne:settings-changed'));
            } catch (error) {
                console.error('[Settings] Failed to save user settings:', error);
            }
        }
    }

    // ---------- Rendering ----------

    render() {
        const content = document.getElementById('settings-page-content');
        if (!content) return;

        if (this.view === VIEW_MODEL_CONFIG && this.configModel) {
            content.innerHTML = this.renderModelConfigView();
            this.bindModelConfigEvents();
        } else if (this.view === VIEW_ALL_MODELS) {
            content.innerHTML = this.renderAllModelsView();
            this.bindAllModelsEvents();
        } else if (this.view === VIEW_GPU_CONFIG && this.gpuModel) {
            content.innerHTML = this.renderGpuConfigView();
            this.bindGpuConfigEvents();
        } else if (this.view === VIEW_PROVIDER_FORM) {
            content.innerHTML = this.renderProviderFormView();
            this.bindProviderFormEvents();
        } else {
            content.innerHTML = this.renderMainView();
            this.bindMainEvents();
        }
    }

    applyTheme(value) {
        localStorage.setItem('auralyne_theme', value);
        // A deliberate pick: OS-based theme sync must never override it.
        localStorage.setItem('auralyne_theme_src', 'user');
        if (value !== 'auto') {
            // Remember the decor variant (nature/plain) so Auto keeps it.
            localStorage.setItem('auralyne_theme_variant', value.split('-')[1] || 'nature');
        }
        document.documentElement.dataset.theme = value === 'auto' ? resolveAutoTheme() : value;
        playThemeWipe();
    }

    renderMainView() {
        const recent = this.modelStats.slice(0, 3);
        const useDefaultInstructions = this.userSettings?.use_default_instructions !== false;
        const customInstructions = this.userSettings?.custom_instructions || '';
        const nickname = this.userSettings?.nickname || '';
        const llamaAutostart = this.userSettings?.llama_autostart === true;
        const idleMinutes = this.clampIdleMinutes(this.userSettings?.llama_idle_timeout_minutes);
        return `
            <div class="settings-section">
                <h2 class="settings-section-title">${t('Profile')}</h2>
                <p class="settings-section-desc">${t('How Auralyne addresses you.')}</p>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-nickname">${t('Nickname')}</label>
                    <input type="text" id="setting-nickname" class="settings-text-input" maxlength="30"
                        placeholder="${t('e.g. Alex')}" value="${this.escapeHtml(nickname)}" />
                    <p class="settings-hint">${t('Shown in the greeting on the home screen: "Good evening Alex".')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Appearance')}</h2>
                <p class="settings-section-desc">${t('Color theme and pixel decor.')}</p>
                <div class="theme-swipe" id="theme-swipe">
                    <span class="theme-swipe-thumb" aria-hidden="true"></span>
                    <button type="button" class="theme-swipe-opt" data-theme="dark-nature">${t('Dark')}</button>
                    <button type="button" class="theme-swipe-opt" data-theme="light-nature">${t('Light')}</button>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label">${t('Pixel wildlife')}</label>
                    <div class="wildlife-grid" id="wildlife-grid">
                        <label class="wildlife-card ${currentSpecies() === 'off' ? 'selected' : ''}">
                            <input type="radio" name="auralyne-wildlife" value="off" ${currentSpecies() === 'off' ? 'checked' : ''} />
                            <span class="wildlife-preview wildlife-preview--off" aria-hidden="true"></span>
                            <span class="wildlife-name">${t('Off')}</span>
                        </label>
                        ${WILDLIFE_SPECIES.map(s => `
                        <label class="wildlife-card ${currentSpecies() === s.id ? 'selected' : ''}">
                            <input type="radio" name="auralyne-wildlife" value="${s.id}" ${currentSpecies() === s.id ? 'checked' : ''} />
                            <img class="wildlife-preview" src="${speciesPreviewDataURL(s.id)}" alt="" draggable="false" />
                            <span class="wildlife-name">${this.escapeHtml(t(s.label))}</span>
                        </label>`).join('')}
                    </div>
                    <p class="settings-hint">${t('One ambient animal species drifting behind the chat.')}</p>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-language">${t('Language')}</label>
                    <select id="setting-language" class="settings-text-input">
                        ${LANGS.map(l => `<option value="${l}" ${getLang() === l ? 'selected' : ''}>${LANG_NAMES[l]}</option>`).join('')}
                    </select>
                    <p class="settings-hint">${t('Interface and reply language — applies immediately.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Assistant')}</h2>
                <p class="settings-section-desc">${t('Personalize how Auralyne behaves in every conversation.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-use-default-instructions">${t('Use default instructions')}</label>
                            ${this.infoIcon(t('Built-in behavioral guidelines. Turn it off to inject your own personalized instructions below instead.'))}
                        </span>
                        <div class="settings-toggle">
                            <input type="checkbox" id="setting-use-default-instructions" class="settings-toggle-checkbox" ${useDefaultInstructions ? 'checked' : ''} />
                            <label for="setting-use-default-instructions" class="settings-toggle-label"></label>
                        </div>
                    </div>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-custom-instructions">${t('Personal instructions')}</label>
                    <textarea id="setting-custom-instructions" class="settings-textarea" rows="5"
                        placeholder="${t('e.g. Always answer in French. I\'m a Rust developer — prefer concise, technical answers.')}"
                        ${useDefaultInstructions ? 'disabled' : ''}>${this.escapeHtml(customInstructions)}</textarea>
                    <p class="settings-hint">${t('Added to every prompt while default instructions are off. Keep it short — it is part of each request.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('Recent models')}</h2>
                    <button class="settings-link-btn" id="settings-show-all-models">${t('Show all models')}</button>
                </div>
                ${this.renderModelGrid(recent, false)}
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Inference')}</h2>
                <p class="settings-section-desc">${t('Global generation profile. Priority: model configuration &gt; profile &gt; defaults.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-default-context">${t('Default context')}</label>
                            ${this.infoIcon(t('Token window used by models without a custom context size. Steps of 4 000, up to 128 000. Applies on the next model load or immediately if the current model has no custom settings.'))}
                        </span>
                        <span class="settings-param-value" id="setting-default-context-value">${this.formatContextSize(this.userSettings?.default_context_size)}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-default-context-slider"
                        min="4000" max="128000" step="4000"
                        value="${this.effectiveDefaultContext()}" />
                    <p class="settings-hint">${t('Models with a custom context size keep their own value.')}</p>
                </div>
                <div class="settings-profile-grid">
                    ${this.inferenceProfiles.map(p => this.renderProfileCard(p)).join('')}
                </div>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-paste-threshold">${t('Paste threshold')}</label>
                            ${this.infoIcon(t('Pasted plain text longer than this many characters is stored as a Paste Vault document (data/pastes) instead of being sent inline. Documents expire after 30 days.'))}
                        </span>
                        <span class="settings-param-value" id="setting-paste-threshold-value">${this.formatPasteThreshold(this.userSettings?.paste_threshold)}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-paste-threshold"
                        min="500" max="8000" step="100"
                        value="${this.clampPasteThreshold(this.userSettings?.paste_threshold)}" />
                    <p class="settings-hint">${t('Documents are kept for 30 days, then moved to the recoverable trash.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Inference engine')}</h2>
                <p class="settings-section-desc">${t('When llama.cpp runs and how long it stays loaded in memory.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-llama-autostart">${t('Start llama.cpp at launch')}</label>
                            ${this.infoIcon(t('Load the model as soon as Auralyne opens instead of waiting for your first message. Uses RAM/VRAM while the app is running, even when idle.'))}
                        </span>
                        <div class="settings-toggle">
                            <input type="checkbox" id="setting-llama-autostart" class="settings-toggle-checkbox" ${llamaAutostart ? 'checked' : ''} />
                            <label for="setting-llama-autostart" class="settings-toggle-label"></label>
                        </div>
                    </div>
                </div>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-llama-idle">${t('Unload after inactivity')}</label>
                            ${this.infoIcon(t('Stop llama-server after this many minutes without a message to free memory. Your next message cold-starts the model again automatically.'))}
                        </span>
                        <span class="settings-param-value" id="setting-llama-idle-value">${idleMinutes} min</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-llama-idle"
                        min="1" max="120" step="1" value="${idleMinutes}" />
                    <p class="settings-hint">${t('1–120 minutes. The watchdog checks every 30 seconds and never unloads mid-generation.')}</p>
                </div>
            </div>

            ${this.renderProvidersSection()}

            ${this.renderRuntimeSection()}

            <div class="settings-section" id="gpu-manager-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('GPU Manager')}</h2>
                    ${this.gpuLoading ? `<span class="settings-badge settings-badge-muted">${t('detecting…')}</span>` : ''}
                </div>
                <p class="settings-section-desc">${t('Detected accelerators, live VRAM usage and per-model hardware placement.')}</p>
                ${this.renderGpuSection()}
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Chats')}</h2>
                <p class="settings-section-desc">${t('Retention and cleanup of your conversations.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-chat-retention">${t('Auto-delete chats')}</label>
                            ${this.infoIcon(t('Chats with no activity for this many days are permanently deleted, along with their messages. The check runs at every launch and whenever you change this value. Range: 10–365 days.'))}
                        </span>
                        <span class="settings-param-value" id="setting-chat-retention-value">${this.clampChatRetention(this.userSettings?.chat_retention_days)} ${t('days')}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-chat-retention"
                        min="10" max="365" step="1"
                        value="${this.clampChatRetention(this.userSettings?.chat_retention_days)}" />
                    <p class="settings-hint">${t('Based on the last activity in each chat. The chat currently open is never deleted.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Images')}</h2>
                <p class="settings-section-desc">${t('Vision model image size limit.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-max-image-dimension">${t('Max image dimension')}</label>
                            ${this.infoIcon(t('Maximum width/height for attached images (pixels). Larger images are rejected. Typical: 1536 (SDXL/CLIP standard). Lower = faster, Higher = more detail.'))}
                        </span>
                        <span class="settings-param-value" id="setting-max-image-dimension-value">${this.userSettings?.max_image_dimension || 1536} px</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-max-image-dimension"
                        min="512" max="4096" step="128"
                        value="${this.userSettings?.max_image_dimension || 1536}" />
                    <p class="settings-hint">${t('Images exceeding this dimension in width or height are rejected.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Command permissions')}</h2>
                <p class="settings-section-desc">${t('Categories the assistant is allowed to run without asking. Grants are per command type (npm, git, python…) and scoped to a chat, a workspace or the whole app.')}</p>
                <div id="permissions-list" class="permissions-list">
                    <p class="settings-hint">${t('Loading…')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Application')}</h2>
                <p class="settings-section-desc">${t('First-run setup and app-level actions.')}</p>
                <div class="settings-global-context">
                    <button type="button" id="settings-rerun-onboarding" class="settings-btn settings-btn-secondary">
                        ${t('Re-run first-time setup')}
                    </button>
                    <p class="settings-hint">${t('Restarts the installation wizard (runtime check, model download). Your chats, settings and installed models are kept.')}</p>
                </div>
            </div>

            <div class="settings-section settings-danger-section">
                <h2 class="settings-section-title settings-danger-title">${t('Danger zone')}</h2>
                <p class="settings-section-desc">${t('Irreversible actions — every button asks for confirmation and cannot be undone.')}</p>
                <div class="settings-danger-list">
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Reset the entire app')}</span>
                            ${this.infoIcon(t('Factory reset: wipes every chat, model, setting, MCP connection and workspace, then restarts the app like a fresh install. The llama.cpp runtime is kept.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-reset">${t('Reset app')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all chats')}</span>
                            ${this.infoIcon(t('Permanently deletes every conversation and its messages. Workspaces are kept but become empty.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-chats">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all models')}</span>
                            ${this.infoIcon(t('Permanently deletes every downloaded model file (several GB). They can be re-downloaded from the marketplace later.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-models">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all MCP connections')}</span>
                            ${this.infoIcon(t('Removes every configured MCP server (Outlook, Drive, Discord…). Their tools disappear from chats immediately.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-mcp">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all workspaces')}</span>
                            ${this.infoIcon(t('Permanently deletes every workspace and its files/instructions. Chats inside them are removed too.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-workspaces">${t('Delete all')}</button>
                    </div>
                </div>
            </div>
        `;
    }

    async loadPermissionsSection() {
        const container = document.getElementById('permissions-list');
        if (!container) return;
        try {
            const grants = await tauriClient.listCommandPermissions();
            if (!grants || grants.length === 0) {
                container.innerHTML = `<p class="settings-hint">${t('No permissions granted yet. Approvals you grant with "always allow" will appear here.')}</p>`;
                return;
            }
            const scopeLabel = (g) => g.scope === 'global' ? t('App') : g.scope === 'workspace' ? `${t('Workspace')} #${g.workspace_id}` : `${t('Chat')} #${g.conv_id}`;
            container.innerHTML = grants.map(g => `
                <div class="permission-grant" data-id="${g.id}">
                    <div class="permission-grant-info">
                        <span class="permission-grant-category">${this.escapeHtml(g.category)}</span>
                        <span class="permission-grant-scope">${this.escapeHtml(scopeLabel(g))}</span>
                        <span class="permission-grant-date">${this.escapeHtml((g.created_at || '').slice(0, 10))}</span>
                    </div>
                    <button type="button" class="permission-grant-revoke" data-id="${g.id}">${t('Revoke')}</button>
                </div>
            `).join('');
            container.querySelectorAll('.permission-grant-revoke').forEach(btn => {
                btn.addEventListener('click', async () => {
                    btn.disabled = true;
                    try {
                        await tauriClient.revokeCommandPermission(Number(btn.dataset.id));
                        this.showToast(t('Permission revoked'));
                        this.loadPermissionsSection();
                    } catch (e) {
                        btn.disabled = false;
                        this.showToast(t('Failed to revoke permission'));
                    }
                });
            });
        } catch (e) {
            container.innerHTML = `<p class="settings-hint">${t('Could not load permissions.')}</p>`;
        }
    }

    renderAllModelsView() {
        // Merge: models with usage stats + installed models never used
        const usedNames = new Set(this.modelStats.map(s => s.model_name));
        const unused = this.installedModels
            .filter(m => !usedNames.has(m.name))
            .map(m => ({ model_name: m.name, samples: 0, is_installed: true, _never_used: true }));
        const all = [...this.modelStats, ...unused];

        return `
            <div class="settings-section">
                <div class="settings-section-head">
                    <button class="settings-back-link" id="settings-back-to-main">← ${t('Back')}</button>
                    <h2 class="settings-section-title">${t('All used models')}</h2>
                </div>
                ${this.renderModelGrid(all, true)}
            </div>
        `;
    }

    renderModelGrid(models, showAll) {
        if (this.loading) {
            return `<div class="settings-empty"><div class="settings-spinner"></div><p>${t('Loading…')}</p></div>`;
        }
        if (models.length === 0) {
            return `<div class="settings-empty">
                <svg class="settings-empty-icon" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M12 2 2 7l10 5 10-5-10-5Z"/><path d="M2 17l10 5 10-5"/><path d="M2 12l10 5 10-5"/>
                </svg>
                <p class="settings-empty-title">${t('No model used yet')}</p>
                <p class="settings-empty-desc">${t('Inference stats will appear here after your first generations.')}</p>
            </div>`;
        }
        return `<div class="settings-model-grid">
            ${models.map(s => this.renderModelCard(s, showAll)).join('')}
        </div>`;
    }

    renderModelCard(stats, showDetails) {
        const name = this.displayModelName(stats.model_name);
        const prefill = stats.avg_prefill_tokens_per_sec != null
            ? `${stats.avg_prefill_tokens_per_sec.toFixed(0)} t/s` : '—';
        const gen = stats.avg_generation_tokens_per_sec != null
            ? `${stats.avg_generation_tokens_per_sec.toFixed(1)} t/s` : '—';
        const lastUsed = stats.last_used_at
            ? this.relativeTime(stats.last_used_at) : t('never used');

        const badges = [];
        if (stats.is_installed === false) badges.push(`<span class="settings-badge settings-badge-muted">${t('removed')}</span>`);
        if (stats._never_used) badges.push(`<span class="settings-badge settings-badge-muted">${t('never used')}</span>`);
        else if (stats.samples > 0) badges.push(`<span class="settings-badge">${stats.samples} ${t('run')}${stats.samples > 1 ? 's' : ''}</span>`);

        return `
            <button class="settings-model-card" data-model="${this.escapeHtml(stats.model_name)}" type="button">
                <div class="settings-model-card-top">
                    <span class="settings-model-card-name">${this.escapeHtml(name)}</span>
                    ${badges.join('')}
                </div>
                <div class="settings-model-card-stats">
                    <div class="settings-model-card-stat">
                        <span class="settings-model-card-stat-label">${t('Prefill')}</span>
                        <span class="settings-model-card-stat-value">${prefill}</span>
                    </div>
                    <div class="settings-model-card-stat">
                        <span class="settings-model-card-stat-label">${t('Generation')}</span>
                        <span class="settings-model-card-stat-value">${gen}</span>
                    </div>
                </div>
                <div class="settings-model-card-meta">
                    ${showDetails ? `${t('Last used:')} ${this.escapeHtml(lastUsed)}` : `${this.escapeHtml(lastUsed)}`}
                </div>
            </button>
        `;
    }

    renderProfileCard(profile) {
        const active = this.userSettings?.inference_profile === profile.id;
        const isCustom = profile.id === 'custom';
        const paramsHtml = isCustom
            ? `<p class="settings-profile-card-note">${t('No global profile — default values or per-model configuration apply.')}</p>`
            : `<div class="settings-profile-params">
                ${this.profileParam(t('Temperature'), profile.temperature)}
                ${this.profileParam(t('Top P'), profile.top_p)}
                ${this.profileParam(t('Top K'), profile.top_k)}
                ${this.profileParam(t('Min P'), profile.min_p)}
                ${this.profileParam(t('Repeat'), profile.repeat_penalty)}
            </div>`;
        return `
            <button class="settings-profile-card ${active ? 'active' : ''}" data-profile="${profile.id}" type="button">
                <div class="settings-profile-card-head">
                    <span class="settings-profile-card-name">${this.escapeHtml(profile.label)}</span>
                    ${active ? `<span class="settings-profile-check" title="${t('Active profile')}">✓</span>` : ''}
                </div>
                <p class="settings-profile-card-desc">${this.escapeHtml(profile.description)}</p>
                ${paramsHtml}
            </button>
        `;
    }

    effectiveDefaultContext() {
        const v = parseInt(this.userSettings?.default_context_size, 10);
        return Number.isFinite(v) && v > 0 ? v : 12000;
    }

    formatContextSize(value) {
        const parsed = parseInt(value, 10);
        const v = Number.isFinite(parsed) && parsed > 0 ? parsed : 12000;
        return `${v.toLocaleString(getLang() || 'en')} ${t('tokens')}`;
    }

    clampPasteThreshold(value) {
        const v = parseInt(value, 10);
        if (!Number.isFinite(v) || v <= 0) return 2000;
        return Math.min(8000, Math.max(500, v));
    }

    formatPasteThreshold(value) {
        return `${this.clampPasteThreshold(value).toLocaleString(getLang() || 'en')} ${t('chars')}`;
    }

    clampIdleMinutes(value) {
        const v = parseInt(value, 10);
        if (!Number.isFinite(v) || v <= 0) return 5;
        return Math.min(120, Math.max(1, v));
    }

    clampChatRetention(value) {
        const v = parseInt(value, 10);
        if (!Number.isFinite(v) || v <= 0) return 30;
        return Math.min(365, Math.max(10, v));
    }

    profileParam(label, value) {
        return `<div class="settings-profile-param">
            <span class="settings-profile-param-label">${label}</span>
            <span class="settings-profile-param-value">${this.formatParam(value)}</span>
        </div>`;
    }

    formatParam(value) {
        const n = Number(value);
        if (!Number.isFinite(n)) return String(value);
        return String(parseFloat(n.toFixed(3)));
    }

    renderModelConfigView() {
        const name = this.displayModelName(this.configModel);
        // context_size <= 0 means "inherit the global default context"
        const globalCtx = this.effectiveDefaultContext();
        const s = { ...DEFAULT_MODEL_SETTINGS, context_size: globalCtx, ...(this.configSettings || {}) };
        // context_size = 0 means "inherit global default": display the
        // effective value (the save logic preserves the 0 sentinel).
        if (s.context_size <= 0) s.context_size = globalCtx;
        const installed = this.installedModels.some(m => m.name === this.configModel);
        const family = this.modelFamily(this.configModel);

        return `
            <div class="settings-config">
                <div class="settings-config-head">
                    <button class="settings-back-link" id="settings-config-back">← ${t('All models')}</button>
                    <div class="settings-config-title">
                        <h2 class="settings-config-name">${this.escapeHtml(name)}</h2>
                        <p class="settings-config-sub">${family ? `${this.escapeHtml(family)} · ` : ''}${t('Settings specific to this model — they take priority over the global profile.')}</p>
                    </div>
                    ${installed
                        ? `<div class="settings-config-head-actions">
                            <button class="settings-btn settings-btn-secondary" id="settings-config-rename" type="button">${t('Rename')}</button>
                            <button class="settings-btn settings-btn-danger" id="settings-config-delete" type="button">${t('Delete')}</button>
                        </div>`
                        : `<span class="settings-badge settings-badge-muted">${t('model removed')}</span>`}
                </div>

                <div class="settings-config-grid">
                    ${MODEL_CONFIG_SECTIONS.map(section => this.renderConfigSection(section, s)).join('')}
                </div>

                <div class="settings-config-footer">
                    <div class="settings-config-actions">
                        <button class="settings-btn settings-btn-secondary" id="settings-config-reset" type="button">${t('Reset')}</button>
                        <button class="settings-btn settings-btn-primary" id="settings-config-save" type="button">${t('Save & apply')}</button>
                    </div>
                </div>
                <div class="settings-toast" id="settings-toast"></div>
            </div>
        `;
    }

    renderConfigSection(section, s) {
        const badge = section.restart
            ? `<span class="settings-badge settings-badge-warn">${t('Restart required')}</span>`
            : `<span class="settings-badge settings-badge-muted">${t('No restart')}</span>`;
        return `
            <section class="settings-config-section">
                <header class="settings-config-section-head">
                    <h3 class="settings-config-section-title">${t(section.title)}</h3>
                    ${badge}
                </header>
                <div class="settings-config-params">
                    ${(section.fields || []).map(key => this.renderParamField(key, s[key])).join('')}
                    ${(section.selects || []).map(sel => this.renderSelectParam(sel, s[sel.key])).join('')}
                    ${section.toggle ? this.renderToggleParam(section.toggle, s[section.toggle.key], this.isFlashAttentionForced(s)) : ''}
                </div>
            </section>
        `;
    }

    infoIcon(hint) {
        return `<span class="settings-info">
            <svg class="settings-info-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
                <circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="7.5" r="0.6" fill="currentColor" stroke="none"/>
            </svg>
            <span class="settings-info-tip" role="tooltip">${this.escapeHtml(hint)}</span>
        </span>`;
    }

    // Uniform value field width: fits 8+ digits; context_size gets extra room.
    paramInputWidth(key) {
        return key === 'context_size' ? 13 : 10;
    }

    renderParamField(key, value) {
        const f = MODEL_PARAM_FIELDS[key];
        const isFloat = FLOAT_PARAM_KEYS.has(key);
        const display = isFloat ? parseFloat(Number(value).toFixed(3)) : Math.round(value);
        const width = this.paramInputWidth(key);

        const head = `
            <div class="settings-param-head">
                <span class="settings-param-name">
                    <label class="settings-param-label" for="cfg-${key}">${t(f.label)}</label>
                    ${this.infoIcon(t(f.hint))}
                </span>
                <input type="number" class="settings-number-input" id="cfg-${key}"
                    style="width:${width}ch" value="${display}" min="${f.min}" max="${f.max}" step="${f.step}" />
            </div>`;

        if (f.slider === false) {
            return `
                <div class="settings-param" data-field="${key}">
                    ${head}
                </div>
            `;
        }

        return `
            <div class="settings-param" data-field="${key}">
                ${head}
                <input type="range" class="settings-range" id="cfg-${key}-slider"
                    min="${f.min}" max="${f.max}" step="${f.step}" value="${display}" />
            </div>
        `;
    }

    // llama.cpp refuses quantized KV caches (q*/iq*) with flash attention
    // disabled — the backend forces FA on in that case, so the UI must show
    // it as enabled and locked to stay consistent with what actually runs.
    isFlashAttentionForced(s) {
        const quantized = (t) => typeof t === 'string' && (t.startsWith('q') || t.startsWith('iq'));
        return quantized(s.cache_type_k) || quantized(s.cache_type_v);
    }

    renderToggleParam(toggle, checked, forced = false) {
        const effective = checked || forced;
        const hint = forced
            ? `${t(toggle.hint)} ${t('Required: quantized KV cache cannot run without flash attention.')}`
            : t(toggle.hint);
        return `
            <div class="settings-param settings-param-toggle" data-field="${toggle.key}">
                <div class="settings-param-head">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="cfg-${toggle.key}">${t(toggle.label)}</label>
                        ${this.infoIcon(hint)}
                    </span>
                    <div class="settings-toggle">
                        <input type="checkbox" id="cfg-${toggle.key}" class="settings-toggle-checkbox" ${effective ? 'checked' : ''} ${forced ? 'disabled' : ''} />
                        <label for="cfg-${toggle.key}" class="settings-toggle-label"></label>
                    </div>
                </div>
            </div>
        `;
    }

    renderSelectParam(sel, value) {
        const current = KV_CACHE_TYPES.includes(value) ? value : 'q8_0';
        const options = KV_CACHE_TYPES
            .map(t => `<option value="${t}" ${t === current ? 'selected' : ''}>${t}</option>`)
            .join('');
        return `
            <div class="settings-param" data-field="${sel.key}">
                <div class="settings-param-head">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="cfg-${sel.key}">${t(sel.label)}</label>
                        ${this.infoIcon(t(sel.hint))}
                    </span>
                    <select class="settings-select" id="cfg-${sel.key}">${options}</select>
                </div>
            </div>
        `;
    }

    // ---------- Events ----------

    // ---------- BYOK providers ----------

    protocolLabel(protocol) {
        return {
            openai_compat: 'OpenAI-compatible',
            anthropic: 'Anthropic',
            gemini: 'Gemini',
        }[protocol] || protocol || '';
    }

    // Preset slug for a stored provider: preset connections reuse their
    // slug as id; custom connections get a uuid.
    presetSlugFor(provider) {
        return this.providerPresets.some(p => p.slug === provider.id) ? provider.id : 'custom';
    }

    renderProvidersSection() {
        const rows = this.providers.map(p => this.renderProviderRow(p)).join('');
        return `
            <div class="settings-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('AI providers')}</h2>
                    <button type="button" class="settings-btn settings-btn-secondary" id="providers-add-btn">${t('Add provider')}</button>
                </div>
                <p class="settings-section-desc">${t('Bring your own API keys. Connected providers expose their models in the chat model picker next to local models. Keys are stored encrypted and never leave this device.')}</p>
                <div id="providers-list" class="providers-list">
                    ${this.providers.length === 0
                        ? `<p class="settings-hint">${t('No provider connected yet — add one to use cloud models.')}</p>`
                        : rows}
                </div>
            </div>`;
    }

    renderProviderRow(p) {
        const expanded = this.expandedProviders.has(p.id);
        const modelsBlock = expanded ? this.renderProviderModelsBlock(p.id) : '';
        return `
            <div class="provider-row" data-provider-id="${this.escapeHtml(p.id)}">
                <div class="provider-row-head">
                    <div class="provider-row-info">
                        <span class="provider-row-name">${this.escapeHtml(p.name)}</span>
                        <span class="provider-row-meta">
                            ${this.escapeHtml(this.protocolLabel(p.protocol))}
                            ${p.has_key ? (p.key_hint ? ` · ${this.escapeHtml(p.key_hint)}` : '') : ` · ${t('no key')}`}
                            · ${p.model_count} ${t('models')}
                        </span>
                        ${p.last_error ? `<span class="provider-row-error">${this.escapeHtml(p.last_error)}</span>` : ''}
                    </div>
                    <div class="provider-row-actions">
                        <div class="settings-toggle" title="${t('Enabled')}">
                            <input type="checkbox" id="provider-enabled-${this.escapeHtml(p.id)}" class="settings-toggle-checkbox provider-enabled-toggle" ${p.enabled ? 'checked' : ''} />
                            <label for="provider-enabled-${this.escapeHtml(p.id)}" class="settings-toggle-label"></label>
                        </div>
                        <button type="button" class="settings-btn settings-btn-secondary provider-test-btn">${t('Test')}</button>
                        <button type="button" class="settings-btn settings-btn-secondary provider-models-btn">${expanded ? t('Hide models') : t('Models')}</button>
                        <button type="button" class="settings-btn settings-btn-secondary provider-edit-btn">${t('Edit')}</button>
                        <button type="button" class="settings-btn settings-btn-danger provider-delete-btn">${t('Delete')}</button>
                    </div>
                </div>
                ${modelsBlock}
            </div>`;
    }

    renderProviderModelsBlock(providerId) {
        const models = this.providerModels[providerId];
        if (!models) {
            return `<div class="provider-models" id="provider-models-${this.escapeHtml(providerId)}"><p class="settings-hint">${t('Loading…')}</p></div>`;
        }
        if (models.length === 0) {
            return `<div class="provider-models" id="provider-models-${this.escapeHtml(providerId)}"><p class="settings-hint">${t('No models cached — press Test or refresh to fetch the catalog.')}</p></div>`;
        }
        return `<div class="provider-models" id="provider-models-${this.escapeHtml(providerId)}">
            ${models.map(m => `
                <div class="provider-model-row">
                    <span class="provider-model-name" title="${this.escapeHtml(m.model_id)}">${this.escapeHtml(m.display_name || m.model_id)}</span>
                    <button type="button" class="settings-btn settings-btn-secondary provider-model-use" data-model-id="${this.escapeHtml(m.model_id)}">${t('Use')}</button>
                </div>`).join('')}
        </div>`;
    }

    async loadProvidersSection() {
        const container = document.getElementById('providers-list');
        if (!container) return;
        try {
            const [providers, presets] = await Promise.all([
                providerService.list(),
                this.providerPresets.length ? Promise.resolve(this.providerPresets) : providerService.presets(),
            ]);
            this.providers = providers || [];
            this.providerPresets = presets || [];
            // Drop cached models of deleted providers
            const ids = new Set(this.providers.map(p => p.id));
            for (const k of Object.keys(this.providerModels)) {
                if (!ids.has(k)) delete this.providerModels[k];
            }
            // Re-render just the list, preserving the rest of the page.
            const section = container.closest('.settings-section');
            if (section) {
                section.outerHTML = this.renderProvidersSection();
                this.bindProviderListEvents();
            }
        } catch (e) {
            console.error('[Settings] Failed to load providers:', e);
            container.innerHTML = `<p class="settings-hint">${t('Failed to load providers.')}</p>`;
        }
    }

    bindProviderListEvents() {
        const addBtn = document.getElementById('providers-add-btn');
        if (addBtn) {
            addBtn.addEventListener('click', () => {
                this.providerForm = { mode: 'add', provider: null, presetSlug: null };
                this.view = VIEW_PROVIDER_FORM;
                this.render();
            });
        }
        document.querySelectorAll('.provider-row').forEach(row => {
            const pid = row.dataset.providerId;
            const provider = this.providers.find(p => p.id === pid);
            if (!provider) return;

            row.querySelector('.provider-enabled-toggle')?.addEventListener('change', async (e) => {
                try {
                    await providerService.setEnabled(pid, e.target.checked);
                    provider.enabled = e.target.checked;
                    this.showToast(e.target.checked ? t('Provider enabled') : t('Provider disabled'));
                    // If the disabled provider was the active engine the
                    // backend already fell back to local — refresh the app.
                    window.__auralyneApp?.loadModelsForPicker?.();
                } catch (err) {
                    e.target.checked = !e.target.checked;
                    this.showToast(t('Failed to update provider') + ': ' + err, true);
                }
            });

            row.querySelector('.provider-test-btn')?.addEventListener('click', async (e) => {
                const btn = e.currentTarget;
                btn.disabled = true;
                btn.textContent = t('Testing…');
                try {
                    const res = await providerService.test(pid);
                    if (res.ok) {
                        this.showToast(`${t('Connection OK')} — ${res.model_count ?? (res.models?.length ?? 0)} ${t('models')}`);
                    } else {
                        this.showToast(`${t('Connection failed')}: ${res.error || t('unknown error')}`, true);
                    }
                    await this.loadProvidersSection();
                } catch (err) {
                    this.showToast(t('Test failed') + ': ' + err, true);
                } finally {
                    btn.disabled = false;
                }
            });

            row.querySelector('.provider-models-btn')?.addEventListener('click', async () => {
                if (this.expandedProviders.has(pid)) {
                    this.expandedProviders.delete(pid);
                } else {
                    this.expandedProviders.add(pid);
                    if (!this.providerModels[pid]) {
                        const block = document.getElementById(`provider-models-${pid}`);
                        if (block) block.innerHTML = `<p class="settings-hint">${t('Loading…')}</p>`;
                        try {
                            // Live fetch: hits the provider catalog and
                            // refreshes the DB cache the picker reads.
                            this.providerModels[pid] = await providerService.refreshModels(pid);
                        } catch (e) {
                            console.error('[Settings] model fetch failed:', e);
                            try {
                                this.providerModels[pid] = await providerService.models(pid);
                            } catch (_) {
                                this.providerModels[pid] = [];
                            }
                        }
                    }
                }
                await this.loadProvidersSection();
            });

            row.querySelector('.provider-edit-btn')?.addEventListener('click', () => {
                this.providerForm = {
                    mode: 'edit',
                    provider,
                    presetSlug: this.presetSlugFor(provider),
                };
                this.view = VIEW_PROVIDER_FORM;
                this.render();
            });

            row.querySelector('.provider-delete-btn')?.addEventListener('click', async () => {
                const ok = await this.showModal({
                    title: t('Delete provider'),
                    message: t('Remove "{name}" and its cached models? The API key is deleted from this device. Chats already sent are unaffected.', { name: provider.name }),
                    actions: [
                        { label: t('Cancel'), value: null },
                        { label: t('Delete'), value: 'confirm', primary: true },
                    ],
                });
                if (ok !== 'confirm') return;
                try {
                    await providerService.remove(pid);
                    this.showToast(t('Provider deleted'));
                    await this.loadProvidersSection();
                    window.__auralyneApp?.loadModelsForPicker?.();
                } catch (err) {
                    this.showToast(t('Delete failed') + ': ' + err, true);
                }
            });
        });

        // "Use" buttons inside expanded model lists
        document.querySelectorAll('.provider-model-use').forEach(btn => {
            btn.addEventListener('click', async () => {
                const row = btn.closest('.provider-row');
                const pid = row?.dataset.providerId;
                const modelId = btn.dataset.modelId;
                if (!pid || !modelId) return;
                const provider = this.providers.find(p => p.id === pid);
                const model = (this.providerModels[pid] || []).find(m => m.model_id === modelId);
                const label = model?.display_name || modelId;
                try {
                    await window.__auralyneApp?.selectApiModelEntry?.(pid, modelId, label);
                    this.close();
                } catch (err) {
                    this.showToast(t('Failed to select model') + ': ' + err, true);
                }
            });
        });
    }

    // Runs a live connection test after a provider is added or its key is
    // replaced: reports the outcome, refreshes the cached catalog (the
    // backend stores models on success) and reloads the model picker.
    async autoTestProvider(pid) {
        try {
            const res = await providerService.test(pid);
            if (res.ok) {
                this.showToast(`${t('Connection OK')} — ${res.model_count ?? (res.models?.length ?? 0)} ${t('models')}`);
            } else {
                this.showToast(`${t('Connection failed')}: ${res.error || t('unknown error')}`, true);
            }
        } catch (err) {
            this.showToast(t('Test failed') + ': ' + err, true);
        }
        await this.loadProvidersSection();
        window.__auralyneApp?.loadModelsForPicker?.();
    }

    // ---------- Provider add/edit form ----------

    renderProviderFormView() {
        const f = this.providerForm || { mode: 'add', provider: null, presetSlug: null };
        const isEdit = f.mode === 'edit';
        const provider = f.provider;
        const isCustom = isEdit ? this.presetSlugFor(provider) === 'custom' : f.presetSlug === 'custom';
        const presets = this.providerPresets;
        const selectedPreset = presets.find(p => p.slug === f.presetSlug);

        const presetCards = isEdit ? '' : presets.map(p => `
            <button type="button" class="provider-preset-card ${f.presetSlug === p.slug ? 'selected' : ''}" data-preset="${this.escapeHtml(p.slug)}">
                <span class="provider-preset-name">${this.escapeHtml(p.name || p.display_name)}</span>
                <span class="provider-preset-desc">${this.escapeHtml(p.description)}</span>
            </button>`).join('');

        return `
            <div class="settings-config">
                <div class="settings-config-head">
                    <button class="settings-back-link" id="provider-form-back">← ${t('AI providers')}</button>
                    <div class="settings-config-title">
                        <h2 class="settings-config-name">${isEdit ? t('Edit provider') : t('Add provider')}</h2>
                        <p class="settings-config-sub">${isEdit
                            ? t('Update the connection name, endpoint or API key.')
                            : t('Pick a provider and paste your API key — Auralyne only stores it locally, encrypted.')}</p>
                    </div>
                </div>

                <div class="settings-config-grid">
                    ${isEdit ? '' : `
                    <section class="settings-config-section">
                        <header class="settings-config-section-head">
                            <h3 class="settings-config-section-title">${t('Provider')}</h3>
                        </header>
                        <div class="provider-preset-grid" id="provider-preset-grid">${presetCards}</div>
                    </section>`}

                    <section class="settings-config-section">
                        <header class="settings-config-section-head">
                            <h3 class="settings-config-section-title">${t('Connection')}</h3>
                        </header>
                        <div class="settings-config-params">
                            <div class="settings-param">
                                <label class="settings-param-label" for="provider-form-name">${t('Name')}</label>
                                <input type="text" id="provider-form-name" class="settings-text-input"
                                    value="${this.escapeHtml(isEdit ? provider.name : (selectedPreset?.name || selectedPreset?.display_name || ''))}" />
                            </div>
                            ${isCustom ? `
                            <div class="settings-param">
                                <label class="settings-param-label" for="provider-form-baseurl">${t('Base URL')}</label>
                                <input type="text" id="provider-form-baseurl" class="settings-text-input"
                                    placeholder="https://api.example.com/v1"
                                    value="${this.escapeHtml(isEdit ? provider.base_url : '')}" />
                                <p class="settings-hint">${t('Root of the API — e.g. https://openrouter.ai/api/v1 or your self-hosted endpoint.')}</p>
                            </div>
                            <div class="settings-param">
                                <label class="settings-param-label" for="provider-form-protocol">${t('API format')}</label>
                                <select id="provider-form-protocol" class="settings-text-input">
                                    <option value="openai_compat" ${(isEdit ? provider.protocol : 'openai_compat') === 'openai_compat' ? 'selected' : ''}>OpenAI-compatible</option>
                                    <option value="anthropic" ${provider?.protocol === 'anthropic' ? 'selected' : ''}>Anthropic Messages</option>
                                    <option value="gemini" ${provider?.protocol === 'gemini' ? 'selected' : ''}>Gemini generateContent</option>
                                </select>
                            </div>` : `
                            <div class="settings-param">
                                <label class="settings-param-label">${t('Endpoint')}</label>
                                <p class="settings-hint">${this.escapeHtml(isEdit ? provider.base_url : (selectedPreset?.base_url || ''))}</p>
                            </div>`}
                            <div class="settings-param">
                                <label class="settings-param-label" for="provider-form-key">${t('API key')}</label>
                                <input type="password" id="provider-form-key" class="settings-text-input" autocomplete="off"
                                    placeholder="${isEdit ? (provider.has_key ? t('••••••••  (leave empty to keep current)') : t('No key stored yet')) : t('sk-…')}" />
                                ${isEdit && provider.has_key && provider.key_hint ? `<p class="settings-hint">${t('Current key')}: ${this.escapeHtml(provider.key_hint)}</p>` : ''}
                                ${selectedPreset?.key_url ? `<p class="settings-hint"><a href="#" id="provider-form-keylink" class="provider-key-link">${t('Get a key')}</a></p>` : ''}
                            </div>
                        </div>
                    </section>
                </div>

                <div class="settings-config-footer">
                    <div class="settings-config-actions">
                        <button class="settings-btn settings-btn-primary" id="provider-form-save" type="button">${isEdit ? t('Save') : t('Add provider')}</button>
                    </div>
                </div>
                <div class="settings-toast" id="settings-toast"></div>
            </div>`;
    }

    bindProviderFormEvents() {
        const f = this.providerForm || {};
        const isEdit = f.mode === 'edit';

        document.getElementById('provider-form-back')?.addEventListener('click', () => {
            this.providerForm = null;
            this.view = VIEW_MAIN;
            this.render();
            this.loadProvidersSection();
        });

        document.getElementById('provider-preset-grid')?.addEventListener('click', (e) => {
            const card = e.target.closest('.provider-preset-card');
            if (!card) return;
            this.providerForm.presetSlug = card.dataset.preset;
            this.render();
            this.bindProviderFormEvents();
        });

        const keyLink = document.getElementById('provider-form-keylink');
        if (keyLink) {
            const preset = this.providerPresets.find(p => p.slug === this.providerForm?.presetSlug);
            keyLink.addEventListener('click', (e) => {
                e.preventDefault();
                if (preset?.key_url) tauriClient.openExternalUrl(preset.key_url).catch(() => {});
            });
        }

        document.getElementById('provider-form-save')?.addEventListener('click', async () => {
            const name = document.getElementById('provider-form-name')?.value?.trim() || '';
            const apiKey = document.getElementById('provider-form-key')?.value?.trim() || '';
            const btn = document.getElementById('provider-form-save');
            btn.disabled = true;
            let testPid = null;
            try {
                if (isEdit) {
                    const fields = { name: name || undefined };
                    const baseUrl = document.getElementById('provider-form-baseurl')?.value?.trim();
                    if (baseUrl) fields.baseUrl = baseUrl;
                    if (apiKey) fields.apiKey = apiKey;
                    await providerService.update(f.provider.id, fields);
                    this.showToast(t('Provider updated'));
                    // A new/changed key deserves a live check + catalog refresh.
                    if (apiKey) testPid = f.provider.id;
                } else {
                    const presetSlug = this.providerForm.presetSlug;
                    if (!presetSlug) { this.showToast(t('Pick a provider first'), true); btn.disabled = false; return; }
                    const baseUrl = document.getElementById('provider-form-baseurl')?.value?.trim() || null;
                    const protocol = document.getElementById('provider-form-protocol')?.value || null;
                    const added = await providerService.add({
                        name,
                        presetSlug,
                        protocol: presetSlug === 'custom' ? protocol : null,
                        baseUrl: presetSlug === 'custom' ? baseUrl : null,
                        apiKey: apiKey || null,
                    });
                    testPid = added?.id || null;
                }
                this.providerForm = null;
                this.view = VIEW_MAIN;
                this.render();
                await this.loadProvidersSection();
                window.__auralyneApp?.loadModelsForPicker?.();
                if (testPid) this.autoTestProvider(testPid);
            } catch (err) {
                this.showToast(t('Save failed') + ': ' + err, true);
                btn.disabled = false;
            }
        });
    }

    bindMainEvents() {
        this.loadPermissionsSection();
        this.loadProvidersSection();
        this.bindProviderListEvents();

        // Assistant: default-instructions toggle + personal instructions textarea
        const useDefaultToggle = document.getElementById('setting-use-default-instructions');
        if (useDefaultToggle) {
            useDefaultToggle.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.use_default_instructions = useDefaultToggle.checked;
                this.render(); // enable/disable the textarea
                await this.saveSettings();
                this.showToast(useDefaultToggle.checked
                    ? t('Default instructions enabled')
                    : t('Personal instructions enabled'));
            });
        }
        const customInstructions = document.getElementById('setting-custom-instructions');
        if (customInstructions) {
            customInstructions.addEventListener('input', () => {
                if (this.userSettings) {
                    this.userSettings.custom_instructions = customInstructions.value;
                }
            });
            customInstructions.addEventListener('change', () => this.saveSettings());
        }

        // Profile: nickname shown in the welcome greeting
        // Theme swipe switch: drag or click either half; the thumb tracks
        // the pointer while dragging and snaps on release.
        const themeSwipe = document.getElementById('theme-swipe');
        if (themeSwipe) {
            const swipeOpts = [...themeSwipe.querySelectorAll('.theme-swipe-opt')];
            const swipeThumb = themeSwipe.querySelector('.theme-swipe-thumb');
            const storedTheme = localStorage.getItem('auralyne_theme') || 'dark-nature';
            let swipeTheme = storedTheme.startsWith('light') ? 'light-nature' : 'dark-nature';
            const halfWidth = () => (themeSwipe.getBoundingClientRect().width - 8) / 2;
            const paintSwipe = (v) => {
                swipeTheme = v;
                swipeThumb.style.transform = `translateX(${v === 'light-nature' ? halfWidth() : 0}px)`;
                swipeOpts.forEach(o => o.classList.toggle('active', o.dataset.theme === v));
            };
            paintSwipe(swipeTheme);
            const pickAt = (clientX) => {
                const r = themeSwipe.getBoundingClientRect();
                return clientX < r.left + r.width / 2 ? 'dark-nature' : 'light-nature';
            };
            let swipeDrag = null;
            themeSwipe.addEventListener('pointerdown', (e) => {
                swipeDrag = { x: e.clientX, theme: swipeTheme };
                swipeThumb.style.transition = 'none';
                themeSwipe.setPointerCapture(e.pointerId);
                e.preventDefault();
            });
            themeSwipe.addEventListener('pointermove', (e) => {
                if (!swipeDrag) return;
                const half = halfWidth();
                const base = swipeDrag.theme === 'light-nature' ? half : 0;
                const dx = Math.max(-half, Math.min(half, e.clientX - swipeDrag.x));
                swipeThumb.style.transform = `translateX(${Math.max(0, Math.min(half * 2, base + dx))}px)`;
            });
            const endSwipe = (e) => {
                if (!swipeDrag) return;
                swipeDrag = null;
                swipeThumb.style.transition = '';
                const picked = pickAt(e.clientX);
                const stored = localStorage.getItem('auralyne_theme') || 'dark-nature';
                const storedFamily = stored.startsWith('light') ? 'light-nature' : 'dark-nature';
                paintSwipe(picked);
                if (picked !== storedFamily || stored !== picked) this.applyTheme(picked);
            };
            themeSwipe.addEventListener('pointerup', endSwipe);
            themeSwipe.addEventListener('pointercancel', endSwipe);
        }

        document.querySelectorAll('input[name="auralyne-wildlife"]').forEach(radio => {
            radio.addEventListener('change', (e) => {
                setWildlifeSpecies(e.target.value);
                document.querySelectorAll('#wildlife-grid .wildlife-card').forEach(c => c.classList.remove('selected'));
                e.target.closest('.wildlife-card')?.classList.add('selected');
            });
        });

        const langSelect = document.getElementById('setting-language');
        if (langSelect) {
            langSelect.addEventListener('change', async () => {
                setLang(langSelect.value);
                // Persist so the assistant reply language follows the UI.
                if (this.userSettings) {
                    this.userSettings.language = langSelect.value;
                    await this.saveSettings();
                }
                // Re-render so the whole panel switches language at once.
                this.render();
            });
        }

        const nicknameInput = document.getElementById('setting-nickname');
        if (nicknameInput) {
            nicknameInput.addEventListener('input', () => {
                if (this.userSettings) {
                    this.userSettings.nickname = nicknameInput.value;
                }
            });
            nicknameInput.addEventListener('change', () => this.saveSettings());
        }

        // Inference engine: eager llama-server start at launch
        const autostartToggle = document.getElementById('setting-llama-autostart');
        if (autostartToggle) {
            autostartToggle.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.llama_autostart = autostartToggle.checked;
                await this.saveSettings(); // backend hot-starts the server when enabled
                this.showToast(autostartToggle.checked
                    ? t('llama.cpp will start at launch')
                    : t('llama.cpp will start on first message'));
            });
        }

        // Inference engine: idle auto-unload delay (minutes)
        const idleSlider = document.getElementById('setting-llama-idle');
        const idleValue = document.getElementById('setting-llama-idle-value');
        if (idleSlider) {
            const setFill = (val) => {
                const min = parseFloat(idleSlider.min);
                const max = parseFloat(idleSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                idleSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(idleSlider.value);
            idleSlider.addEventListener('input', () => {
                if (idleValue) idleValue.textContent = `${idleSlider.value} min`;
                setFill(idleSlider.value);
            });
            idleSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.llama_idle_timeout_minutes = parseInt(idleSlider.value, 10);
                await this.saveSettings(); // watchdog reads it every 30s
                this.showToast(`${t('llama.cpp unloads after')} ${idleSlider.value} ${t('min idle')}`);
            });
        }

        // Images: max dimension
        const maxDimSlider = document.getElementById('setting-max-image-dimension');
        const maxDimValue = document.getElementById('setting-max-image-dimension-value');
        if (maxDimSlider) {
            const setFill = (val) => {
                const min = parseFloat(maxDimSlider.min);
                const max = parseFloat(maxDimSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                maxDimSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(maxDimSlider.value);
            maxDimSlider.addEventListener('input', () => {
                if (maxDimValue) maxDimValue.textContent = `${maxDimSlider.value} px`;
                setFill(maxDimSlider.value);
            });
            maxDimSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.max_image_dimension = parseInt(maxDimSlider.value, 10);
                await this.saveSettings();
                this.showToast(`${t('Max image dimension:')} ${maxDimSlider.value} px`);
            });
        }

        const showAll = document.getElementById('settings-show-all-models');
        if (showAll) showAll.addEventListener('click', () => {
            this.view = VIEW_ALL_MODELS;
            this.render();
        });

        const rerunOnboarding = document.getElementById('settings-rerun-onboarding');
        if (rerunOnboarding) rerunOnboarding.addEventListener('click', () => {
            // Same flag the onboarding panel's debug escape hatch reads:
            // on next boot it bypasses both the done-flag and the
            // existing-models shortcut, so the full wizard replays.
            localStorage.setItem('auralyne_onboarding_force', '1');
            location.reload();
        });

        const runtimeCheck = document.getElementById('settings-runtime-check');
        if (runtimeCheck) runtimeCheck.addEventListener('click', async () => {
            runtimeCheck.disabled = true;
            try {
                await tauriClient.runtimeCheckNow();
                this.showToast(t('Runtime update check started'));
            } catch (e) {
                this.showToast(t('Runtime check failed: ') + e, true);
            } finally {
                runtimeCheck.disabled = false;
            }
        });

        document.querySelectorAll('.settings-model-card').forEach(card => {
            card.addEventListener('click', () => this.openModelConfig(card.dataset.model));
        });

        document.querySelectorAll('.settings-profile-card').forEach(card => {
            card.addEventListener('click', async () => {
                const profile = card.dataset.profile;
                if (!this.userSettings) return;
                this.userSettings.inference_profile = profile;
                this.render(); // update active state
                await this.saveSettings(); // hot-applied by backend
                this.showToast(profile === 'custom'
                    ? t('Custom profile: default parameters applied')
                    : t('Profile applied to the current model'));
            });
        });

        // Global default context slider (steps of 4000, saved on release)
        const ctxSlider = document.getElementById('setting-default-context-slider');
        const ctxValue = document.getElementById('setting-default-context-value');
        if (ctxSlider) {
            const setFill = (val) => {
                const min = parseFloat(ctxSlider.min);
                const max = parseFloat(ctxSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                ctxSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(ctxSlider.value);
            ctxSlider.addEventListener('input', () => {
                if (ctxValue) ctxValue.textContent = this.formatContextSize(ctxSlider.value);
                setFill(ctxSlider.value);
            });
            ctxSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.default_context_size = parseInt(ctxSlider.value, 10);
                await this.saveSettings(); // hot-applied by backend
                this.showToast(`${t('Default context set to')} ${this.formatContextSize(ctxSlider.value)}`);
            });
        }

        // Paste Vault threshold slider (steps of 100, saved on release)
        const pasteSlider = document.getElementById('setting-paste-threshold');
        const pasteValue = document.getElementById('setting-paste-threshold-value');
        if (pasteSlider) {
            const setFill = (val) => {
                const min = parseFloat(pasteSlider.min);
                const max = parseFloat(pasteSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                pasteSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(pasteSlider.value);
            pasteSlider.addEventListener('input', () => {
                if (pasteValue) pasteValue.textContent = this.formatPasteThreshold(pasteSlider.value);
                setFill(pasteSlider.value);
            });
            pasteSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                const v = this.clampPasteThreshold(pasteSlider.value);
                this.userSettings.paste_threshold = v;
                await this.saveSettings(); // hot-applied by backend
                this.showToast(`${t('Paste threshold set to')} ${this.formatPasteThreshold(pasteSlider.value)}`);
            });
        }

        // Chats: auto-delete retention (days, saved on release)
        const retentionSlider = document.getElementById('setting-chat-retention');
        const retentionValue = document.getElementById('setting-chat-retention-value');
        if (retentionSlider) {
            const setFill = (val) => {
                const min = parseFloat(retentionSlider.min);
                const max = parseFloat(retentionSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                retentionSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(retentionSlider.value);
            retentionSlider.addEventListener('input', () => {
                if (retentionValue) retentionValue.textContent = `${retentionSlider.value} ${t('days')}`;
                setFill(retentionSlider.value);
            });
            retentionSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                const days = this.clampChatRetention(retentionSlider.value);
                this.userSettings.chat_retention_days = days;
                await this.saveSettings();
                // Apply immediately: the app listens to settings-changed and
                // runs the retention purge with the chat on screen spared.
                this.showToast(`${t('Chats older than')} ${days} ${t('days will be auto-deleted')}`);
            });
        }

        // Danger zone: five irreversible bulk actions, each behind a
        // confirmation modal that spells out what will be lost.
        const dangerConfirm = async ({ title, message, confirmLabel }) => {
            const ok = await this.showModal({
                title,
                message: `${message} ${t('This action is irreversible.')}`,
                actions: [
                    { label: t('Cancel'), value: null },
                    { label: confirmLabel, value: 'confirm', primary: true },
                ],
            });
            return ok === 'confirm';
        };

        const dangerChats = document.getElementById('settings-danger-chats');
        if (dangerChats) {
            dangerChats.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all chats?'),
                    message: t('Every conversation and its messages will be permanently deleted. Workspaces are kept but become empty.'),
                    confirmLabel: t('Delete all'),
                })) return;
                try {
                    const count = await settingsService.deleteAllChats();
                    this.showToast(`${count} ${t('chat(s) deleted')}`);
                    window.dispatchEvent(new CustomEvent('auralyne:conversations-changed'));
                } catch (e) {
                    console.error('[Settings] delete all chats failed:', e);
                    this.showToast(t('Failed to delete chats'));
                }
            });
        }

        const dangerModels = document.getElementById('settings-danger-models');
        if (dangerModels) {
            dangerModels.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all models?'),
                    message: t('Every downloaded model file will be permanently deleted (several GB). llama-server is stopped first. You can re-download models from the marketplace later.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerModels.disabled = true;
                try {
                    const n = await tauriClient.deleteAllModels();
                    this.showToast(`${n} ${t('model(s) deleted')}`);
                    this.installedModels = [];
                    this.modelStats = [];
                    window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
                    this.render();
                } catch (e) {
                    console.error('[Settings] delete all models failed:', e);
                    this.showToast(t('Failed to delete models: ') + e);
                } finally {
                    dangerModels.disabled = false;
                }
            });
        }

        const dangerMcp = document.getElementById('settings-danger-mcp');
        if (dangerMcp) {
            dangerMcp.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all MCP connections?'),
                    message: t('Every configured MCP server will be removed, including their stored credentials and OAuth tokens. Their tools disappear from chats immediately.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerMcp.disabled = true;
                try {
                    const connectors = await tauriClient.getMcpConnectors();
                    let removed = 0;
                    for (const c of connectors || []) {
                        try { await tauriClient.removeMcpConnector(c.id); removed++; }
                        catch (e) { console.error('[Settings] remove connector failed:', c.id, e); }
                    }
                    this.showToast(`${removed} ${t('MCP connection(s) deleted')}`);
                } catch (e) {
                    console.error('[Settings] delete MCP connections failed:', e);
                    this.showToast(t('Failed to delete MCP connections'));
                } finally {
                    dangerMcp.disabled = false;
                }
            });
        }

        const dangerWorkspaces = document.getElementById('settings-danger-workspaces');
        if (dangerWorkspaces) {
            dangerWorkspaces.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all workspaces?'),
                    message: t('Every workspace and its files, instructions and chats will be permanently deleted.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerWorkspaces.disabled = true;
                try {
                    const workspaces = await tauriClient.getAllWorkspaces(true);
                    let removed = 0;
                    for (const w of workspaces || []) {
                        try { await tauriClient.deleteWorkspace(w.id); removed++; }
                        catch (e) { console.error('[Settings] delete workspace failed:', w.id, e); }
                    }
                    this.showToast(`${removed} ${t('workspace(s) deleted')}`);
                    window.dispatchEvent(new CustomEvent('auralyne:workspaces-changed'));
                } catch (e) {
                    console.error('[Settings] delete workspaces failed:', e);
                    this.showToast(t('Failed to delete workspaces'));
                } finally {
                    dangerWorkspaces.disabled = false;
                }
            });
        }

        const dangerReset = document.getElementById('settings-danger-reset');
        if (dangerReset) {
            dangerReset.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Reset the entire app?'),
                    message: t('This wipes EVERYTHING: all chats, all downloaded models, all settings, all MCP connections and all workspaces — like a fresh install. The app will restart immediately.'),
                    confirmLabel: t('Reset everything'),
                })) return;
                dangerReset.disabled = true;
                try {
                    await tauriClient.factoryReset();
                    localStorage.setItem('auralyne_onboarding_force', '1');
                    const { relaunch } = await import('@tauri-apps/api/process');
                    await relaunch();
                } catch (e) {
                    console.error('[Settings] factory reset failed:', e);
                    this.showToast(t('Reset failed: ') + e);
                    dangerReset.disabled = false;
                }
            });
        }

        // GPU Manager: per-model placement editor
        document.querySelectorAll('.gpu-configure-btn').forEach(btn => {
            btn.addEventListener('click', () => this.openGpuConfig(btn.dataset.gpuModel));
        });

    }

    bindAllModelsEvents() {
        const back = document.getElementById('settings-back-to-main');
        if (back) back.addEventListener('click', () => {
            this.view = VIEW_MAIN;
            this.render();
        });

        document.querySelectorAll('.settings-model-card').forEach(card => {
            card.addEventListener('click', () => this.openModelConfig(card.dataset.model));
        });
    }

    async openModelConfig(modelName) {
        this.view = VIEW_MODEL_CONFIG;
        this.configModel = modelName;
        this.configDirty = false;
        this.configSettings = null;
        this.render(); // show view immediately, then load settings
        try {
            this.configSettings = await settingsService.getModelSettings(modelName);
            this.render();
        } catch (e) {
            console.error('[Settings] Failed to load model settings:', e);
        }
    }

    bindModelConfigEvents() {
        const back = document.getElementById('settings-config-back');
        if (back) back.addEventListener('click', () => {
            this.guardUnsavedChanges(() => {
                this.view = VIEW_ALL_MODELS;
                this.configModel = null;
                this.configDirty = false;
                this.configSettings = null;
                this.render();
            });
        });

        // Slider <-> number sync + silent dirty tracking (covers slider,
        // numeric-only params and selects)
        document.querySelectorAll('.settings-param').forEach(item => {
            const key = item.dataset.field;
            const range = document.getElementById(`cfg-${key}-slider`);
            const number = document.getElementById(`cfg-${key}`);
            const markDirty = () => { this.configDirty = true; };
            if (range && number) {
                const setFill = (val) => {
                    const min = parseFloat(range.min);
                    const max = parseFloat(range.max);
                    const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                    range.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
                };
                const sync = (source, target) => {
                    target.value = source.value;
                    setFill(source.value);
                    markDirty();
                };
                range.addEventListener('input', () => sync(range, number));
                number.addEventListener('input', () => sync(number, range));
                setFill(range.value);
            } else if (number && number.type !== 'checkbox') {
                number.addEventListener('input', markDirty);
                number.addEventListener('change', markDirty);
            } else if (number) {
                number.addEventListener('change', markDirty);
            }
        });

        const save = document.getElementById('settings-config-save');
        if (save) save.addEventListener('click', () => this.confirmSaveModelConfig());

        const reset = document.getElementById('settings-config-reset');
        if (reset) reset.addEventListener('click', () => this.resetModelConfig());

        const renameBtn = document.getElementById('settings-config-rename');
        if (renameBtn) renameBtn.addEventListener('click', () => this.renameModelPrompt());

        const deleteBtn = document.getElementById('settings-config-delete');
        if (deleteBtn) deleteBtn.addEventListener('click', () => this.deleteModelPrompt());
    }

    async renameModelPrompt() {
        const current = this.configModel;
        // Suggest the real file stem (minus .gguf and the -0000N-of-0000M
        // shard suffix) — the display name loses info like the quant tag.
        const base = String(current).split(/[\\/]/).pop()
            .replace(/\.gguf$/i, '')
            .replace(/-\d{5}-of-\d{5}$/, '');
        const name = await this.showInputModal({
            title: t('Rename model'),
            label: t('New name'),
            initialValue: base,
            confirmLabel: t('Rename'),
        });
        if (name == null) return;
        const trimmed = String(name).trim();
        if (!trimmed || trimmed === base) return;
        try {
            const newName = await tauriClient.renameModel(current, trimmed);
            this.showToast(t('Model renamed'));
            // The model key changed — drop cached settings and reload the
            // config page under the new name when it still resolves.
            this.configSettings = null;
            this.configDirty = false;
            const wasCurrent = this.gpuAllocation?.model_name === current;
            this.configModel = newName;
            this.installedModels = (this.installedModels || []).map(m =>
                m.name === current ? { ...m, name: newName } : m);
            if (wasCurrent && this.gpuAllocation) this.gpuAllocation.model_name = newName;
            window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
            this.openModelConfig(newName);
        } catch (e) {
            console.error('[Settings] rename model failed:', e);
            this.showToast(t('Rename failed: ') + e, true);
        }
    }

    async deleteModelPrompt() {
        const name = this.configModel;
        const ok = await this.showModal({
            title: t('Delete this model?'),
            message: t('"{model}" and its files will be permanently deleted. This cannot be undone.', { model: this.displayModelName(name) }),
            actions: [
                { label: t('Cancel'), value: null },
                { label: t('Delete'), value: 'delete', primary: true },
            ],
        });
        if (ok !== 'delete') return;
        try {
            await tauriClient.deleteModel(name);
            this.showToast(t('Model deleted'));
            window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
            this.view = VIEW_ALL_MODELS;
            this.configModel = null;
            this.configDirty = false;
            this.configSettings = null;
            this.installedModels = (this.installedModels || []).filter(m => m.name !== name);
            this.render();
        } catch (e) {
            console.error('[Settings] delete model failed:', e);
            this.showToast(t('Delete failed: ') + e, true);
        }
    }

    collectConfigSettings() {
        const globalCtx = this.effectiveDefaultContext();
        const base = { ...DEFAULT_MODEL_SETTINGS, context_size: globalCtx, ...(this.configSettings || {}) };
        if (base.context_size <= 0) base.context_size = globalCtx;
        const settings = { ...base, model_name: this.configModel };
        for (const section of MODEL_CONFIG_SECTIONS) {
            for (const key of section.fields || []) {
                const el = document.getElementById(`cfg-${key}`);
                if (el) {
                    settings[key] = FLOAT_PARAM_KEYS.has(key)
                        ? parseFloat(el.value) : parseInt(el.value, 10);
                }
            }
            for (const sel of section.selects || []) {
                const el = document.getElementById(`cfg-${sel.key}`);
                if (el) settings[sel.key] = el.value;
            }
            if (section.toggle) {
                const el = document.getElementById(`cfg-${section.toggle.key}`);
                if (el) settings[section.toggle.key] = el.checked;
            }
        }
        // Preserve "inherit global default" (context_size = 0) when the model had
        // no custom context and the field still shows the inherited value.
        const ctxEl = document.getElementById('cfg-context_size');
        if (ctxEl) {
            const raw = parseInt(ctxEl.value, 10);
            const hadCustomCtx = !!(this.configSettings && this.configSettings.context_size > 0);
            if (!hadCustomCtx && raw === globalCtx) settings.context_size = 0;
        }
        // llama.cpp requires ubatch <= batch; clamp instead of letting the
        // server fail to start on an inconsistent pair. Only positive values
        // are clamped — <= 0 means "keep the engine default" server-side.
        const BATCH_MIN = MODEL_PARAM_FIELDS.batch_size.min;
        const UBATCH_MIN = MODEL_PARAM_FIELDS.micro_batch_size.min;
        if (settings.batch_size > 0 && settings.batch_size < BATCH_MIN) settings.batch_size = BATCH_MIN;
        if (settings.micro_batch_size > 0 && settings.micro_batch_size < UBATCH_MIN) settings.micro_batch_size = UBATCH_MIN;
        if (settings.batch_size > 0 && settings.micro_batch_size > settings.batch_size) {
            settings.micro_batch_size = settings.batch_size;
        }
        return settings;
    }

    async confirmSaveModelConfig() {
        const ok = await this.showModal({
            title: t('Save model settings?'),
            message: t('Custom parameters can reduce generation speed or quality if set outside recommended ranges. Parameters marked "Restart required" will reload the model.'),
            actions: [
                { label: t('Cancel'), value: null },
                { label: t('Save & apply'), value: 'save', primary: true },
            ],
        });
        if (ok === 'save') await this.saveModelConfig();
    }

    async saveModelConfig() {
        const settings = this.collectConfigSettings();
        try {
            await settingsService.saveModelSettings(settings);
        } catch (error) {
            console.error('[Settings] Failed to save model settings:', error);
            this.showToast(t('Save failed: ') + error, true);
            return;
        }
        this.configSettings = settings;
        this.configDirty = false;
        this.showToast(t('Settings saved'));

        // Apply in background: the backend reloads llama-server when launch
        // params change, which takes several seconds — don't block the UI.
        settingsService.applyModelSettings(this.configModel)
            .then(reload => {
                if (reload) this.showToast(t('Model reloaded with new settings'));
            })
            .catch(e => {
                console.error('[Settings] Failed to apply model settings:', e);
                this.showToast(t('Apply failed: ') + e, true);
            });
    }

    async resetModelConfig() {
        try {
            await settingsService.resetModelSettings(this.configModel);
            this.configSettings = null;
            this.configDirty = false;
            settingsService.applyModelSettings(this.configModel).catch(() => {});
            this.openModelConfig(this.configModel);
            this.showToast(t('Settings reset to defaults'));
        } catch (error) {
            console.error('[Settings] Failed to reset model settings:', error);
            this.showToast(t('Reset failed'), true);
        }
    }

    // ---------- GPU Manager ----------

    formatBytes(bytes) {
        if (bytes == null || !Number.isFinite(bytes)) return 'Indisponible';
        const gb = bytes / (1024 * 1024 * 1024);
        if (gb >= 1) return `${gb.toFixed(1)} GB`;
        const mb = bytes / (1024 * 1024);
        return `${mb.toFixed(0)} MB`;
    }

    gpuDeviceName(dxgiIndex) {
        const d = (this.gpuDevices || []).find(g => g.dxgi_index === dxgiIndex);
        return d ? d.name : `GPU ${dxgiIndex}`;
    }

    gpuStatFor(dxgiIndex) {
        return this.gpuStatsMap?.[dxgiIndex] || null;
    }

    renderGpuSection() {
        if (this.gpuLoading && !this.gpuDevices.length) {
            return `<div class="settings-empty"><div class="settings-spinner"></div><p>${t('Detecting hardware…')}</p></div>`;
        }
        const devices = this.gpuDevices || [];
        const cards = devices.length
            ? `<div class="gpu-card-grid">${devices.map(d => this.renderGpuCard(d)).join('')}</div>`
            : `<div class="settings-empty">
                <p class="settings-empty-desc">${t('No GPU detected — inference runs on CPU.')}</p>
            </div>`;
        return `
            ${this.renderGpuAllocation()}
            ${cards}
            <div class="gpu-sysmem" id="gpu-sysmem"></div>
            <div class="gpu-model-alloc">
                <h3 class="gpu-model-alloc-title">${t('Model allocation')}</h3>
                ${this.renderModelAllocationList()}
            </div>
        `;
    }

    renderGpuAllocation() {
        const a = this.gpuAllocation;
        if (!a || !a.model_name) {
            return `<div class="gpu-alloc gpu-alloc-idle">
                <span class="gpu-alloc-label">${t('Current allocation')}</span>
                <span class="gpu-alloc-value">${t('No model loaded')}</span>
            </div>`;
        }
        const backend = a.runtime_backend || t('Unavailable');
        const devices = (a.runtime_devices || []).join(', ') || '—';
        const layers = a.offloaded_layers != null && a.total_layers != null
            ? `${a.offloaded_layers}/${a.total_layers} ${t('layers on GPU')}`
            : `${t('layer split')} ${t('Unavailable')}`;
        const placement = a.placement;
        const placementTxt = placement
            ? this.placementSummary(placement)
            : t('Auto (llama.cpp --fit)');
        return `
            <div class="gpu-alloc">
                <div class="gpu-alloc-head">
                    <span class="gpu-alloc-label">${t('Current allocation')}</span>
                    <span class="settings-badge ${a.server_running ? '' : 'settings-badge-muted'}">${a.server_running ? t('server running') : t('server stopped')}</span>
                </div>
                <div class="gpu-alloc-grid">
                    <div class="gpu-alloc-item"><span>${t('Model')}</span><strong>${this.escapeHtml(this.displayModelName(a.model_name))}</strong></div>
                    <div class="gpu-alloc-item"><span>${t('Backend')}</span><strong>${this.escapeHtml(backend)}</strong></div>
                    <div class="gpu-alloc-item"><span>${t('Devices')}</span><strong>${this.escapeHtml(devices)}</strong></div>
                    <div class="gpu-alloc-item"><span>${t('Offload')}</span><strong>${this.escapeHtml(layers)}</strong></div>
                    <div class="gpu-alloc-item"><span>${t('Placement')}</span><strong>${this.escapeHtml(placementTxt)}</strong></div>
                </div>
            </div>
        `;
    }

    renderGpuCard(d) {
        const st = this.gpuStatFor(d.dxgi_index) || {};
        const idx = d.dxgi_index;
        const used = st.vram_used_bytes;
        const avail = st.vram_available_bytes;
        const total = d.vram_total_bytes;
        const pct = (used != null && total > 0) ? Math.min(100, (used / total) * 100) : 0;
        const util = st.utilization_percent;
        const temp = st.temperature_celsius;
        const power = st.power_watts;
        const fan = st.fan_percent;

        const statusClass = {
            ready: 'gpu-status-ready',
            busy: 'gpu-status-busy',
            unavailable: 'gpu-status-unavailable',
            software: 'gpu-status-software',
        }[d.status] || 'gpu-status-software';

        const runtimes = (d.runtimes || [])
            .filter(r => r.supported)
            .map(r => `<span class="gpu-runtime-chip" title="${this.escapeHtml(r.detail)}">${this.escapeHtml(r.backend)}${r.device_name ? ` · ${this.escapeHtml(r.device_name)}` : ''}</span>`)
            .join('');
        const unsupported = (d.runtimes || [])
            .filter(r => !r.supported)
            .map(r => `<span class="gpu-runtime-chip gpu-runtime-chip-off" title="${this.escapeHtml(r.detail)}">${this.escapeHtml(r.backend)}</span>`)
            .join('');

        const metric = (id, label, value) => `
            <div class="gpu-metric">
                <span class="gpu-metric-label">${label}</span>
                <span class="gpu-metric-value" id="${id}">${value}</span>
            </div>`;

        return `
            <div class="gpu-card ${statusClass}">
                <div class="gpu-card-head">
                    <div class="gpu-card-title">
                        <strong>${this.escapeHtml(d.name)}</strong>
                        <span class="gpu-card-vendor">${this.escapeHtml(d.vendor)}</span>
                    </div>
                    <span class="gpu-status-badge ${statusClass}">${this.escapeHtml(d.status)}</span>
                </div>
                <div class="gpu-vram">
                    <div class="gpu-vram-bar"><div class="gpu-vram-fill" id="gpu-vram-bar-${idx}" style="width:${pct}%"></div></div>
                    <div class="gpu-vram-text">
                        <span id="gpu-used-${idx}">${this.formatBytes(used)}</span>
                        <span class="gpu-vram-total">/ ${this.formatBytes(total)}</span>
                    </div>
                </div>
                <div class="gpu-metrics">
                    ${metric(`gpu-util-${idx}`, t('Utilisation'), util == null ? t('Unavailable') : `${Math.round(util)} %`)}
                    ${metric(`gpu-temp-${idx}`, t('Température'), temp == null ? t('Unavailable') : `${Math.round(temp)} °C`)}
                    ${metric(`gpu-power-${idx}`, t('Puissance'), power == null ? t('Unavailable') : `${Math.round(power)} W`)}
                    ${fan != null ? metric(`gpu-fan-${idx}`, t('Ventilation'), `${fan} %`) : ''}
                </div>
                <div class="gpu-avail">${t('VRAM free:')} <span id="gpu-avail-${idx}">${this.formatBytes(avail)}</span></div>
                <div class="gpu-runtimes">
                    ${runtimes}${unsupported}
                    ${d.driver_version ? `<span class="gpu-driver">${t('driver')} ${this.escapeHtml(d.driver_version)}</span>` : ''}
                </div>
            </div>
        `;
    }

    placementSummary(p) {
        if (!p) return t('Auto');
        if (p.mode === 'cpu_only') return t('CPU only');
        if (p.mode === 'auto') return t('Auto');
        const names = (p.devices || []).map(i => this.gpuDeviceName(i));
        const split = p.split_mode && p.split_mode !== 'layer' ? ` · ${t('split')} ${p.split_mode}` : '';
        const layers = p.gpu_layers === -1 ? t('auto layers') : `${p.gpu_layers} ${t('layers')}`;
        return `${names.join(' + ') || 'GPU'}${split} · ${layers}`;
    }

    renderModelAllocationList() {
        const models = this.installedModels || [];
        if (!models.length) {
            return `<p class="settings-empty-desc">${t('No model installed.')}</p>`;
        }
        const current = this.gpuAllocation?.model_name;
        return `<div class="gpu-alloc-list">
            ${models.map(m => {
                const cfg = this.gpuModelPlacements[m.name];
                const isCurrent = m.name === current;
                return `<div class="gpu-alloc-row">
                    <div class="gpu-alloc-row-info">
                        <span class="gpu-alloc-row-name">${this.escapeHtml(this.displayModelName(m.name))}</span>
                        <span class="gpu-alloc-row-placement">${this.escapeHtml(cfg ? this.placementSummary(cfg.placement) : t('Auto'))}</span>
                        ${isCurrent ? `<span class="settings-badge">${t('loaded')}</span>` : ''}
                    </div>
                    <button class="settings-link-btn gpu-configure-btn" data-gpu-model="${this.escapeHtml(m.name)}" type="button">${t('Configure')}</button>
                </div>`;
            }).join('')}
        </div>`;
    }

    // ---------- GPU placement editor ----------

    async openGpuConfig(modelName) {
        this.gpuModel = modelName;
        this.gpuReport = null;
        this.gpuDraft = null;
        this.view = VIEW_GPU_CONFIG;
        this.render();
        if (!this.gpuDevices.length && !this.gpuLoading) await this.loadGpuDevices();
        try {
            const cfg = await gpuService.getModelPlacement(modelName);
            this.gpuDraft = cfg?.placement
                ? { ...defaultGpuPlacement(), ...cfg.placement }
                : defaultGpuPlacement();
            this.render();
        } catch (e) {
            console.error('[GPU] load placement failed:', e);
            this.gpuDraft = defaultGpuPlacement();
            this.render();
        }
    }

    renderGpuConfigView() {
        const modelName = this.gpuModel;
        const name = this.displayModelName(modelName);
        const p = this.gpuDraft || defaultGpuPlacement();
        const devices = (this.gpuDevices || []).filter(d => !d.is_software);
        const mode = p.mode || 'auto';
        const selected = new Set(p.devices || []);

        const deviceList = devices.length
            ? devices.map((d, order) => {
                const checked = selected.has(d.dxgi_index);
                const isMain = checked && (p.main_gpu ?? (p.devices || [])[0]) === d.dxgi_index;
                const st = this.gpuStatFor(d.dxgi_index) || {};
                const free = st.vram_available_bytes != null ? this.formatBytes(st.vram_available_bytes) : 'Indisponible';
                return `<label class="gpu-device-option ${checked ? 'selected' : ''}">
                    <input type="checkbox" class="gpu-device-check" data-dxgi="${d.dxgi_index}" ${checked ? 'checked' : ''} ${mode !== 'devices' ? 'disabled' : ''} />
                    <span class="gpu-device-option-body">
                        <span class="gpu-device-option-name">${this.escapeHtml(d.name)}${isMain ? ' <span class="gpu-main-tag">main</span>' : ''}</span>
                        <span class="gpu-device-option-meta">${this.formatBytes(d.vram_total_bytes)} VRAM · ${free} free · ${this.escapeHtml(d.vendor)}</span>
                    </span>
                </label>`;
            }).join('')
            : `<p class="settings-empty-desc">No GPU detected.</p>`;

        const deviceSelects = devices.map(d =>
            `<option value="${d.dxgi_index}" ${p.main_gpu === d.dxgi_index ? 'selected' : ''}>${this.escapeHtml(d.name)}</option>`
        ).join('');

        const report = this.gpuReport ? this.renderPlacementReport(this.gpuReport) : '';
        const profiles = this.renderGpuProfiles(modelName);

        return `
            <div class="settings-config">
                <div class="settings-config-head">
                    <button class="settings-back-link" id="gpu-config-back">← ${t('Back')}</button>
                    <div class="settings-config-title">
                        <h2 class="settings-config-name">${t('GPU placement')} — ${this.escapeHtml(name)}</h2>
                        <p class="settings-config-sub">${t('Choose where llama.cpp loads this model. Changes apply on next load (or immediately if the model is running.')}</p>
                    </div>
                </div>

                <div class="settings-config-grid">
                    <section class="settings-config-section">
                        <header class="settings-config-section-head">
                            <h3 class="settings-config-section-title">${t('Devices')}</h3>
                        </header>
                        <div class="settings-config-params">
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-mode">${t('Placement mode')}</label>
                                        ${this.infoIcon(t('Auto: llama.cpp --fit picks devices and layer split automatically. Devices: explicit GPU list. CPU only: no GPU offload.'))}
                                    </span>
                                    <select class="settings-select" id="gpu-mode">
                                        <option value="auto" ${mode === 'auto' ? 'selected' : ''}>${t('Auto')}</option>
                                        <option value="devices" ${mode === 'devices' ? 'selected' : ''}>${t('Specific GPUs')}</option>
                                        <option value="cpu_only" ${mode === 'cpu_only' ? 'selected' : ''}>${t('CPU only')}</option>
                                    </select>
                                </div>
                            </div>
                            <div class="gpu-device-list" id="gpu-device-list">${deviceList}</div>
                            ${mode === 'devices' ? `
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-main">${t('Main GPU')}</label>
                                        ${this.infoIcon(t('Preferred device for the bulk of the model and the KV cache. Defaults to the first selected GPU.'))}
                                    </span>
                                    <select class="settings-select" id="gpu-main">
                                        <option value="">${t('Auto (first selected)')}</option>
                                        ${deviceSelects}
                                    </select>
                                </div>
                            </div>` : ''}
                        </div>
                    </section>

                    <section class="settings-config-section">
                        <header class="settings-config-section-head">
                            <h3 class="settings-config-section-title">${t('Splitting & offload')}</h3>
                        </header>
                        <div class="settings-config-params">
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-split">${t('Split mode')}</label>
                                        ${this.infoIcon(t('How weights are distributed across GPUs. Layer: pipeline split (best compatibility). Row/Tensor: parallel split, experimental in llama.cpp.'))}
                                    </span>
                                    <select class="settings-select" id="gpu-split">
                                        ${['none', 'layer', 'row', 'tensor'].map(s =>
                                            `<option value="${s}" ${p.split_mode === s ? 'selected' : ''}>${s}</option>`).join('')}
                                    </select>
                                </div>
                            </div>
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-layers">${t('GPU layers')}</label>
                                        ${this.infoIcon('-1 = llama.cpp offloads as many layers as fit. 0 = CPU only. N = exact layer count.')}
                                    </span>
                                    <input type="number" class="settings-number-input" id="gpu-layers" style="width:10ch"
                                        value="${p.gpu_layers}" min="-1" max="1000" step="1" />
                                </div>
                            </div>
                            <div class="settings-param settings-param-toggle">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-fit">${t('Auto-fit (--fit)')}</label>
                                        ${this.infoIcon(t('Let llama.cpp automatically adjust unset parameters to the available device memory.'))}
                                    </span>
                                    <div class="settings-toggle">
                                        <input type="checkbox" id="gpu-fit" class="settings-toggle-checkbox" ${p.fit ? 'checked' : ''} />
                                        <label for="gpu-fit" class="settings-toggle-label"></label>
                                    </div>
                                </div>
                            </div>
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-fittarget">${t('Fit target margin')}</label>
                                        ${this.infoIcon('VRAM headroom kept free per GPU when --fit is active, in MiB.')}
                                    </span>
                                    <input type="number" class="settings-number-input" id="gpu-fittarget" style="width:10ch"
                                        value="${p.fit_target_mib}" min="0" max="8192" step="64" />
                                </div>
                            </div>
                            <div class="settings-param settings-param-toggle">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-kvoffload">${t('KV cache on GPU')}</label>
                                        ${this.infoIcon(t('Offload the key/value cache to the GPU. Disabling keeps it in system RAM (slower, less VRAM).'))}
                                    </span>
                                    <div class="settings-toggle">
                                        <input type="checkbox" id="gpu-kvoffload" class="settings-toggle-checkbox" ${p.kv_offload ? 'checked' : ''} />
                                        <label for="gpu-kvoffload" class="settings-toggle-label"></label>
                                    </div>
                                </div>
                            </div>
                            <div class="settings-param settings-param-toggle">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-cpumoe">${t('CPU MoE experts (--cpu-moe)')}</label>
                                        ${this.infoIcon(t('Keep Mixture-of-Experts weights in system RAM. Useful for large MoE models on limited VRAM.'))}
                                    </span>
                                    <div class="settings-toggle">
                                        <input type="checkbox" id="gpu-cpumoe" class="settings-toggle-checkbox" ${p.cpu_moe ? 'checked' : ''} />
                                        <label for="gpu-cpumoe" class="settings-toggle-label"></label>
                                    </div>
                                </div>
                            </div>
                            <div class="settings-param">
                                <div class="settings-param-head">
                                    <span class="settings-param-name">
                                        <label class="settings-param-label" for="gpu-reserve">${t('VRAM reserve')}</label>
                                        ${this.infoIcon(t('Extra safety margin kept free on each GPU when validating a placement, in percent of usable memory.'))}
                                    </span>
                                    <input type="number" class="settings-number-input" id="gpu-reserve" style="width:8ch"
                                        value="${p.vram_reserve_pct}" min="0" max="50" step="1" />
                                </div>
                            </div>
                        </div>
                    </section>

                    ${profiles}
                </div>

                <div id="gpu-report">${report}</div>

                <div class="settings-config-footer">
                    <div class="settings-config-actions">
                        <button class="settings-btn settings-btn-secondary" id="gpu-auto-place" type="button">${t('Auto place')}</button>
                        <button class="settings-btn settings-btn-secondary" id="gpu-validate" type="button">${t('Validate')}</button>
                        <button class="settings-btn settings-btn-secondary" id="gpu-reset" type="button">${t('Reset to auto')}</button>
                        <button class="settings-btn settings-btn-primary" id="gpu-save" type="button">Save &amp; apply</button>
                    </div>
                </div>
                <div class="settings-toast" id="settings-toast"></div>
            </div>
        `;
    }

    renderPlacementReport(r) {
        const badge = r.feasible
            ? `<span class="settings-badge">${t('feasible')}</span>`
            : `<span class="settings-badge settings-badge-warn">${t('not feasible')}</span>`;
        const li = (arr, cls) => (arr || []).map(e => `<li class="${cls}">${this.escapeHtml(e)}</li>`).join('');
        const rows = (r.per_device_estimate_bytes || []).map((est, i) => {
            const cap = (r.per_device_capacity_bytes || [])[i];
            const name = (r.resolved_device_names || [])[i] || `device ${i}`;
            return `<div class="gpu-report-row">
                <span>${this.escapeHtml(name)}</span>
                <span>${this.formatBytes(est)} / ${this.formatBytes(cap)}</span>
            </div>`;
        }).join('');
        return `
            <div class="gpu-report ${r.feasible ? 'feasible' : 'infeasible'}">
                <div class="gpu-report-head">${badge}${r.auto_suggested ? `<span class="settings-badge settings-badge-muted">${t('suggestion')}</span>` : ''}</div>
                ${rows ? `<div class="gpu-report-rows">${rows}</div>` : ''}
                ${r.errors?.length ? `<ul class="gpu-report-errors">${li(r.errors, '')}</ul>` : ''}
                ${r.warnings?.length ? `<ul class="gpu-report-warnings">${li(r.warnings, '')}</ul>` : ''}
            </div>
        `;
    }

    renderGpuProfiles(modelName) {
        const profiles = this.gpuProfiles || [];
        const currentCfg = this.gpuModelPlacements?.[modelName];
        const activeProfile = currentCfg?.profile_id;
        const options = profiles.map(pr =>
            `<option value="${this.escapeHtml(pr.id)}" ${activeProfile === pr.id ? 'selected' : ''}>${this.escapeHtml(pr.name)}${pr.builtin ? ` (${t('built-in')})` : ''}</option>`
        ).join('');
        return `
            <section class="settings-config-section">
                <header class="settings-config-section-head">
                    <h3 class="settings-config-section-title">${t('Profiles')}</h3>
                </header>
                <div class="settings-config-params">
                    <div class="settings-param">
                        <div class="settings-param-head">
                            <span class="settings-param-name">
                                <label class="settings-param-label" for="gpu-profile">${t('Apply profile')}</label>
                                ${this.infoIcon(t('Saved hardware configurations. Applying one replaces this model\'s placement.'))}
                            </span>
                            <select class="settings-select" id="gpu-profile" ${profiles.length ? '' : 'disabled'}>
                                <option value="">—</option>
                                ${options}
                            </select>
                        </div>
                    </div>
                    <div class="settings-param">
                        <div class="settings-param-head">
                            <span class="settings-param-name">
                                <label class="settings-param-label" for="gpu-profile-name">${t('Save current as profile')}</label>
                            </span>
                            <span class="gpu-profile-save">
                                <input type="text" class="settings-text-input" id="gpu-profile-name" placeholder="${t('Profile name')}" style="width:16ch" />
                                <button class="settings-link-btn" id="gpu-profile-save" type="button">${t('Save')}</button>
                            </span>
                        </div>
                    </div>
                </div>
            </section>
        `;
    }

    readGpuDraft() {
        const p = this.gpuDraft || defaultGpuPlacement();
        const num = (id, fallback) => {
            const el = document.getElementById(id);
            if (!el) return fallback;
            const v = parseFloat(el.value);
            return Number.isFinite(v) ? v : fallback;
        };
        const int = (id, fallback) => Math.trunc(num(id, fallback));
        const chk = (id, fallback = false) => {
            const el = document.getElementById(id);
            return el ? el.checked : fallback;
        };
        const sel = (id, fallback) => {
            const el = document.getElementById(id);
            return el ? el.value : fallback;
        };
        const mode = sel('gpu-mode', p.mode);
        // Device order = DOM order of checked boxes (only meaningful in
        // 'devices' mode; the backend ignores the list otherwise)
        const devices = mode === 'devices'
            ? [...document.querySelectorAll('.gpu-device-check:checked')]
                .map(el => parseInt(el.dataset.dxgi, 10))
                .filter(Number.isFinite)
            : (p.devices || []);
        const mainSel = document.getElementById('gpu-main');
        const mainGpu = mainSel && mainSel.value !== '' ? parseInt(mainSel.value, 10) : null;
        return {
            mode,
            devices,
            main_gpu: mainGpu ?? (devices[0] ?? null),
            split_mode: sel('gpu-split', p.split_mode),
            tensor_split: [],
            gpu_layers: int('gpu-layers', p.gpu_layers),
            fit: chk('gpu-fit', p.fit),
            fit_target_mib: Math.max(0, Math.trunc(num('gpu-fittarget', p.fit_target_mib))),
            kv_offload: chk('gpu-kvoffload', p.kv_offload),
            cpu_moe: chk('gpu-cpumoe'),
            n_cpu_moe: p.n_cpu_moe,
            vram_reserve_pct: num('gpu-reserve', p.vram_reserve_pct),
        };
    }

    async gpuValidate() {
        const placement = this.readGpuDraft();
        this.gpuReport = null;
        this.render();
        try {
            this.gpuReport = await gpuService.validatePlacement(placement, this.gpuModel);
        } catch (e) {
            this.gpuReport = { feasible: false, errors: [String(e)], warnings: [], per_device_estimate_bytes: [], per_device_capacity_bytes: [], resolved_device_names: [], estimated_gpu_bytes: null, auto_suggested: false };
        }
        // Re-render only the report block to keep input state
        const host = document.getElementById('gpu-report');
        if (host) host.innerHTML = this.renderPlacementReport(this.gpuReport);
        else this.render();
    }

    bindGpuConfigEvents() {
        const back = document.getElementById('gpu-config-back');
        if (back) back.addEventListener('click', () => {
            this.view = VIEW_MAIN;
            this.gpuModel = null;
            this.gpuDraft = null;
            this.gpuReport = null;
            this.render();
            this.loadGpuData().then(() => { if (this.isOpen) this.render(); });
        });

        // Mode change: enable/disable the device checklist
        const modeSel = document.getElementById('gpu-mode');
        if (modeSel) modeSel.addEventListener('change', () => this.render());

        // Device checkboxes: re-render to refresh "main" tags and ordering
        document.querySelectorAll('.gpu-device-check').forEach(cb => {
            cb.addEventListener('change', () => {
                // keep draft.devices in DOM order
                const devices = [...document.querySelectorAll('.gpu-device-check:checked')]
                    .map(el => parseInt(el.dataset.dxgi, 10));
                this.gpuDraft = { ...this.readGpuDraft(), devices };
                // light DOM update: toggle classes without full re-render
                document.querySelectorAll('.gpu-device-option').forEach(opt => {
                    const check = opt.querySelector('.gpu-device-check');
                    opt.classList.toggle('selected', check.checked);
                });
            });
        });

        const autoPlace = document.getElementById('gpu-auto-place');
        if (autoPlace) autoPlace.addEventListener('click', async () => {
            autoPlace.disabled = true;
            try {
                this.gpuDraft = await gpuService.autoPlace(this.gpuModel);
                this.gpuReport = null;
                this.render();
                this.showToast(t('Automatic placement suggested — review then save'));
            } catch (e) {
                this.showToast(t('Auto place failed: ') + e, true);
            } finally {
                autoPlace.disabled = false;
            }
        });

        const validate = document.getElementById('gpu-validate');
        if (validate) validate.addEventListener('click', () => this.gpuValidate());

        const reset = document.getElementById('gpu-reset');
        if (reset) reset.addEventListener('click', async () => {
            try {
                await gpuService.deleteModelPlacement(this.gpuModel);
                this.gpuDraft = defaultGpuPlacement();
                this.gpuReport = null;
                this.gpuModelPlacements[this.gpuModel] = null;
                this.render();
                this.showToast(t('Placement reset to automatic'));
            } catch (e) {
                this.showToast(t('Reset failed: ') + e, true);
            }
        });

        const save = document.getElementById('gpu-save');
        if (save) save.addEventListener('click', async () => {
            const placement = this.readGpuDraft();
            // Basic sanity: devices mode requires at least one GPU
            if (placement.mode === 'devices' && !placement.devices.length) {
                this.showToast(t('Select at least one GPU, or switch mode'), true);
                return;
            }
            save.disabled = true;
            try {
                const profileSel = document.getElementById('gpu-profile');
                const profileId = profileSel && profileSel.value ? profileSel.value : null;
                await gpuService.setModelPlacement(this.gpuModel, placement, profileId);
                this.gpuDraft = placement;
                this.gpuModelPlacements[this.gpuModel] = { model_name: this.gpuModel, placement, profile_id: profileId, updated_at: '' };
                this.showToast(t('GPU placement saved') + (this.gpuAllocation?.model_name === this.gpuModel ? t(' — model reload triggered') : ''));
                this.gpuValidate();
            } catch (e) {
                this.showToast(t('Save failed: ') + e, true);
            } finally {
                save.disabled = false;
            }
        });

        const profileApply = document.getElementById('gpu-profile');
        if (profileApply) profileApply.addEventListener('change', async () => {
            const id = profileApply.value;
            if (!id) return;
            try {
                await gpuService.applyProfileToModel(this.gpuModel, id);
                const profile = this.gpuProfiles.find(p => p.id === id);
                if (profile) {
                    this.gpuDraft = { ...defaultGpuPlacement(), ...profile.placement };
                    this.gpuReport = null;
                    this.render();
                }
                this.showToast(`Profile "${profile?.name || id}" applied`);
            } catch (e) {
                this.showToast(t('Profile apply failed: ') + e, true);
            }
        });

        const profileSave = document.getElementById('gpu-profile-save');
        if (profileSave) profileSave.addEventListener('click', async () => {
            const nameEl = document.getElementById('gpu-profile-name');
            const name = (nameEl?.value || '').trim();
            if (!name) { this.showToast(t('Enter a profile name'), true); return; }
            const placement = this.readGpuDraft();
            const id = `prof-${Date.now().toString(36)}`;
            try {
                await gpuService.saveProfile({ id, name, placement, builtin: false, updated_at: new Date().toISOString() });
                this.gpuProfiles = await gpuService.listProfiles().catch(() => this.gpuProfiles);
                this.render();
                this.showToast(`Profile "${name}" saved`);
            } catch (e) {
                this.showToast(t('Profile save failed: ') + e, true);
            }
        });
    }

    // ---------- Helpers ----------

    modelFamily(filename) {
        const n = String(filename).toLowerCase();
        const families = ['gpt-oss', 'qwen', 'gemma', 'gpt', 'llama', 'mistral', 'mixtral',
            'phi', 'command', 'aya', 'smollm', 'deepseek', 'yi', 'falcon', 'starcoder',
            'codegemma', 'granite', 'olmo', 'nemotron'];
        const hit = families.find(f => n.includes(f));
        return hit ? hit.split('-').map(w => w.charAt(0).toUpperCase() + w.slice(1)).join('-') : '';
    }

    displayModelName(filename) {
        return formatModelDisplayName(filename);
    }

    relativeTime(iso) {
        const then = new Date(iso).getTime();
        if (isNaN(then)) return iso;
        const diff = Date.now() - then;
        const min = Math.floor(diff / 60000);
        if (min < 1) return 'just now';
        if (min < 60) return `${min} min ago`;
        const h = Math.floor(min / 60);
        if (h < 24) return `${h} h ago`;
        const d = Math.floor(h / 24);
        if (d < 30) return `${d} d ago`;
        return new Date(iso).toLocaleDateString();
    }

    escapeHtml(str) {
        return String(str)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }

    showToast(message, isError = false) {
        // Toast inside config view if present, else transient floating toast
        let toast = document.getElementById('settings-toast');
        if (!toast) {
            const page = document.getElementById('settings-page-content');
            if (!page) return;
            page.insertAdjacentHTML('beforeend', '<div class="settings-toast" id="settings-toast"></div>');
            toast = document.getElementById('settings-toast');
        }
        toast.textContent = message;
        toast.className = `settings-toast ${isError ? 'error' : 'visible'}`;
        clearTimeout(this._toastTimer);
        this._toastTimer = setTimeout(() => {
            toast.className = 'settings-toast';
        }, 3500);
    }
}

export const settingsPanel = new SettingsPanel();
