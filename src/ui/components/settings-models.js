// SettingsPanel — All-models view, grid, cards, profiles.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsModelsMethods {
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

    // 0 = Auto: models without a pinned context let the fit engine pick
    // the largest window that fits. Positive values are the requested
    // context for models still on Auto.
    effectiveDefaultContext() {
        const v = parseInt(this.userSettings?.default_context_size, 10);
        return Number.isFinite(v) && v > 0 ? v : 0;
    }

    // Slider position for the default-context cursor: index 0 is "Auto",
    // indices 1..n map onto the shared context ladder, snapped to the
    // nearest rung when the stored value isn't one.
    contextSliderIndex() {
        const ladder = this.contextLadder();
        const target = this.effectiveDefaultContext();
        if (target <= 0) return 0;
        let best = 1;
        for (let i = 0; i < ladder.length; i++) {
            if (Math.abs(ladder[i] - target) < Math.abs(ladder[best - 1] - target)) best = i + 1;
        }
        return best;
    }

    contextAtSliderIndex(idx) {
        const ladder = this.contextLadder();
        const i = Math.min(ladder.length, Math.max(0, parseInt(idx, 10) || 0));
        return i === 0 ? 0 : ladder[i - 1];
    }

    formatContextSize(value) {
        const parsed = parseInt(value, 10);
        if (!Number.isFinite(parsed) || parsed <= 0) return t('Auto');
        return `${parsed.toLocaleString(getLang() || 'en')} ${t('tokens')}`;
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

}
