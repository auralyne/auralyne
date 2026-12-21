// MarketplacePanel — Model detail and compare views.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { esc, errText, icon } = _sh;

import { modelService } from '../../services/model/ModelService.js';
import tauriClient from '../../backend/TauriClient.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import {
    marketplaceService, formatBytes, formatSpeed, formatEta,
    compatBadge, bestCompat, modelCategories, SOURCE_LABELS,
} from '../../services/marketplace/MarketplaceService.js';
import {
    topRecommended as computeTopRecommended,
    recommendedPool as computeRecommendedPool,
    baseModelKey as computeBaseModelKey,
} from '../../services/marketplace/recommendations.js';
import { notifications } from './notifications/index.js';
import { settingsPanel } from './SettingsPanel.js';
import { t, getLang } from '../../i18n/index.js';
import { describeError } from '../../utils/errors.js';
import logoGithub from '../../assets/marketplace/icons/github.svg';
import logoArduino from '../../assets/marketplace/icons/arduino.svg';
import logoSqlite from '../../assets/marketplace/icons/sqlite.svg';
import logoGdrive from '../../assets/marketplace/icons/gdrive.svg';
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoCalendar from '../../assets/marketplace/icons/calendar.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoGmail from '../../assets/marketplace/icons/gmail.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

export class MpDetailMethods {
    detailHTML() {
        const d = this.detail;
        if (!d) return '';
        const m = d.model;
        const tabs = [['presentation', 'Overview'], ['quantizations', 'Quantizations'], ['compatibility', 'Compatibility'], ['files', 'Files']];
        return `<div class="mp-overlay" data-action="overlay-close">
            <div class="mp-detail" onclick="event.stopPropagation()">
                ${d.loading ? '<div class="mp-skeleton-block"></div>' : `
                <div class="mp-detail-head">
                    <div class="mp-detail-title-wrap">
                        ${this.mediaImgHTML(m.logo || m.cover, 'mp-model-logo mp-model-logo-lg')}
                        <div>
                            <h2>${esc(m.name)}</h2>
                            <span class="mp-card-publisher">${esc(m.publisher || '')} · ${SOURCE_LABELS[m.source] || m.source}</span>
                        </div>
                    </div>
                    <button class="mp-icon-btn" data-action="detail-close">${icon('x')}</button>
                </div>
                ${d.error ? `<div class="mp-error">${esc(errText(d.error))}</div>` : ''}
                <div class="mp-tabs">${tabs.map(([id, l]) => `<button class="mp-tab ${d.tab === id ? 'active' : ''}" data-action="detail-tab" data-tab="${id}">${l}</button>`).join('')}</div>
                <div class="mp-detail-body">${this.detailTabHTML(m, d.tab)}</div>
                <div class="mp-detail-foot">
                    <button class="mp-icon-btn ${marketplaceService.isFavorite(this.favorites, m) ? 'fav' : ''}" data-action="fav" data-model-id="${esc(m.id)}">${icon('star')} Favori</button>
                    <button class="mp-btn mp-btn-ghost" data-action="compare" data-model-id="${esc(m.id)}">${t('Compare')}</button>
                    ${m.installed_file ? `<button class="mp-btn mp-btn-ghost" data-action="model-license" data-model="${esc(m.name)}">${t('License')}</button>
                    <button class="mp-btn mp-btn-ghost" data-action="model-stats" data-model="${esc(String(m.installed_file).split(/[\\/]/).pop())}">${t('Stats')}</button>
                    <button class="mp-btn mp-btn-ghost" data-action="model-settings" data-model="${esc(String(m.installed_file).split(/[\\/]/).pop())}">${t('Settings')}</button>` : ''}
                    ${m.website ? `<a class="mp-link" href="${esc(m.website)}" target="_blank" rel="noopener">Source ${icon('arrowUpRight')}</a>` : ''}
                </div>`}
            </div>
        </div>`;
    }

    detailTabHTML(m, tab) {
        if (tab === 'presentation') {
            const extra = m.extra || {};
            const caps = (extra.capabilities || []).map(c => `<span class="mp-chip">${esc(c)}</span>`).join('');
            const mods = (extra.modalities || []).map(c => `<span class="mp-chip">${esc(c)}</span>`).join('');
            return `<div class="mp-detail-grid">
                <div class="mp-detail-block"><h4>${t('Description')}</h4><p>${esc(m.description || '—')}</p></div>
                <div class="mp-detail-block"><h4>${t('Architecture')}</h4><p>${esc(m.architecture || '—')}</p></div>
                <div class="mp-detail-block"><h4>${t('Parameters')}</h4><p>${m.total_params_b ? `${m.total_params_b}B total` : '—'}${m.active_params_b ? ` · ${m.active_params_b}B ${t('active')}` : ''}${extra.is_moe ? ' · MoE' : ''}</p></div>
                <div class="mp-detail-block"><h4>${t('Context')}</h4><p>${m.context_length ? m.context_length.toLocaleString() + ' tokens' : '—'}</p></div>
                <div class="mp-detail-block"><h4>${t('Modalities')}</h4><div class="mp-card-chips">${mods || '—'}</div></div>
                <div class="mp-detail-block"><h4>${t('Capabilities')}</h4><div class="mp-card-chips">${caps || (m.tool_calling ? '<span class="mp-chip">tool calling</span>' : '—')}</div></div>
                <div class="mp-detail-block"><h4>${t('License')}</h4><p>${esc(m.license || '—')}</p></div>
                <div class="mp-detail-block"><h4>${t('Repo')}</h4><p>${m.repo_id ? esc(m.repo_id) : '—'}</p></div>
                ${m.tags?.length ? `<div class="mp-detail-block"><h4>${t('Tags')}</h4><div class="mp-card-chips">${m.tags.slice(0, 12).map(t => `<span class="mp-chip">${esc(t)}</span>`).join('')}</div></div>` : ''}
            </div>`;
        }
        if (tab === 'quantizations') {
            return `<div class="mp-quant-list">
                ${(m.quantizations || []).map(q => {
                    const bc = q.compatibility ? compatBadge(q.compatibility.level) : '';
                    const est = q.compatibility?.estimate;
                    return `<div class="mp-quant-row">
                        <div class="mp-quant-info">
                            <b>${esc(q.name)} ${q.recommended ? `<span class="mp-chip mp-chip-quant">${t('recommended')}</span>` : ''}</b>
                            <span>${formatBytes(q.total_bytes)} · ${q.files.length} fichier${q.files.length > 1 ? 's' : ''}</span>
                            ${est ? `<span class="mp-quant-est">VRAM ~${formatBytes(est.total_vram_needed_bytes)} · RAM ~${formatBytes(est.total_ram_needed_bytes)} · ${t('scenario')} ${esc(est.best_scenario)} (${esc(q.compatibility.confidence)})</span>` : ''}
                            ${q.compatibility?.reasons?.length ? `<span class="mp-quant-reasons">${q.compatibility.reasons.map(esc).join(' · ')}</span>` : ''}
                        </div>
                        ${bc}
                        <div class="mp-card-actions">
                            ${m.installed_file ? `<span class="mp-chip mp-chip-installed">${t('Installed')}</span>` : `
                            <button class="mp-btn mp-btn-primary" data-action="dl-quant" data-model-id="${esc(m.id)}" data-quant="${esc(q.name)}">${t('Install')}</button>`}
                        </div>
                    </div>`;
                }).join('') || `<div class="mp-empty">${t('No quantization')}</div>`}
            </div>`;
        }
        if (tab === 'compatibility') {
            const hw = this.discover?.hardware;
            return `<div class="mp-detail-grid">
                <div class="mp-detail-block"><h4>${t('Detected configuration')}</h4>${hw ? this.hardwareCard(hw) : '<p>—</p>'}</div>
                <div class="mp-detail-block"><h4>${t('Scenarios (estimate)')}</h4>
                    ${(m.quantizations || []).map(q => {
                        const c = q.compatibility;
                        if (!c) return '';
                        return `<div class="mp-compat-scenario">
                            <b>${esc(q.name)}</b> ${compatBadge(c.level)}
                            <span>${esc(c.best_scenario || '')} · VRAM ${formatBytes(c.estimate?.total_vram_needed_bytes)} · RAM ${formatBytes(c.estimate?.total_ram_needed_bytes)}</span>
                            <em>${esc((c.reasons || []).join(' — '))}</em>
                        </div>`;
                    }).join('') || `<p>${t('Compatibility not computed.')}</p>`}
                    <p class="mp-note">${t('Theoretical estimates — never real measurements.')}</p>
                </div>
            </div>`;
        }
        // files tab
        const files = [];
        (m.quantizations || []).forEach(q => q.files.forEach(f => files.push({ ...f, quant: q.name })));
        (m.extra?.mmproj_files || []).forEach(f => files.push({ ...f, quant: 'mmproj' }));
        return `<div class="mp-file-list">
            ${files.map(f => `<div class="mp-file-row">
                <span>${esc(f.filename)}</span>
                <span class="mp-file-size">${formatBytes(f.size_bytes)} · ${esc(f.quant)}${f.is_shard ? ' · fragment' : ''}</span>
            </div>`).join('') || `<div class="mp-empty">${t('No file')}</div>`}
        </div>`;
    }

    compareHTML() {
        if (!this.compareOpen || this.compareSet.length < 2) return '';
        const ms = this.compareSet;
        const rows = [
            [t('Source'), m => t(SOURCE_LABELS[m.source] || m.source)],
            [t('Publisher'), m => m.publisher || '—'],
            [t('Architecture'), m => m.architecture || '—'],
            [t('Parameters'), m => m.total_params_b ? `${m.total_params_b}B${m.active_params_b ? ` (${t('active')} ${m.active_params_b}B)` : ''}` : '—'],
            [t('Context'), m => m.context_length ? m.context_length.toLocaleString() : '—'],
            [t('Quantizations'), m => (m.quantizations || []).map(q => q.name).join(', ') || '—'],
            [t('Min. size'), m => formatBytes(Math.min(...(m.quantizations || []).map(q => q.total_bytes).filter(Boolean), Infinity))],
            [t('Compatibility'), m => { const b = bestCompat(m); return b ? compatBadge(b.c.level) : '—'; }],
            [t('Vision'), m => m.vision ? t('Yes') : t('No')],
            [t('Downloads'), m => m.downloads ? m.downloads.toLocaleString() : '—'],
            [t('License'), m => m.license || '—'],
        ];
        return `<div class="mp-overlay" data-action="compare-close">
            <div class="mp-compare" onclick="event.stopPropagation()">
                <div class="mp-detail-head"><h2>${t('Comparison')}</h2><button class="mp-icon-btn" data-action="compare-close">${icon('x')}</button></div>
                <table class="mp-compare-table">
                    <thead><tr><th></th>${ms.map(m => `<th>${esc(m.name)}</th>`).join('')}</tr></thead>
                    <tbody>${rows.map(([label, fn]) => `<tr><td>${label}</td>${ms.map(m => `<td>${fn(m)}</td>`).join('')}</tr>`).join('')}</tbody>
                </table>
            </div>
        </div>`;
    }

    // ---------- license / stats overlay ----------

    infoOverlayHTML() {
        const ov = this.infoOverlay;
        if (!ov) return '';
        return `<div class="mp-overlay" data-action="info-close">
            <div class="mp-import-card mp-info-card" onclick="event.stopPropagation()">
                <h3>${esc(ov.title)}</h3>
                ${ov.loading ? `<p class="mp-note">${t('Loading…')}</p>` :
                  ov.error ? `<div class="mp-import-error">${icon('alert')} ${esc(ov.error)}</div>` :
                  `<pre class="mp-info-body">${esc(ov.text)}</pre>`}
                <div class="mp-card-actions">
                    <button class="mp-btn mp-btn-ghost" data-action="info-close">${t('Close')}</button>
                </div>
            </div>
        </div>`;
    }

    async showModelLicense(modelName) {
        this.infoOverlay = { title: t('License'), loading: true, text: '', error: null };
        this.render();
        try {
            const text = await marketplaceService.modelLicense(modelName);
            this.infoOverlay = { title: `${t('License')} — ${modelName}`, loading: false, text, error: null };
        } catch (e) {
            this.infoOverlay = { title: t('License'), loading: false, text: '', error: e?.message || String(e) };
        }
        this.render();
    }

    /// Jump to the per-model inference settings — works without the model
    /// ever having been launched (settings are keyed by GGUF filename).
    async openModelSettings(modelFileName) {
        try {
            await settingsPanel.open();
            await settingsPanel.openModelConfig(modelFileName);
        } catch (e) {
            console.error('[Marketplace] open model settings failed:', e);
            notifications.error({ title: t('Settings'), description: String(e?.message || e) });
        }
    }

    async showModelStats(modelName) {
        this.infoOverlay = { title: t('Inference stats'), loading: true, text: '', error: null };
        this.render();
        try {
            const s = await marketplaceService.modelMetrics(modelName);
            const lines = [
                `${t('Runs')}: ${s.runs}`,
                `${t('Avg tokens / response')}: ${Math.round(s.avg_generated_tokens).toLocaleString()}`,
                `${t('Avg thinking tokens (est.)')}: ${Math.round(s.avg_reasoning_tokens || 0).toLocaleString()}`,
                `${t('Avg prompt tokens')}: ${Math.round(s.avg_prompt_tokens).toLocaleString()}`,
                `${t('Avg generation speed')}: ${s.avg_generation_tps ? s.avg_generation_tps.toFixed(1) + ' t/s' : '—'}`,
                `${t('Avg prompt speed')}: ${s.avg_prompt_tps ? s.avg_prompt_tps.toFixed(0) + ' t/s' : '—'}`,
                s.last_used_at ? `${t('Last used')}: ${s.last_used_at}` : '',
            ].filter(Boolean).join('\n');
            this.infoOverlay = { title: `${t('Inference stats')} — ${modelName}`, loading: false, text: lines || t('No data yet'), error: null };
        } catch (e) {
            this.infoOverlay = { title: t('Inference stats'), loading: false, text: '', error: e?.message || String(e) };
        }
        this.render();
    }

    // ---------- events binding ----------

}
