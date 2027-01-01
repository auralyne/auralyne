// SettingsPanel — Media generation section (image/video engines).
// Methods are mixed into SettingsPanel.prototype.
//
// Everything here is OPTIONAL configuration: with zero setup the media
// tools work fully on-device (lazy install on first use). This section
// only exposes the provider preference (auto/local/api), install status
// and external API providers for users who want cloud generation.

import { tauriClient } from '../../backend/TauriClient.js';
import { t } from '../../i18n/index.js';

const MEDIA_PROTOCOLS = [
    ['openai_images', 'OpenAI Images'],
    ['openai_video', 'OpenAI Video (Sora-style)'],
    ['openai_both', 'OpenAI Images + Video'],
];

export class SettingsMediaMethods {
    // Section shell rendered inside the main view (data-cat="aimodels").
    renderMediaSection() {
        return `
            <div class="settings-section" data-cat="aimodels">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('Media generation')}</h2>
                </div>
                <p class="settings-section-desc">${t('Image and video generation. Everything runs on-device by default and installs automatically on first use — no configuration needed.')}</p>
                <div id="media-status-line" class="settings-hint">${t('Checking…')}</div>
                <div class="settings-param-head" style="margin-top:10px">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="media-mode-select">${t('Generation mode')}</label>
                    </span>
                </div>
                <select id="media-mode-select" class="settings-select" style="max-width:280px">
                    <option value="auto">${t('Auto — on-device, cloud if configured')}</option>
                    <option value="local">${t('On-device only')}</option>
                    <option value="api">${t('Cloud providers only')}</option>
                </select>
                <div class="settings-param-head" style="margin-top:10px">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="media-model-select">${t('Image model')}</label>
                    </span>
                </div>
                <select id="media-model-select" class="settings-select" style="max-width:280px"></select>
                <div class="settings-param-head" style="margin-top:10px">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="media-video-model-select">${t('Video model')}</label>
                    </span>
                </div>
                <select id="media-video-model-select" class="settings-select" style="max-width:280px"></select>
                <div class="settings-param-head" style="margin-top:10px">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="media-size-select">${t('Default image size')}</label>
                    </span>
                </div>
                <select id="media-size-select" class="settings-select" style="max-width:280px">
                    <option value="">${t('Auto — model default')}</option>
                    <option value="512">512 × 512</option>
                    <option value="768">768 × 768</option>
                    <option value="1024">1024 × 1024</option>
                </select>
                <div class="settings-section-head" style="margin-top:16px">
                    <h2 class="settings-section-title" style="font-size:0.95rem">${t('API providers')}</h2>
                    <button type="button" class="settings-btn settings-btn-secondary" id="media-provider-add-btn">${t('Add provider')}</button>
                </div>
                <p class="settings-section-desc">${t('Optional. API keys are stored encrypted. Reference images are only sent to a provider when you explicitly pick it, or when it is your only option.')}</p>
                <div id="media-providers-list" class="providers-list">
                    <p class="settings-hint">${t('Loading…')}</p>
                </div>
                <div id="media-provider-form" class="media-provider-form hidden"></div>
            </div>`;
    }

    async loadMediaSection() {
        const statusEl = document.getElementById('media-status-line');
        const listEl = document.getElementById('media-providers-list');
        const modeEl = document.getElementById('media-mode-select');
        if (!statusEl && !listEl) return;

        try {
            const [status, providers, settings] = await Promise.all([
                tauriClient.mediaStatus().catch(() => null),
                tauriClient.mediaProviderList().catch(() => []),
                tauriClient.mediaGetSettings().catch(() => null),
            ]);
            this._mediaStatus = status;
            this._mediaProviders = Array.isArray(providers) ? providers : [];
            this._mediaSettings = settings || {};
        } catch (e) {
            console.warn('[MEDIA] settings load failed:', e);
            this._mediaProviders = [];
        }

        // Status line: engine + model install state, human-readable.
        if (statusEl) {
            if (this._mediaStatus) {
                const s = this._mediaStatus;
                const engineOk = s.engine && s.engine.installed;
                const engineSup = s.engine && s.engine.supported;
                const models = (s.models || []).filter(m => m.installed);
                const total = (s.models || []).length;
                const bits = [];
                if (!engineSup) {
                    bits.push(t('No compatible engine for this platform'));
                } else {
                    bits.push(engineOk ? t('Engine ready') : t('Engine not installed yet (auto on first use)'));
                }
                bits.push(models.length === 0
                    ? t('No model downloaded yet')
                    : t('{n} / {total} models ready', { n: models.length, total }));
                const hw = s.hardware || {};
                if (hw.gpu_name) bits.push(hw.gpu_name);
                statusEl.textContent = bits.join(' · ');
            } else {
                statusEl.textContent = t('Media status unavailable');
            }
        }

        if (modeEl) {
            modeEl.value = this._mediaSettings.mode || 'auto';
            modeEl.onchange = async () => {
                try {
                    await tauriClient.mediaSetSettings({ ...this._mediaSettings, mode: modeEl.value });
                    this._mediaSettings.mode = modeEl.value;
                } catch (e) {
                    console.error('[MEDIA] set mode failed:', e);
                }
            };
        }

        // Image model picker: every image-capable catalog model, with a
        // marker for what is already downloaded. Empty = auto-score.
        const modelEl = document.getElementById('media-model-select');
        if (modelEl) {
            const models = (this._mediaStatus?.models || [])
                .filter(m => (m.kind || 'image') === 'image' || m.kind === 'both');
            modelEl.innerHTML = `<option value="">${t('Auto — best for this machine')}</option>` + models.map(m =>
                `<option value="${this.escapeHtml(m.id)}">${this.escapeHtml(m.name || m.id)}${m.installed ? '' : ` (${t('not downloaded')})`}</option>`
            ).join('');
            modelEl.value = this._mediaSettings.preferred_model_id || '';
            modelEl.onchange = async () => {
                try {
                    await tauriClient.mediaSetSettings({ ...this._mediaSettings, preferred_model_id: modelEl.value });
                    this._mediaSettings.preferred_model_id = modelEl.value;
                } catch (e) {
                    console.error('[MEDIA] set model failed:', e);
                }
            };
        }

        // Video model picker: same idea, bound to preferred_video_model_id.
        const videoModelEl = document.getElementById('media-video-model-select');
        if (videoModelEl) {
            const vmodels = (this._mediaStatus?.models || [])
                .filter(m => m.kind === 'video');
            videoModelEl.innerHTML = `<option value="">${t('Auto — best for this machine')}</option>` + vmodels.map(m =>
                `<option value="${this.escapeHtml(m.id)}">${this.escapeHtml(m.name || m.id)}${m.installed ? '' : ` (${t('not downloaded')})`}</option>`
            ).join('');
            videoModelEl.value = this._mediaSettings.preferred_video_model_id || '';
            videoModelEl.onchange = async () => {
                try {
                    await tauriClient.mediaSetSettings({ ...this._mediaSettings, preferred_video_model_id: videoModelEl.value });
                    this._mediaSettings.preferred_video_model_id = videoModelEl.value;
                } catch (e) {
                    console.error('[MEDIA] set video model failed:', e);
                }
            };
        }

        const sizeEl = document.getElementById('media-size-select');
        if (sizeEl) {
            sizeEl.value = this._mediaSettings.default_image_size || '';
            sizeEl.onchange = async () => {
                try {
                    await tauriClient.mediaSetSettings({ ...this._mediaSettings, default_image_size: sizeEl.value });
                    this._mediaSettings.default_image_size = sizeEl.value;
                } catch (e) {
                    console.error('[MEDIA] set size failed:', e);
                }
            };
        }

        this.renderMediaProviderList();
        this.bindMediaProviderEvents();
    }

    renderMediaProviderList() {
        const listEl = document.getElementById('media-providers-list');
        if (!listEl) return;
        const providers = this._mediaProviders || [];
        if (providers.length === 0) {
            listEl.innerHTML = `<p class="settings-hint">${t('No API provider — generation stays fully on-device.')}</p>`;
            return;
        }
        listEl.innerHTML = providers.map(p => `
            <div class="provider-row media-provider-row" data-provider-id="${this.escapeHtml(p.id)}">
                <div class="provider-row-head">
                    <div class="provider-row-info">
                        <span class="provider-row-name">${this.escapeHtml(p.name)}</span>
                        <span class="provider-row-meta">
                            ${this.escapeHtml(p.protocol)} · ${this.escapeHtml(p.model || '')}
                            ${p.has_key ? '' : ` · ${t('no key')}`}
                            ${p.allow_reference_images ? ` · ${t('refs allowed')}` : ''}
                        </span>
                    </div>
                    <div class="provider-row-actions">
                        <div class="settings-toggle" title="${t('Enabled')}">
                            <input type="checkbox" class="settings-toggle-checkbox media-provider-enabled" ${p.enabled ? 'checked' : ''} />
                            <label class="settings-toggle-label"></label>
                        </div>
                        <button type="button" class="settings-btn settings-btn-secondary media-provider-test">${t('Test')}</button>
                        <button type="button" class="settings-btn settings-btn-secondary media-provider-edit">${t('Edit')}</button>
                        <button type="button" class="settings-btn settings-btn-danger media-provider-delete">${t('Delete')}</button>
                    </div>
                </div>
                <div class="media-provider-edit-panel hidden"></div>
            </div>`).join('');
    }

    _mediaProviderFormHtml(p) {
        const isNew = !p;
        const v = p || {};
        const opts = MEDIA_PROTOCOLS.map(([val, label]) =>
            `<option value="${val}" ${v.protocol === val ? 'selected' : ''}>${label}</option>`
        ).join('');
        return `
            <div class="media-provider-form-inner">
                <div class="settings-field">
                    <label class="settings-param-label">${t('Name')}</label>
                    <input type="text" class="settings-input media-f-name" value="${this.escapeHtml(v.name || '')}" placeholder="${t('e.g. OpenAI, Together, Nebius')}">
                </div>
                <div class="settings-field">
                    <label class="settings-param-label">${t('Protocol')}</label>
                    <select class="settings-select media-f-protocol">${opts}</select>
                </div>
                <div class="settings-field">
                    <label class="settings-param-label">${t('Base URL')}</label>
                    <input type="text" class="settings-input media-f-base" value="${this.escapeHtml(v.base_url || 'https://api.openai.com/v1')}" placeholder="https://api.openai.com/v1">
                </div>
                <div class="settings-field">
                    <label class="settings-param-label">${t('Model')}</label>
                    <input type="text" class="settings-input media-f-model" value="${this.escapeHtml(v.model || '')}" placeholder="gpt-image-1 / sora-2 / …">
                </div>
                <div class="settings-field">
                    <label class="settings-param-label">${t('API key')}</label>
                    <input type="password" class="settings-input media-f-key" placeholder="${isNew ? t('sk-…') : (v.has_key ? t('•••••••• (saved — leave empty to keep)') : 'sk-…')}">
                </div>
                <label class="settings-check">
                    <input type="checkbox" class="media-f-refs" ${v.allow_reference_images ? 'checked' : ''}>
                    <span>${t('Allow sending reference images to this provider')}</span>
                </label>
                <div class="media-provider-form-actions">
                    <button type="button" class="settings-btn settings-btn-primary media-f-save">${t('Save')}</button>
                    <button type="button" class="settings-btn settings-btn-secondary media-f-cancel">${t('Cancel')}</button>
                </div>
            </div>`;
    }

    bindMediaProviderEvents() {
        const addBtn = document.getElementById('media-provider-add-btn');
        if (addBtn) {
            addBtn.onclick = () => this._openMediaProviderForm(null);
        }
        document.querySelectorAll('.media-provider-row').forEach(row => {
            const id = row.dataset.providerId;
            const p = (this._mediaProviders || []).find(x => x.id === id);
            if (!p) return;
            row.querySelector('.media-provider-enabled')?.addEventListener('change', async (e) => {
                try {
                    await tauriClient.mediaProviderSave({ ...p, enabled: e.target.checked });
                    p.enabled = e.target.checked;
                } catch (err) { console.error('[MEDIA] toggle failed:', err); }
            });
            row.querySelector('.media-provider-test')?.addEventListener('click', async () => {
                try {
                    const msg = await tauriClient.mediaProviderTest(id);
                    alert(msg || t('Provider OK'));
                } catch (err) {
                    alert(`${t('Provider test failed')}: ${err}`);
                }
            });
            row.querySelector('.media-provider-edit')?.addEventListener('click', () => {
                this._openMediaProviderForm(p, row);
            });
            row.querySelector('.media-provider-delete')?.addEventListener('click', async () => {
                if (!confirm(t('Delete this media provider?'))) return;
                try {
                    await tauriClient.mediaProviderDelete(id);
                    await this.loadMediaSection();
                } catch (err) { console.error('[MEDIA] delete failed:', err); }
            });
        });
    }

    _openMediaProviderForm(p, row) {
        const holder = document.getElementById('media-provider-form');
        if (!holder) return;
        holder.classList.remove('hidden');
        holder.innerHTML = this._mediaProviderFormHtml(p);
        holder.scrollIntoView({ behavior: 'smooth', block: 'nearest' });

        const form = holder.querySelector('.media-provider-form-inner');
        const id = p ? p.id : `mp-${Date.now().toString(36)}`;
        holder.querySelector('.media-f-save').onclick = async () => {
            const payload = {
                id,
                name: form.querySelector('.media-f-name').value.trim() || 'Media provider',
                protocol: form.querySelector('.media-f-protocol').value,
                base_url: form.querySelector('.media-f-base').value.trim().replace(/\/+$/, ''),
                model: form.querySelector('.media-f-model').value.trim(),
                enabled: p ? p.enabled : true,
                allow_reference_images: form.querySelector('.media-f-refs').checked,
                api_key_sealed: '',
            };
            const key = form.querySelector('.media-f-key').value.trim();
            try {
                await tauriClient.mediaProviderSave(payload);
                if (key) {
                    await tauriClient.mediaProviderSetKey(id, key);
                }
                holder.classList.add('hidden');
                holder.innerHTML = '';
                await this.loadMediaSection();
            } catch (err) {
                console.error('[MEDIA] save provider failed:', err);
                alert(`${t('Could not save provider')}: ${err}`);
            }
        };
        holder.querySelector('.media-f-cancel').onclick = () => {
            holder.classList.add('hidden');
            holder.innerHTML = '';
        };
    }
}
