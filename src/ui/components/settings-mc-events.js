// SettingsPanel — Model config events and prompts.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
const { VIEW_MAIN, VIEW_ALL_MODELS, VIEW_MODEL_CONFIG, MODEL_PARAM_FIELDS, MODEL_CONFIG_SECTIONS, FLOAT_PARAM_KEYS, DEFAULT_MODEL_SETTINGS } = _sh;

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsMcEventsMethods {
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
        this.gpuModel = modelName; // GPU placement sections live on this page
        this.gpuDraft = null;
        this.gpuReport = null;
        this.gpuDirty = false;
        this.configDirty = false;
        this.configSettings = null;
        this.render(); // show view immediately, then load settings
        // GPU placement data loads in parallel — the sections render with
        // defaults until the draft arrives, then re-render. loadGpuData
        // covers devices + profiles + placements in one shot.
        if (!this.gpuDevices?.length && !this.gpuLoading) this.loadGpuData().catch(() => {});
        gpuService.getModelPlacement(modelName)
            .then(cfg => {
                this.gpuDraft = cfg?.placement
                    ? { ...defaultGpuPlacement(), ...cfg.placement }
                    : defaultGpuPlacement();
                if (this.isOpen && this.view === VIEW_MODEL_CONFIG) this.render();
            })
            .catch(() => { this.gpuDraft = defaultGpuPlacement(); });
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
            const markDirty = () => { this.configDirty = true; this.scheduleModelConfigSave(); };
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

        const reset = document.getElementById('settings-config-reset');
        if (reset) reset.addEventListener('click', () => this.resetModelConfig());

        const renameBtn = document.getElementById('settings-config-rename');
        if (renameBtn) renameBtn.addEventListener('click', () => this.renameModelPrompt());

        const deleteBtn = document.getElementById('settings-config-delete');
        if (deleteBtn) deleteBtn.addEventListener('click', () => this.deleteModelPrompt());

        // GPU placement sections live on this page too — same autosave.
        this.bindGpuConfigEvents();
    }

    // ---------- Autosave ----------

    scheduleModelConfigSave() {
        if (this._cfgSaveTimer) clearTimeout(this._cfgSaveTimer);
        this._cfgSaveTimer = setTimeout(() => {
            this._cfgSaveTimer = null;
            this.flushModelConfigSave();
        }, 800);
    }

    async flushModelConfigSave() {
        if (this.view !== VIEW_MODEL_CONFIG || !this.configModel) return;
        const tasks = [];
        if (this.configDirty) tasks.push(this.saveModelConfig());
        if (this.gpuDirty) tasks.push(this.saveGpuPlacement());
        if (tasks.length) await Promise.all(tasks);
    }

    async saveGpuPlacement() {
        const placement = this.readGpuDraft();
        // Devices mode requires at least one GPU — keep the draft dirty
        // rather than persisting an unsaveable placement.
        if (placement.mode === 'devices' && !placement.devices.length) return;
        const profileSel = document.getElementById('gpu-profile');
        const profileId = profileSel && profileSel.value ? profileSel.value : null;
        try {
            await gpuService.setModelPlacement(this.gpuModel, placement, profileId);
            this.gpuDraft = placement;
            if (this.gpuModelPlacements) this.gpuModelPlacements[this.gpuModel] = { model_name: this.gpuModel, placement, profile_id: profileId, updated_at: '' };
            this.gpuDirty = false;
        } catch (e) {
            console.error('[GPU] autosave placement failed:', e);
            this.showToast(t('Save failed: ') + e, true);
        }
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
        const base = { ...DEFAULT_MODEL_SETTINGS, context_size: 0, ...(this.configSettings || {}) };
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
                if (el) settings[sel.key] = sel.int ? parseInt(el.value, 10) : el.value;
            }
            for (const txt of section.texts || []) {
                const el = document.getElementById(`cfg-${txt.key}`);
                if (el) settings[txt.key] = el.value;
            }
            for (const tg of section.toggles || (section.toggle ? [section.toggle] : [])) {
                const el = document.getElementById(`cfg-${tg.key}`);
                if (el) settings[tg.key] = tg.invert ? !el.checked : el.checked;
            }
        }
        // context_size = 0 is the explicit "Auto" option: the fit engine
        // picks the largest window that fits. Any positive value (incl.
        // the max-supported sentinel) pins an exact size.
        const ctxEl = document.getElementById('cfg-context_size');
        if (ctxEl) {
            const raw = parseInt(ctxEl.value, 10);
            settings.context_size = Number.isFinite(raw) && raw > 0 ? raw : 0;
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

}
