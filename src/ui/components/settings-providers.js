// SettingsPanel — BYOK providers section and form.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
const { VIEW_MAIN, VIEW_PROVIDER_FORM } = _sh;

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsProvidersMethods {
    renderProvidersSection() {
        const rows = this.providers.map(p => this.renderProviderRow(p)).join('');
        return `
            <div class="settings-section" data-cat="aimodels">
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

}
