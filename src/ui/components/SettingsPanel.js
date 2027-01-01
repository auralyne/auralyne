import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

import * as _sh from './settingsShared.js';
const { VIEW_MAIN, VIEW_ALL_MODELS, VIEW_MODEL_CONFIG, VIEW_PROVIDER_FORM, AUTO_DAY_START_HOUR, AUTO_NIGHT_START_HOUR, resolveAutoTheme, playThemeWipe, MODEL_PARAM_FIELDS, KV_CACHE_TYPES, MODEL_CONFIG_SECTIONS, FLOAT_PARAM_KEYS, DEFAULT_MODEL_SETTINGS } = _sh;

// Feature modules: method classes mixed into SettingsPanel.prototype.
import { SettingsMainViewMethods } from './settings-mainview.js';
import { SettingsPermsMethods } from './settings-perms.js';
import { SettingsModelsMethods } from './settings-models.js';
import { SettingsConfigMethods } from './settings-config.js';
import { SettingsProvidersMethods } from './settings-providers.js';
import { SettingsMediaMethods } from './settings-media.js';
import { SettingsEventsMethods } from './settings-events.js';
import { SettingsMcEventsMethods } from './settings-mc-events.js';
import { SettingsGpuMethods } from './settings-gpu.js';
import { SettingsUtilsMethods } from './settings-utils.js';
import { SettingsNavMethods } from './settings-nav.js';
import { applyMixins } from '../../utils/mixins.js';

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
        this.gpuModel = null;          // model whose GPU placement is edited (model config page)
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
        this._settingsScrollTop = 0;   // scroll offset restored on reopen
        this.freefallInstalled = null; // null = unknown, fetched on open()
        this._renderedViewKey = null;  // last rendered view (scroll preserve)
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
                <div class="settings-section" data-cat="performance">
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
            <div class="settings-section" data-cat="performance">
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
                        <p class="settings-hint">${t('A llama.cpp update is ready. It will be applied the next time Auralyne starts.')}</p>` : ''}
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
        try {
            this.modelsDir = await tauriClient.getModelsDir();
        } catch (e) {
            this.modelsDir = '';
        }
    }

    async changeModelsDir() {
        try {
            const picked = await window.__TAURI__.dialog.open({
                directory: true, multiple: false,
                defaultPath: this.modelsDir || undefined,
            });
            if (!picked) return;
            this.modelsDir = await tauriClient.setModelsDir(picked);
            this.showToast?.(t('Models folder updated — applies to new downloads and imports'));
            window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
            this.render();
        } catch (e) {
            console.error('[Settings] set models dir failed:', e);
            this.showToast?.(t('Could not change models folder: ') + (e?.message || e), true);
        }
    }

    async resetModelsDir() {
        try {
            this.modelsDir = await tauriClient.setModelsDir('');
            this.showToast?.(t('Models folder reset to default'));
            window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
            this.render();
        } catch (e) {
            console.error('[Settings] reset models dir failed:', e);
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
        // Flush any pending autosave first — the debounce window is short,
        // so most "unsaved" states are already on their way to the DB.
        if (this._cfgSaveTimer) {
            clearTimeout(this._cfgSaveTimer);
            this._cfgSaveTimer = null;
            await this.flushModelConfigSave();
        }
        if (!this.configDirty && !this.gpuDirty) { navigate(); return; }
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
        // Keep the previous view (main / all models / model config / provider
        // form): leaving for another tab and coming back must land exactly
        // where the user was, not bounce to the top of the main page.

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
            // Restore the scroll position saved on close() — render() starts
            // a fresh view at the top, so put the user back where they were.
            const content = document.getElementById('settings-page-content');
            if (content && this._settingsScrollTop > 0) {
                content.scrollTop = this._settingsScrollTop;
                requestAnimationFrame(() => { content.scrollTop = this._settingsScrollTop; });
            }
            await Promise.all([this.loadUserSettings(), this.loadInferenceData()]);
            this.loadGpuData().then(() => { if (this.isOpen && this.view === VIEW_MAIN) this.render(); });
            // Auralyne Flow section only exists when the extension is
            // actually installed — same signal as the composer button.
            tauriClient.freefallStatus()
                .then(st => { this.freefallInstalled = !!(st && st.installed); })
                .catch(() => { this.freefallInstalled = false; })
                .finally(() => { if (this.isOpen && this.view === VIEW_MAIN) this.render(); });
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
        // Keep view/configModel/gpuDraft: reopening restores the same page.
        // Save the scroll offset so open() can put the user back in place.
        const content = document.getElementById('settings-page-content');
        this._settingsScrollTop = content ? content.scrollTop : 0;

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

        // Same-view re-renders (async data arriving, autosave feedback…)
        // must not yank the scroll position; a view *change* starts at top.
        const viewKey = this.view === VIEW_MODEL_CONFIG && this.configModel ? 'config' : this.view;
        const sameView = viewKey === this._renderedViewKey;
        const scrollTop = sameView ? content.scrollTop : 0;

        if (this.view === VIEW_MODEL_CONFIG && this.configModel) {
            content.innerHTML = this.renderModelConfigView();
            this.bindModelConfigEvents();
        } else if (this.view === VIEW_ALL_MODELS) {
            content.innerHTML = this.renderAllModelsView();
            this.bindAllModelsEvents();
        } else if (this.view === VIEW_PROVIDER_FORM) {
            content.innerHTML = this.renderProviderFormView();
            this.bindProviderFormEvents();
        } else {
            content.innerHTML = this.renderMainView();
            this.bindMainEvents();
        }

        this.bindSettingsNav();
        this.maybeScrollToPendingField();

        this._renderedViewKey = viewKey;
        content.scrollTop = scrollTop;
        // Late layout shifts (fonts, async images) can clamp scrollTop —
        // re-assert once the frame settles.
        if (scrollTop > 0) {
            requestAnimationFrame(() => { content.scrollTop = scrollTop; });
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

}

applyMixins(SettingsPanel, [
    SettingsMainViewMethods,
    SettingsPermsMethods,
    SettingsModelsMethods,
    SettingsConfigMethods,
    SettingsProvidersMethods,
    SettingsMediaMethods,
    SettingsEventsMethods,
    SettingsMcEventsMethods,
    SettingsGpuMethods,
    SettingsUtilsMethods,
    SettingsNavMethods,
]);


export const settingsPanel = new SettingsPanel();
