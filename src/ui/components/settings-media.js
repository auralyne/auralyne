// SettingsPanel — Media generation section (image/video engines).
// Methods are mixed into SettingsPanel.prototype.
//
// Everything here is OPTIONAL configuration: with zero setup the media
// tools work fully on-device (lazy install on first use). Cloud
// generation reuses the AI Providers connections (BYOK) — providers
// are managed in the Providers section, never duplicated here.

import { tauriClient } from '../../backend/TauriClient.js';
import { t } from '../../i18n/index.js';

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
                <div class="settings-param-head" style="margin-top:14px">
                    <span class="settings-param-name">
                        <label class="settings-param-label">${t('Installed models')}</label>
                    </span>
                </div>
                <p class="settings-section-desc" style="margin-top:0">${t('Downloaded generation models stored on this machine.')}</p>
                <div id="media-models-list"></div>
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
                <div id="media-cloud-block" class="hidden" style="margin-top:14px">
                    <div class="settings-section-head">
                        <h2 class="settings-section-title" style="font-size:0.95rem">${t('Cloud providers')}</h2>
                    </div>
                    <p class="settings-section-desc">${t('Detected from your AI Providers — image and video models available on your configured API keys. Manage keys in the Providers section.')}</p>
                    <div id="media-cloud-list"></div>
                    <label class="settings-check" style="margin-top:8px">
                        <input type="checkbox" id="media-cloud-refs">
                        <span>${t('Allow sending reference images to cloud providers')}</span>
                    </label>
                </div>
            </div>`;
    }

    async loadMediaSection() {
        const statusEl = document.getElementById('media-status-line');
        const cloudBlock = document.getElementById('media-cloud-block');
        const cloudList = document.getElementById('media-cloud-list');
        const modeEl = document.getElementById('media-mode-select');
        if (!statusEl && !modeEl) return;

        let status = null;
        try {
            const [st, settings] = await Promise.all([
                tauriClient.mediaStatus().catch((e) => { console.warn('[MEDIA] status failed:', e); return null; }),
                tauriClient.mediaGetSettings().catch(() => null),
            ]);
            status = st;
            this._mediaSettings = settings || {};
        } catch (e) {
            console.warn('[MEDIA] settings load failed:', e);
        }
        this._mediaStatus = status;

        // Status line: engine + model install state, human-readable.
        if (statusEl) {
            if (status) {
                const s = status;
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

        const save = async (patch) => {
            const next = { ...this._mediaSettings, ...patch };
            try {
                await tauriClient.mediaSetSettings(next);
                this._mediaSettings = next;
                this.showToast?.(t('Media settings saved'));
            } catch (e) {
                console.error('[MEDIA] save settings failed:', e);
                this.showToast?.(`${t('Could not save media settings')}: ${e}`, true);
            }
        };

        if (modeEl) {
            modeEl.value = this._mediaSettings.mode || 'auto';
            modeEl.onchange = () => save({ mode: modeEl.value });
        }

        // Model pickers: local catalog models + cloud models detected on
        // the user's AI Providers (value "cloud:<pid>:<mid>").
        const cloudProviders = Array.isArray(status?.cloud_providers) ? status.cloud_providers : [];
        const cloudOptions = (kind) => cloudProviders.flatMap(cp =>
            (kind === 'image' ? cp.image_models : cp.video_models || []).map(mid =>
                `<option value="cloud:${this.escapeHtml(cp.id)}:${this.escapeHtml(mid)}">${this.escapeHtml(mid)} · ${this.escapeHtml(cp.name)} (${t('cloud')})</option>`
            )
        ).join('');

        const modelEl = document.getElementById('media-model-select');
        if (modelEl) {
            const models = (status?.models || [])
                .filter(m => (m.kind || 'image') === 'image');
            modelEl.innerHTML = `<option value="">${t('Auto — best for this machine')}</option>` + models.map(m =>
                `<option value="${this.escapeHtml(m.id)}">${this.escapeHtml(m.name || m.id)}${m.installed ? '' : ` (${t('not downloaded')})`}</option>`
            ).join('') + cloudOptions('image');
            modelEl.value = this._mediaSettings.preferred_model_id || '';
            modelEl.onchange = () => save({ preferred_model_id: modelEl.value });
        }

        const videoModelEl = document.getElementById('media-video-model-select');
        if (videoModelEl) {
            const vmodels = (status?.models || [])
                .filter(m => m.kind === 'video');
            videoModelEl.innerHTML = `<option value="">${t('Auto — best for this machine')}</option>` + vmodels.map(m =>
                `<option value="${this.escapeHtml(m.id)}">${this.escapeHtml(m.name || m.id)}${m.installed ? '' : ` (${t('not downloaded')})`}</option>`
            ).join('') + cloudOptions('video');
            videoModelEl.value = this._mediaSettings.preferred_video_model_id || '';
            videoModelEl.onchange = () => save({ preferred_video_model_id: videoModelEl.value });
        }

        // Installed models: list + delete (shared encoder/VAE files used
        // by other catalog models are preserved by the backend).
        const modelsList = document.getElementById('media-models-list');
        if (modelsList) {
            const installed = (status?.models || []).filter(m => m.installed);
            if (!installed.length) {
                modelsList.innerHTML = `<div class="settings-hint">${t('Nothing downloaded yet — models install automatically on first use.')}</div>`;
            } else {
                const fmtSize = (b) => {
                    if (!b) return '';
                    if (b >= 1e9) return `${(b / 1e9).toFixed(1)} GB`;
                    if (b >= 1e6) return `${(b / 1e6).toFixed(0)} MB`;
                    return `${(b / 1e3).toFixed(0)} KB`;
                };
                modelsList.innerHTML = installed.map(m => `
                    <div class="provider-row media-provider-row">
                        <div class="provider-row-head">
                            <div class="provider-row-info">
                                <span class="provider-row-name">${this.escapeHtml(m.name || m.id)}</span>
                                <span class="provider-row-meta">
                                    ${m.kind === 'video' ? t('Video') : t('Image')} · ${fmtSize(m.size_bytes)}
                                    ${this._mediaSettings.preferred_model_id === m.id || this._mediaSettings.preferred_video_model_id === m.id ? ` · ${t('pinned')}` : ''}
                                </span>
                            </div>
                            <button class="mp-btn mp-btn-ghost media-model-delete" data-model-id="${this.escapeHtml(m.id)}">${t('Delete')}</button>
                        </div>
                    </div>`).join('');
                modelsList.querySelectorAll('.media-model-delete').forEach(btn => {
                    btn.onclick = async () => {
                        const id = btn.dataset.modelId;
                        const name = installed.find(m => m.id === id)?.name || id;
                        if (!confirm(t('Delete "{name}"? This frees disk space; it will re-download if used again.', { name }))) return;
                        btn.disabled = true;
                        try {
                            await tauriClient.mediaUninstallModel(id);
                            this.showToast?.(t('Model deleted'));
                            await this.loadMediaSection();
                        } catch (e) {
                            console.error('[MEDIA] uninstall failed:', e);
                            btn.disabled = false;
                            this.showToast?.(`${t('Could not delete model')}: ${e}`, true);
                        }
                    };
                });
            }
        }

        const sizeEl = document.getElementById('media-size-select');
        if (sizeEl) {
            sizeEl.value = this._mediaSettings.default_image_size || '';
            sizeEl.onchange = () => save({ default_image_size: sizeEl.value });
        }

        // Cloud providers block: only when a BYOK provider actually has
        // detected media models — otherwise nothing to configure here.
        if (cloudBlock && cloudList) {
            if (cloudProviders.length === 0) {
                cloudBlock.classList.add('hidden');
            } else {
                cloudBlock.classList.remove('hidden');
                cloudList.innerHTML = cloudProviders.map(cp => `
                    <div class="provider-row media-provider-row">
                        <div class="provider-row-head">
                            <div class="provider-row-info">
                                <span class="provider-row-name">${this.escapeHtml(cp.name)}</span>
                                <span class="provider-row-meta">
                                    ${(cp.image_models || []).length ? `${(cp.image_models).length} ${t('image model(s)')} · ` : ''}
                                    ${(cp.video_models || []).length ? `${(cp.video_models).length} ${t('video model(s)')}` : ''}
                                </span>
                            </div>
                        </div>
                    </div>`).join('');
                const refsEl = document.getElementById('media-cloud-refs');
                if (refsEl) {
                    refsEl.checked = !!this._mediaSettings.allow_cloud_reference_images;
                    refsEl.onchange = () => save({ allow_cloud_reference_images: refsEl.checked });
                }
            }
        }
    }
}
