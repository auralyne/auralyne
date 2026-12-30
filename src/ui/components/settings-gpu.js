// SettingsPanel — GPU manager section and config view.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsGpuMethods {
    formatBytes(bytes) {
        if (bytes == null || !Number.isFinite(bytes)) return t('Unavailable');
        const gb = bytes / (1024 * 1024 * 1024);
        if (gb >= 1) return `${gb.toFixed(1)} GB`;
        const mb = bytes / (1024 * 1024);
        return `${mb.toFixed(0)} MB`;
    }

    gpuStatFor(dxgiIndex) {
        return this.gpuStatsMap?.[dxgiIndex] || null;
    }

    // ---------- GPU placement editor ----------

    // GPU placement lives inside the per-model settings page so inference +
    // placement share a single autosaved form.

    // Renders the Devices / Splitting & offload / Profiles sections plus the
    // validation report — embedded in the model config grid.
    renderGpuPlacementSections() {
        const modelName = this.gpuModel || this.configModel;
        const p = this.gpuDraft || defaultGpuPlacement();
        const devices = (this.gpuDevices || []).filter(d => !d.is_software);
        const mode = p.mode || 'auto';
        const selected = new Set(p.devices || []);

        const deviceList = devices.length
            ? devices.map((d, order) => {
                const checked = selected.has(d.dxgi_index);
                const isMain = checked && (p.main_gpu ?? (p.devices || [])[0]) === d.dxgi_index;
                const st = this.gpuStatFor(d.dxgi_index) || {};
                const free = st.vram_available_bytes != null ? this.formatBytes(st.vram_available_bytes) : t('Unavailable');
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

        const profiles = this.renderGpuProfiles(modelName);

        return `
            <>
                <section class="settings-config-section">
                    <header class="settings-config-section-head">
                        <div class="settings-config-section-heading">
                            <h3 class="settings-config-section-title">${t('Devices')}</h3>
                            <p class="settings-config-section-desc">${t('Choose where llama.cpp loads this model. Applies on next load.')}</p>
                        </div>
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
                            <div class="settings-config-section-heading">
                                <h3 class="settings-config-section-title">${t('Splitting & offload')}</h3>
                                <p class="settings-config-section-desc">${t('How weights and the KV cache are distributed between GPU and CPU.')}</p>
                            </div>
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
                            <div class="gpu-actions">
                                <button class="settings-link-btn" id="gpu-auto-place" type="button">${t('Auto place')}</button>
                                <button class="settings-link-btn" id="gpu-validate" type="button">${t('Validate')}</button>
                                <button class="settings-link-btn" id="gpu-reset" type="button">${t('Reset to auto')}</button>
                            </div>
                        </div>
                    </section>

                    ${profiles}
            </>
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

        // Autosave: any placement control marks the draft dirty and schedules
        // a debounced save together with the inference params.
        const gpuScope = document.getElementById('settings-page-content');
        if (gpuScope) {
            gpuScope.querySelectorAll(
                '#gpu-mode, #gpu-main, #gpu-split, #gpu-layers, #gpu-fit, #gpu-fittarget, #gpu-kvoffload, #gpu-cpumoe, #gpu-reserve, .gpu-device-check'
            ).forEach(el => {
                el.addEventListener('change', () => {
                    this.gpuDirty = true;
                    this.scheduleModelConfigSave();
                });
            });
        }

        const autoPlace = document.getElementById('gpu-auto-place');
        if (autoPlace) autoPlace.addEventListener('click', async () => {
            autoPlace.disabled = true;
            try {
                this.gpuDraft = await gpuService.autoPlace(this.gpuModel);
                this.gpuReport = null;
                this.gpuDirty = true;
                this.scheduleModelConfigSave();
                this.render();
                this.showToast(t('Automatic placement suggested — saved automatically'));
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
                if (this.gpuModelPlacements) this.gpuModelPlacements[this.gpuModel] = null;
                this.gpuDirty = false;
                this.render();
                this.showToast(t('Placement reset to automatic'));
            } catch (e) {
                this.showToast(t('Reset failed: ') + e, true);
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

}
