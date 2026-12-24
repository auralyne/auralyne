// MarketplacePanel — Explore, categories, HF search, model views.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { esc, errText, mpMatch, icon } = _sh;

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
import { t, getLang } from '../../i18n/index.js';
import { describeError } from '../../utils/errors.js';
import logoGithub from '../../assets/marketplace/icons/github.svg';
import logoArduino from '../../assets/marketplace/icons/arduino.svg';
import logoSqlite from '../../assets/marketplace/icons/sqlite.svg';
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

export class MpExploreMethods {
    miniModel(model, score, reasons) {
        const bc = this.installCompat(model);
        const recQ = this.defaultQuantName(model);
        const rq = model.quantizations.find(q => q.name === recQ);
        return `<div class="mp-mini">
            <div class="mp-mini-head"><b>${esc(model.name)}</b>${bc ? compatBadge(bc.c.level) : ''}</div>
            <div class="mp-mini-meta">${esc(model.publisher || '')} · ${rq ? formatBytes(rq.total_bytes) : ''} · ${esc(recQ || '')}</div>
            ${(reasons || []).slice(0, 2).map(r => `<div class="mp-reason">${esc(r)}</div>`).join('')}
            <div class="mp-card-actions">
                <button class="mp-btn" data-action="detail" data-model-id="${esc(model.id)}">${t('View details')}</button>
                ${recQ ? `<button class="mp-btn mp-btn-primary" data-action="quick-download" data-model-id="${esc(model.id)}" data-quant="${esc(recQ)}">${t('Install')}</button>` : ''}
            </div>
        </div>`;
    }

    exploreHTML() {
        const q = this._exploreQuery || '';
        let models = this.catalog || [];
        if (q.trim()) models = models.filter(m => mpMatch(
            [m.name, m.description, m.publisher, m.architecture, ...(m.categories || [])], q));

        return `<div class="mp-view">
            <div class="mp-toolbar">
                <input class="mp-search" id="mp-explore-search" placeholder="${t('Search the catalog…')}" value="${esc(this._exploreQuery || '')}">
                ${this.catalogStatus?.source === 'fallback' ? `<button class="mp-btn mp-btn-ghost" data-action="sync-catalog">${t('Sync catalog')}</button>` : ''}
            </div>
            ${this.catalogLoading ? `<div class="mp-skeleton-block"></div>` : ''}
            ${this.catalogError ? `<div class="mp-error">${esc(errText(this.catalogError))}</div>` : ''}
            <div class="mp-card-grid">
                ${models.map(m => this.modelCard(m)).join('') || `<div class="mp-empty">${t('No model')}</div>`}
            </div>
        </div>`;
    }

    categoriesHTML() {
        if (this.categoryId) {
            const cat = this.categories?.find(c => c.id === this.categoryId);
            return `<div class="mp-view">
                <button class="mp-btn mp-btn-ghost" data-action="back-categories">← ${t('Categories')}</button>
                <h2 class="mp-view-title">${esc(this.catText(cat, 'label') || cat?.label || this.categoryId)}</h2>
                <p class="mp-view-sub">${esc(this.catText(cat, 'description') || cat?.description || '')}</p>
                ${!this.categoryModels ? '<div class="mp-skeleton-block"></div>' : `
                <div class="mp-card-grid">
                    ${this.categoryModels.map(s => this.modelCard(s, { score: s.score, reasons: s.reasons })).join('') || `<div class="mp-empty">${t('No model in this category')}</div>`}
                </div>`}
            </div>`;
        }
        return `<div class="mp-view">
            <h2 class="mp-view-title">${t('Categories')}</h2>
            <p class="mp-view-sub">${t('Browse the catalog by application domain.')}</p>
            <div class="mp-cat-grid">
                ${(this.categories || []).map(c => `
                    <button class="mp-cat-card" data-action="open-category" data-cat="${esc(c.id)}">
                        <b>${esc(this.catText(c, 'label') || t(c.label || ''))}</b>
                        <span>${c.model_count} ${t(c.model_count > 1 ? 'models' : 'model')}</span>
                        <em>${esc(this.catText(c, 'description') || t(c.description || ''))}</em>
                    </button>`).join('')}
            </div>
        </div>`;
    }

    hfHTML(compact = false) {
        const h = this.hf;
        if (h.repo) return this.hfRepoHTML(h.repo);
        if (h.repoLoading) {
            return `<div class="mp-view">
                <button class="mp-btn mp-btn-ghost" data-action="hf-back">← ${t('Back to results')}</button>
                <div class="mp-skeleton-block"></div><div class="mp-skeleton-block"></div><div class="mp-skeleton-block"></div>
            </div>`;
        }
        if (h.repoError) {
            return `<div class="mp-view">
                <button class="mp-btn mp-btn-ghost" data-action="hf-back">← ${t('Back to results')}</button>
                <div class="mp-error">Impossible d'ouvrir le repository : ${esc(errText(h.repoError))}
                    ${h.lastRepoId ? `<button class="mp-btn" data-action="hf-open" data-repo="${esc(h.lastRepoId)}">${t('Retry')}</button>` : ''}
                </div>
            </div>`;
        }
        const HF_FILTERS = [
            ['gguf', 'GGUF'], ['text-generation', 'Generation'], ['vision', 'Vision'],
            ['code', 'Code'], ['recently-uploaded', 'Recent'], ['safetensors', 'Safetensors'],
        ];
        return `<div class="mp-view">
            ${compact ? '' : `<h2 class="mp-view-title">${t('Hugging Face Explorer')}</h2>
            <p class="mp-view-sub">${t('Search any GGUF model on the Hub.')}</p>`}
            <div class="mp-toolbar">
                <input class="mp-search" id="mp-hf-search" placeholder="${t('Name, author, architecture…')}" value="${esc(h.query)}">
                <select class="mp-select" id="mp-hf-sort">
                    <option value="downloads" ${h.sort === 'downloads' ? 'selected' : ''}>${t('Most downloaded')}</option>
                    <option value="likes" ${h.sort === 'likes' ? 'selected' : ''}>${t('Most liked')}</option>
                    <option value="last_modified" ${h.sort === 'last_modified' ? 'selected' : ''}>${t('Recent')}</option>
                    <option value="trending" ${h.sort === 'trending' ? 'selected' : ''}>${t('Trending')}</option>
                </select>
                <button class="mp-btn mp-btn-ghost" data-action="hf-token">${h.tokenConfigured ? `Token HF ${icon('check')}` : 'Token HF'}</button>
            </div>
            <div class="mp-hf-filters">
                ${HF_FILTERS.map(([id, label]) => `
                    <button class="mp-chip ${h.filters.has(id) ? 'mp-chip-active' : ''}" data-action="hf-filter" data-filter="${id}">${label}</button>`).join('')}
            </div>
            ${h.showTokenForm ? `
                <div class="mp-token-form">
                    <input type="password" id="mp-hf-token-input" class="mp-search" placeholder="${t('hf_… (Hugging Face token, never displayed)')}">
                    <button class="mp-btn mp-btn-primary" data-action="hf-token-save">${t('Save')}</button>
                    ${h.tokenConfigured ? `<button class="mp-btn mp-btn-ghost" data-action="hf-token-clear">${t('Delete')}</button>` : ''}
                </div>` : ''}
            <div id="mp-hf-results">${this.hfResultsHTML()}</div>
        </div>`;
    }

    // Results block only — patched in place during search so the input
    // keeps focus and the rest of the page does not re-render.
    hfResultsHTML() {
        const h = this.hf;
        return `
            ${h.error ? `<div class="mp-error">${esc(errText(h.error))}</div>` : ''}
            ${h.loading ? '<div class="mp-skeleton-block"></div>' : ''}
            ${!h.loading && h.results ? `
                <div class="mp-repo-list">
                    ${h.results.map(r => `
                        <button class="mp-repo-card" data-action="hf-open" data-repo="${esc(r.id)}">
                            <div class="mp-repo-head"><b>${esc(r.id)}</b>
                                <span class="mp-repo-stats">${(r.downloads / 1000).toFixed(0)}k ${t('downloads')} · ${r.likes} ${t('likes')}</span></div>
                            <p>${esc((r.description || '').slice(0, 140))}</p>
                            <div class="mp-card-chips">
                                ${r.tags.filter(t => !t.startsWith('license:')).slice(0, 5).map(t => `<span class="mp-chip">${esc(t)}</span>`).join('')}
                            </div>
                        </button>`).join('') || `<div class="mp-empty">${t('No result')}</div>`}
                </div>` : !h.query ? `<div class="mp-empty">${t('Enter a model name to start')}</div>` : ''}`;
    }

    patchHfResults() {
        const el = document.getElementById('mp-hf-results');
        if (!el) return false;
        el.innerHTML = this.hfResultsHTML();
        return true;
    }

    hfRepoHTML(repo) {
        const s = repo.summary;
        const quants = repo.quantizations || [];
        return `<div class="mp-view">
            <button class="mp-btn mp-btn-ghost" data-action="hf-back">← ${t('Back to results')}</button>
            <div class="mp-repo-detail-head">
                <h2>${esc(s.id)}</h2>
                <p>${esc(s.description)}</p>
                <div class="mp-card-meta">
                    <span>${(s.downloads / 1000).toFixed(0)}k ${t('downloads')}</span>
                    <span>${s.likes} likes</span>
                    ${s.license ? `<span>${esc(s.license)}</span>` : ''}
                    <a class="mp-link" href="https://huggingface.co/${esc(s.id)}" target="_blank" rel="noopener">${t('Open on HF')} ${icon('arrowUpRight')}</a>
                </div>
            </div>
            ${repo.warnings?.length ? `<div class="mp-warnings">${repo.warnings.map(w => `<div>${icon('alert')} ${esc(w)}</div>`).join('')}</div>` : ''}
            <h3 class="mp-section-title">${t('Detected GGUF quantizations ({n})', { n: quants.length })}</h3>
            ${quants.length ? `<p class="mp-view-sub">${t('Model weights: {min} (lightest quant) → {max} (heaviest)', { min: formatBytes(Math.min(...quants.map(q => q.total_bytes).filter(b => b > 0))), max: formatBytes(Math.max(...quants.map(q => q.total_bytes))) })}</p>` : ''}
            <div class="mp-quant-list">
                ${quants.map(q => {
                    const bc = q.compatibility ? compatBadge(q.compatibility.level) : '';
                    const shards = q.files.filter(f => f.is_shard).length;
                    return `<div class="mp-quant-row">
                        <div class="mp-quant-info">
                            <b>${esc(q.name)}${q.recommended ? ` <span class="mp-chip mp-chip-rec">${t('Recommended')}</span>` : ''}</b>
                            <span>${formatBytes(q.total_bytes)}${shards ? ` · ${q.files.length} fragments` : ''}${q.files.length > 1 && !shards ? ` · ${q.files.length} ${t(q.files.length>1?'files':'file')}` : ''}</span>
                        </div>
                        ${bc}
                        <div class="mp-card-actions">
                            <button class="mp-btn mp-btn-primary" data-action="hf-download" data-repo="${esc(s.id)}" data-quant="${esc(q.name)}">${t('Install')}</button>
                        </div>
                    </div>`;
                }).join('') || `<div class="mp-empty">${t('No GGUF file detected in this repository')}</div>`}
            </div>
            ${repo.mmproj_files?.length ? `
                <h3 class="mp-section-title">${t('Vision projector (mmproj)')}</h3>
                <div class="mp-quant-list">
                    ${repo.mmproj_files.map(f => `<div class="mp-quant-row">
                        <div class="mp-quant-info"><b>${esc(f.filename)}</b><span>${formatBytes(f.size_bytes)}</span></div>
                    </div>`).join('')}
                </div>` : ''}
            ${repo.other_files?.length ? `
                <h3 class="mp-section-title">${t('Other files')} (${repo.other_files.length})</h3>
                <div class="mp-file-list">
                    ${repo.other_files.slice(0, 40).map(f => `<div class="mp-file-row">
                        <span>${esc(f.filename)}</span><span class="mp-file-size">${formatBytes(f.size_bytes)}</span>
                    </div>`).join('')}
                </div>` : ''}
        </div>`;
    }

    installedFileName(m) {
        if (!m) return '';
        if (typeof m === 'string') return m;
        const p = m.path || m.name || '';
        return p.split(/[\\/]/).pop() || m.name || '';
    }

    installedDisplayName(m) {
        const fn_ = this.installedFileName(m);
        return fn_ ? formatModelDisplayName(fn_) : t('Unknown model');
    }

    myModelsHTML() {
        const installed = this.installedModels || [];
        return `<div class="mp-view">
            <h2 class="mp-view-title">${t('My models')}</h2>
            <p class="mp-view-sub">${t('Models installed locally and favorites.')}</p>
            ${installed.length ? `<div class="mp-installed-grid">
                ${installed.map(m => { const fn_ = this.installedFileName(m); return `<div class="mp-installed-card">
                    <b>${esc(this.installedDisplayName(m))}</b>
                    <span class="mp-installed-file">${esc(fn_)}</span>
                    <div class="mp-card-actions">
                        <button class="mp-btn mp-btn-ghost" data-action="open-installed" data-file="${esc(fn_)}">${t('Details')}</button>
                    </div>
                </div>`; }).join('')}
            </div>` : `<div class="mp-empty">${t('No model installed — browse the catalog or Hugging Face.')}</div>`}
        </div>`;
    }

    downloadsHTML() {
        const rows = [...this.downloads];
        for (const [id, p] of this.activeDownloads) {
            if (!rows.find(d => d.id === id)) {
                const rec = this._dlRecord(id);
                rows.unshift({ id, status: 'downloading', model_name: rec?.model_name || '…', file_label: rec?.file_label || '', downloaded_bytes: p.downloaded_bytes, total_bytes: p.total_bytes, speed_bps: p.speed_bps, eta_seconds: p.eta_seconds, started_at: '' });
            }
        }
        return `<div class="mp-view">
            <h2 class="mp-view-title">${t('Downloads')}</h2>
            ${rows.length ? `<div class="mp-dl-list">
                ${rows.map(d => {
                    const pct = d.total_bytes ? Math.min(100, (d.downloaded_bytes / d.total_bytes) * 100) : 0;
                    const statusCls = { downloading: 'dl-active', verifying: 'dl-verify', completed: 'dl-done', failed: 'dl-fail', cancelled: 'dl-cancel', paused: 'dl-pause' }[d.status] || '';
                    return `<div class="mp-dl-row ${statusCls}" data-dl-id="${esc(d.id)}">
                        <div class="mp-dl-info">
                            <b>${esc(d.model_name)}</b>
                            <span class="mp-dl-meta">${esc(d.file_label)} · ${formatBytes(d.downloaded_bytes)} / ${formatBytes(d.total_bytes)} · ${d.status === 'paused' ? t('Paused') : `${formatSpeed(d.speed_bps)} · ${formatEta(d.eta_seconds)}`}</span>
                            ${d.error ? `<span class="mp-dl-error">${esc(errText(d.error))}</span>` : ''}
                            ${d.warning ? `<span class="mp-dl-warning">${icon('alert')} ${esc(d.warning)}</span>` : ''}
                        </div>
                        <div class="mp-dl-bar"><div style="width:${pct}%"></div></div>
                        <div class="mp-dl-actions">
                            ${d.status === 'downloading' ? `<button class="mp-btn mp-btn-ghost" data-action="dl-pause" data-id="${esc(d.id)}">${t('Pause')}</button><button class="mp-btn mp-btn-ghost" data-action="dl-cancel" data-id="${esc(d.id)}">${t('Cancel')}</button>` : ''}
                            ${d.status === 'paused' ? `<button class="mp-btn mp-btn-ghost" data-action="dl-resume" data-id="${esc(d.id)}">${t('Resume')}</button><button class="mp-btn mp-btn-ghost" data-action="dl-cancel" data-id="${esc(d.id)}">${t('Cancel')}</button>` : ''}
                            ${d.status === 'completed' ? `<span class="mp-dl-check">${icon('check')}</span>` : ''}
                        </div>
                    </div>`;
                }).join('')}
            </div>` : `<div class="mp-empty">${t('No downloads')}</div>`}
        </div>`;
    }

    favoritesHTML() {
        const favs = this.favorites || [];
        return `<div class="mp-view">
            <h2 class="mp-view-title">${t('Favorites')}</h2>
            ${favs.length ? `<div class="mp-fav-list">
                ${favs.map(f => `<div class="mp-fav-row">
                    <div><b>${esc(f.name)}</b><span class="mp-fav-src">${SOURCE_LABELS[f.source] || f.source}${f.quant ? ' · ' + esc(f.quant) : ''}</span></div>
                    <button class="mp-btn mp-btn-ghost" data-action="fav-open" data-id="${esc(f.id)}">${t('Open')}</button>
                    <button class="mp-icon-btn" data-action="fav-remove" data-id="${esc(f.id)}">${icon('x')}</button>
                </div>`).join('')}
            </div>` : `<div class="mp-empty">${t('No favorites — use the star on model cards.')}</div>`}
        </div>`;
    }

    // ---------- overlays ----------

}
