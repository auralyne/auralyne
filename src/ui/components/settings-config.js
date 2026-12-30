// SettingsPanel — Model config view, params, toggles, selects.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
const { MODEL_PARAM_FIELDS, KV_CACHE_TYPES, MODEL_CONFIG_SECTIONS, FLOAT_PARAM_KEYS, DEFAULT_MODEL_SETTINGS } = _sh;

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsConfigMethods {
    renderModelConfigView() {
        const name = this.displayModelName(this.configModel);
        // context_size <= 0 means "auto": the managed fit engine picks the
        // largest context window that fits GPU/CPU memory.
        const s = { ...DEFAULT_MODEL_SETTINGS, context_size: 0, ...(this.configSettings || {}) };
        const installed = this.installedModels.some(m => m.name === this.configModel);
        const family = this.modelFamily(this.configModel);

        return `
            <div class="settings-layout">
                ${this.renderSettingsCatNav('model', this.configModel)}
                <div class="settings-main-col">
                    <div class="settings-config">
                        <div class="settings-config-head">
                            <button class="settings-back-link" id="settings-config-back">← ${t('All models')}</button>
                            <div class="settings-config-title">
                                <h2 class="settings-config-name">${this.escapeHtml(name)}</h2>
                                <p class="settings-config-sub">${family ? `${this.escapeHtml(family)} · ` : ''}${t('Settings specific to this model — they take priority over the global profile.')}</p>
                            </div>
                            ${installed
                                ? `<div class="settings-config-head-actions">
                                    <button class="settings-btn settings-btn-ghost" id="settings-config-reset" type="button">${t('Reset')}</button>
                                    <button class="settings-btn settings-btn-secondary" id="settings-config-rename" type="button">${t('Rename')}</button>
                                    <button class="settings-btn settings-btn-danger" id="settings-config-delete" type="button">${t('Delete')}</button>
                                </div>`
                                : `<span class="settings-badge settings-badge-muted">${t('model removed')}</span>`}
                        </div>

                        <div class="settings-config-grid">
                            ${MODEL_CONFIG_SECTIONS.map(section => this.renderConfigSection(section, s)).join('')}
                            ${this.renderGpuPlacementSections()}
                        </div>

                        <div id="gpu-report">${this.gpuReport ? this.renderPlacementReport(this.gpuReport) : ''}</div>
                        <div class="settings-toast" id="settings-toast"></div>
                    </div>
                </div>
            </div>
        `;
    }

    renderConfigSection(section, s) {
        const badge = section.restart
            ? `<span class="settings-badge settings-badge-warn">${t('Restart required')}</span>`
            : `<span class="settings-badge settings-badge-muted">${t('No restart')}</span>`;
        const toggles = section.toggles || (section.toggle ? [section.toggle] : []);
        const params = `
            <div class="settings-config-params">
                ${(section.fields || []).map(key => this.renderParamField(key, s[key])).join('')}
                ${(section.selects || []).map(sel => this.renderSelectParam(sel, s[sel.key])).join('')}
                ${(section.texts || []).map(txt => this.renderTextParam(txt, s[txt.key])).join('')}
                ${toggles.map(tg => this.renderToggleParam(
                    tg,
                    s[tg.key],
                    tg.key === 'flash_attention' ? this.isFlashAttentionForced(s) : false
                )).join('')}
            </div>`;
        const head = `
            <div class="settings-config-section-heading">
                <h3 class="settings-config-section-title">${t(section.title)}</h3>
                ${section.desc ? `<p class="settings-config-section-desc">${t(section.desc)}</p>` : ''}
            </div>
            ${badge}`;
        if (section.collapsible) {
            return `
                <details class="settings-config-section settings-config-details" id="mcfg-${section.anchor}">
                    <summary class="settings-config-section-head">
                        ${head}
                        <span class="settings-details-chevron" aria-hidden="true"></span>
                    </summary>
                    ${params}
                </details>
            `;
        }
        return `
            <section class="settings-config-section" id="mcfg-${section.anchor}">
                <header class="settings-config-section-head">${head}</header>
                ${params}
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

    // Context ladder shared by the per-model select and the global default
    // slider: 1 024 steps up to 24 000 (incl. the 12 000 default), then
    // 4 096 steps up to 64 000, then the big presets. The backend clamps
    // the effective n_ctx to the GGUF's own n_ctx_train, so picking 1M
    // on a 128k model simply runs 128k.
    contextLadder() {
        const vals = [12000];
        for (let v = 1024; v <= 24000; v += 1024) vals.push(v);
        for (let v = 24576; v <= 64000; v += 4096) vals.push(v);
        vals.push(128000, 256000, 512000, 1000000);
        return [...new Set(vals)].sort((a, b) => a - b);
    }
    CONTEXT_TIERS() {
        return this.contextLadder();
    }
    CONTEXT_MAX_SENTINEL() { return 2147483647; }

    renderContextTierField(value) {
        const f = MODEL_PARAM_FIELDS.context_size;
        const tiers = this.CONTEXT_TIERS();
        const sentinel = this.CONTEXT_MAX_SENTINEL();
        const current = parseInt(value, 10) || 0;
        const opts = [[0, t('Auto')]];
        // Keep the effective value visible when it isn't a preset tier
        // (e.g. a legacy custom value).
        if (current > 0 && current !== sentinel && !tiers.includes(current)) {
            opts.push([current, `${current.toLocaleString(getLang() || 'en')} ${t('tokens')} (${t('custom')})`]);
        }
        for (const tier of tiers) {
            const rounded = tier >= 1000000 ? (tier / 1000000) + 'M'
                : tier % 1000 === 0 ? Math.round(tier / 1000) + 'k'
                : tier.toLocaleString(getLang() || 'en');
            opts.push([tier, `${rounded} ${t('tokens')}`]);
        }
        opts.push([sentinel, t('Maximum supported by the model')]);
        const selected = current <= 0 ? 0 : (current === sentinel ? sentinel : (tiers.includes(current) ? current : (opts[1]?.[0] ?? tiers[0])));
        return `
            <div class="settings-param" data-field="context_size">
                <div class="settings-param-head">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="cfg-context_size">${t(f.label)}</label>
                        ${this.infoIcon(t('Auto lets the fit engine pick the largest context window that fits your GPU and RAM (accounts for vision and MTP). Presets pin an exact size; the model never runs above its own trained context. Larger windows need more VRAM and slow down prefill.'))}
                    </span>
                    <select class="settings-select" id="cfg-context_size" style="min-width:16ch">
                        ${opts.map(([v, label]) => `<option value="${v}" ${v === selected ? 'selected' : ''}>${label}</option>`).join('')}
                    </select>
                </div>
            </div>
        `;
    }

    renderParamField(key, value) {
        const f = MODEL_PARAM_FIELDS[key];
        if (key === 'context_size') return this.renderContextTierField(value);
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
        // `invert` toggles store the opposite of what the UI shows (e.g.
        // "Auto-fit engine" on ⇔ fit_disabled=false in the DB).
        const stored = toggle.invert ? !checked : checked;
        const effective = stored || forced;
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

    renderTextParam(txt, value) {
        return `
            <div class="settings-param" data-field="${txt.key}">
                <div class="settings-param-head">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="cfg-${txt.key}">${t(txt.label)}</label>
                        ${this.infoIcon(t(txt.hint))}
                    </span>
                    <input type="text" class="settings-text-input" id="cfg-${txt.key}"
                        value="${this.escapeHtml(value || '')}" spellcheck="false" />
                </div>
            </div>
        `;
    }

    renderSelectParam(sel, value) {
        const options = sel.options || KV_CACHE_TYPES.map(v => ({ value: v, label: v }));
        const strVal = value === null || value === undefined ? '' : String(value);
        const current = options.some(o => String(o.value) === strVal) ? strVal : String(options[0].value);
        const opts = options
            .map(o => `<option value="${o.value}" ${String(o.value) === current ? 'selected' : ''}>${t(o.label ?? o.value)}</option>`)
            .join('');
        return `
            <div class="settings-param" data-field="${sel.key}">
                <div class="settings-param-head">
                    <span class="settings-param-name">
                        <label class="settings-param-label" for="cfg-${sel.key}">${t(sel.label)}</label>
                        ${this.infoIcon(t(sel.hint))}
                    </span>
                    <select class="settings-select" id="cfg-${sel.key}">${opts}</select>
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

}
