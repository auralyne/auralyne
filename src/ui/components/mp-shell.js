// MarketplacePanel — Shell, discover, library home and hero views.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { esc, errText, icon, NAV_ICONS, LIBRARY_CATEGORIES } = _sh;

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

export class MpShellMethods {
    shellHTML() {
        // Extensions is a standalone screen — the model topnav only makes
        // sense on model views, so it is hidden while browsing plugins.
        const extMode = this.view === 'discover' && this.libraryPage === 'plugins';
        const nav = marketplaceService.navViews.map(v => `
            <button class="mp-topnav-item ${this.view === v.id && !this.categoryId ? 'active' : ''}"
                    data-action="nav" data-view="${v.id}">
                ${icon(NAV_ICONS[v.id] || 'dot')}<span>${t(v.label)}</span>
            </button>`).join('');

        return `
        <div class="mp-shell">
            <main class="mp-main" id="mp-main">
                ${extMode ? '' : `<nav class="mp-topnav">
                    ${nav}
                    <span class="mp-topnav-right">${this.catalogStatusLine()}</span>
                </nav>`}
                <div id="mp-view-body">${this.viewHTML()}</div>
            </main>
        </div>
        <div id="mp-overlays">${this.detailHTML()}${this.extDetailHTML()}${this.compareHTML()}${this.infoOverlayHTML()}</div>`;
    }

    catalogStatusLine() {
        const s = this.catalogStatus;
        if (!s) return '';
        const src = t({ remote: 'catalog up to date', cache: 'local cache', fallback: 'bundled catalog', local: 'local catalog', empty: 'empty' }[s.source] || s.source);
        return `<div class="mp-catalog-status" title="${esc(s.error || '')}">
            <span class="mp-dot ${s.source === 'remote' ? 'ok' : 'warn'}"></span>${esc(src)}
            ${s.version ? `<span class="mp-cat-version">v${esc(s.version)}</span>` : ''}
        </div>`;
    }

    viewHTML() {
        switch (this.view) {
            case 'discover': return this.discoverHTML();
            case 'explore': return this.exploreHTML();
            case 'categories': return this.categoriesHTML();
            case 'huggingface': return this.hfHTML();
            case 'my-models': return this.myModelsHTML();
            case 'downloads': return this.downloadsHTML();
            case 'favorites': return this.favoritesHTML();
            default: return '';
        }
    }

    // ---------- shared bits ----------

    hardwareCard(hw) {
        if (!hw) return `<div class="mp-hw-card mp-skeleton">&nbsp;</div>`;
        const gpu = (hw.gpus || []).filter(g => !/basic render/i.test(g.name)).slice(0, 2)
            .map(g => {
                const usable = g.usable_vram_bytes || g.dedicated_vram_bytes;
                const shared = g.shared_memory_bytes > 0 && usable > g.dedicated_vram_bytes
                    ? ` (+${formatBytes(g.shared_memory_bytes)} ${t('shared')})` : '';
                return `<div class="mp-hw-gpu">${esc(g.name)} · ${formatBytes(usable)} VRAM${shared}</div>`;
            }).join('');
        return `<div class="mp-hw-card">
            <div class="mp-hw-row"><span>CPU</span><b>${esc(hw.cpu_name || 'Inconnu')} · ${hw.cpu_threads} threads</b></div>
            <div class="mp-hw-row"><span>RAM</span><b>${formatBytes(hw.total_ram_bytes)}</b></div>
            <div class="mp-hw-row"><span>OS</span><b>${esc(hw.os)} / ${esc(hw.arch)}</b></div>
            <div class="mp-hw-row"><span>GPU</span><b>${gpu || t('None detected')}</b></div>
            <div class="mp-hw-row"><span>${t('Backend')}</span><b>${esc(hw.gpu_backend)}</b></div>
        </div>`;
    }

    modelCard(model, opts = {}) {
        const bc = this.installCompat(model);
        const fit = bc?.c?.level === 'excellent' || bc?.c?.level === 'compatible';
        const recQ = this.defaultQuantName(model);
        const recQuant = model.quantizations.find(q => q.name === recQ);
        const size = recQuant?.total_bytes ?? model.quantizations.map(q => q.total_bytes).sort((a, b) => a - b)[0];
        const fav = marketplaceService.isFavorite(this.favorites, model);
        const cats = modelCategories(model).map(c => `<span class="mp-chip">${esc(c)}</span>`).join('');
        const params = model.total_params_b
            ? `${model.total_params_b}B${model.active_params_b ? ` (actifs ${model.active_params_b}B)` : ''}`
            : '';
        const installed = model.installed_file ? `<span class="mp-chip mp-chip-installed">${t('Installed')}</span>` : '';
        const score = opts.score != null ? `<span class="mp-score">${Math.round(opts.score)}</span>` : '';
        const reasons = (opts.reasons || []).slice(0, 2).map(r => `<div class="mp-reason">${esc(r)}</div>`).join('');

        return `<article class="mp-card${fit ? ' mp-card-fit' : ''}" data-model-id="${esc(model.id)}">
            <div class="mp-card-head">
                <div class="mp-card-logo-tile">
                    ${model.logo ? this.mediaImgHTML(model.logo, 'mp-model-logo') : ''}
                </div>
                <div class="mp-card-title">
                    <h3>${esc(model.name)}</h3>
                    <span class="mp-card-publisher">${esc(model.publisher || SOURCE_LABELS[model.source] || model.source)}${_sh.libTrustedPublisher(model) ? ` <span class="mp-chip mp-chip-verified" title="${esc(t('Verified publisher'))}">${esc(t('verified'))}</span>` : ''}</span>
                </div>
                ${score}
            </div>
            <p class="mp-card-desc">${esc((model.description || '').slice(0, 160))}${(model.description || '').length > 160 ? '…' : ''}</p>
            <div class="mp-card-meta">
                ${params ? `<span>${esc(params)}</span>` : ''}
                ${model.architecture ? `<span>${esc(model.architecture)}</span>` : ''}
                ${size ? `<span>${formatBytes(size)}</span>` : ''}
                ${recQ ? `<span class="mp-chip mp-chip-quant${model.recommended_quant === recQ ? ' mp-chip-rec' : ''}">${esc(recQ)}</span>` : ''}
                ${model.vision ? `<span class="mp-chip">vision</span>` : ''}
            </div>
            <div class="mp-card-chips">${cats}${installed}</div>
            <div class="mp-card-foot">
                ${bc ? compatBadge(bc.c.level) : ''}
                <div class="mp-card-actions">
                    ${recQ && !model.installed_file ? `${this.quantSelectHTML(model, recQ)}<button class="mp-btn mp-btn-primary" data-action="quick-download" data-model-id="${esc(model.id)}" data-quant="${esc(recQ)}">${t('Install')}</button>` : ''}
                    <button class="mp-icon-btn ${fav ? 'fav' : ''}" data-action="fav" data-model-id="${esc(model.id)}" title="Favori">${icon('star')}</button>
                    <button class="mp-icon-btn" data-action="compare" data-model-id="${esc(model.id)}" title="Comparer">${icon('swap')}</button>
                    <button class="mp-btn mp-btn-ghost" data-action="detail" data-model-id="${esc(model.id)}">${t('Details')}</button>
                </div>
            </div>
            ${reasons}
        </article>`;
    }

    // ---------- views ----------

    discoverHTML() {
        // Library sub-pages render independently of discover data.
        if (this.libraryPage === 'add') return `<div class="mp-view mp-lib">${this.addModelHTML()}</div>`;
        if (this.libraryPage === 'plugins') {
            return `<div class="mp-view mp-lib">${this.pluginsHTML()}</div>`;
        }
        if (this.libraryPage === 'cat' && this.activeCategory) {
            return `<div class="mp-view mp-lib">${this.categoryPageHTML()}</div>`;
        }

        const d = this.discover;
        if (this.discoverLoading && !d) {
            return `<div class="mp-view"><div class="mp-skeleton-block"></div><div class="mp-skeleton-block"></div><div class="mp-skeleton-block"></div></div>`;
        }
        if (this.discoverError) {
            return `<div class="mp-view"><div class="mp-error">Erreur de chargement : ${esc(errText(this.discoverError))}
                <button class="mp-btn" data-action="retry-discover">${t('Retry')}</button></div></div>`;
        }
        if (!d) return `<div class="mp-view"><div class="mp-skeleton-block"></div></div>`;

        return `<div class="mp-view mp-lib">${this.libraryHomeHTML(d)}</div>`;
    }

    librarySubhead(title, sub) {
        return `<div class="mp-lib-subhead">
            <button class="mp-link-btn" data-action="lib-back">← ${t('Library')}</button>
            <h2>${esc(t(title))}</h2>
            ${sub ? `<p>${esc(t(sub))}</p>` : ''}
        </div>`;
    }

    // ---------- library home ----------

    libraryHomeHTML(d) {
        const top3 = this.topRecommended();
        return `
            <section class="mp-dsec">
                <div class="mp-dsec-head"><h3 class="mp-dsec-title">${t('Recommended for your hardware')}</h3></div>
                ${top3.length
                    ? `<div class="mp-hero-grid">${top3.map(s => this.heroModelCard(s)).join('')}</div>`
                    : `<div class="mp-empty mp-empty-inline">${t('Loading recommendations…')}</div>`}
            </section>
            <section class="mp-dsec">${this.actionButtonsHTML()}</section>
            ${this.installedSectionHTML()}
            ${this.categoriesGridHTML()}
            ${this.favoritesSectionHTML()}
            ${this.downloadsStripHTML()}
        `;
    }

    // Home recommendations: one generalist, one coder, one fast model.
    // Section picks come from mp_discover (best_generalist / best_coding /
    // best_lightweight); fallbacks scan the scored pool by category.
    // Only flagship models from official editors/quantizers are eligible —
    // no random community merges or uncensored fine-tunes.
    topRecommended() {
        return computeTopRecommended(this.discover);
    }

    // Quants the user can actually pick: compatible ones first
    // All quants are offered — compatible ones sort first, then by
    // quality (largest) — so the user can always pick a smaller/larger
    // variant even when it only "fits" partially.
    quantOptionsFor(model) {
        const RANK = { excellent: 3, compatible: 2, limited: 1 };
        return [...(model.quantizations || [])].sort((a, b) =>
            (RANK[b.compatibility?.level] || 0) - (RANK[a.compatibility?.level] || 0)
            || (b.total_bytes || 0) - (a.total_bytes || 0));
    }

    quantSelectHTML(model, recQ) {
        const opts = this.quantOptionsFor(model);
        if (opts.length < 2) return '';
        // Recommended quant first, then the rest by quality/size.
        opts.sort((a, b) => (a.name === recQ ? -1 : 0) - (b.name === recQ ? -1 : 0));
        const LVL = { excellent: t('optimal'), compatible: t('compatible'), limited: t('limited') };
        return `<select class="mp-quant-select" title="Choisir la quantification">
            ${opts.map(q => `<option value="${esc(q.name)}" ${q.name === recQ ? 'selected' : ''}>${esc(q.name)} · ${formatBytes(q.total_bytes)}${q.name === recQ ? ' · ' + t('recommended') : LVL[q.compatibility?.level] ? ' · ' + LVL[q.compatibility.level] : ''}</option>`).join('')}
        </select>`;
    }

    heroModelCard(s) {
        const m = s?.model || s;
        const tag = s?.tag || null;
        const bc = this.installCompat(m);
        const level = bc?.c?.level;
        const recQ = this.defaultQuantName(m);
        const quant = m.quantizations.find(q => q.name === recQ);
        const est = quant?.compatibility?.estimate;
        const size = quant?.total_bytes;
        const params = m.total_params_b ? `${m.total_params_b}B` : (m.active_params_b ? `~${m.active_params_b}B ${t('active')}` : '');
        const ctx = m.context_length ? `${Math.round(m.context_length / 1024)}k ctx` : '';
        const installed = !!m.installed_file;
        const avatar = (m.name || '?').split(/\s+/).slice(0, 2).map(w => w[0]).join('').toUpperCase();
        return `<article class="mp-hero-card ${level === 'excellent' ? 'mp-hero-best' : ''}">
            <div class="mp-hero-top">
                <div class="mp-hero-avatar">${m.logo ? this.mediaImgHTML(m.logo, 'mp-model-logo') : esc(avatar)}</div>
                <div class="mp-hero-id"><h4>${esc(m.name)}</h4><span>${esc(m.publisher || '')}</span></div>
                ${level ? compatBadge(level) : ''}
            </div>
            <p class="mp-hero-desc">${esc((m.description || '').slice(0, 150))}</p>
            <div class="mp-hero-chips">
                ${tag ? `<span class="mp-chip mp-chip-rec">${esc(tag)}</span>` : ''}
                ${params ? `<span class="mp-chip">${esc(params)}</span>` : ''}
                ${recQ ? `<span class="mp-chip mp-chip-quant">${esc(recQ)}</span>` : ''}
                ${size ? `<span class="mp-chip">${formatBytes(size)}</span>` : ''}
                ${ctx ? `<span class="mp-chip">${esc(ctx)}</span>` : ''}
                ${m.vision ? `<span class="mp-chip">vision</span>` : ''}
            </div>
            ${est ? `<div class="mp-hero-est">
                <span>VRAM ~${formatBytes(est.total_vram_needed_bytes || 0)}</span>
                <span>RAM ~${formatBytes(est.total_ram_needed_bytes || 0)}</span>
            </div>` : ''}
            <div class="mp-hero-actions">
                ${installed
                    ? `<span class="mp-installed-badge">${t('Installed')} ✓</span>`
                    : (recQ ? `${this.quantSelectHTML(m, recQ)}<button class="mp-btn mp-btn-primary" data-action="quick-download" data-model-id="${esc(m.id)}" data-quant="${esc(recQ)}">${t('Install')}</button>` : '')}
                <button class="mp-btn mp-btn-ghost" data-action="detail" data-model-id="${esc(m.id)}">${t('Details')}</button>
            </div>
        </article>`;
    }

    heroGridHTML() {
        const top3 = this.topRecommended();
        return top3.length
            ? `<div class="mp-hero-grid">${top3.map(s => this.heroModelCard(s)).join('')}</div>`
            : `<div class="mp-empty mp-empty-inline">${t('Loading recommendations…')}</div>`;
    }

    actionButtonsHTML() {
        return `<div class="mp-actions-row">
            <button class="mp-action-btn mp-action-primary" data-action="lib-page" data-page="add">
                <span class="mp-action-icon">${icon('plus')}</span>
                <span class="mp-action-text"><b>${t('Add a model')}</b><em>${t('Import a GGUF or search Hugging Face')}</em></span>
            </button>
        </div>`;
    }

    categoriesGridHTML() {
        const catalog = this.catalog || [];
        const ready = this.catalog && !this.catalogLoading;
        return `<section class="mp-dsec">
            <div class="mp-dsec-head"><h3 class="mp-dsec-title">${t('Categories')}</h3></div>
            <div class="mp-cat-grid">${LIBRARY_CATEGORIES.map(c => {
                const n = ready ? catalog.filter(c.pred).length : null;
                // Remote categories.json may override label/desc/icon of
                // a grid card via its `grid` field.
                const ov = this.catGridOverride().get(c.id);
                const label = ov ? this.catText(ov, 'label') || c.label : c.label;
                const desc = ov ? this.catText(ov, 'description') || c.desc : c.desc;
                const iconName = ov?.icon || c.icon;
                return `<button class="mp-lib-cat" data-action="lib-cat" data-cat="${c.id}">
                    <span class="mp-lib-cat-icon">${icon(iconName)}</span>
                    <span class="mp-lib-cat-text"><b>${esc(t(label))}</b><em>${esc(t(desc))}</em></span>
                    ${n != null ? `<span class="mp-lib-cat-count">${n}</span>` : ''}
                </button>`;
            }).join('')}</div>
        </section>`;
    }

    favoritesSectionHTML() {
        const favs = (this.favorites || []).slice(0, 6);
        if (!favs.length) return '';
        const findModel = (f) => {
            const pool = [
                ...(this.catalog || []),
                ...(this.discover?.top_models || []),
                ...(this.discover?.new_models || []),
                ...(this.discover?.light_models || []),
                ...(this.discover?.sections || []).map(s => s.model).filter(Boolean),
                ...(this.discover?.best_generalist?.model ? [this.discover.best_generalist.model] : []),
            ];
            return pool.find(m => m.id === f.id);
        };
        return `<section class="mp-dsec" id="mp-favs">
            <div class="mp-dsec-head">
                <h3 class="mp-dsec-title">${t('Your favorites')}</h3>
                <button class="mp-link-btn" data-action="nav" data-view="favorites">${t('See all')} ${icon('arrowRight')}</button>
            </div>
            <div class="mp-installed-strip">
                ${favs.map(f => {
                    const m = findModel(f);
                    return `<div class="mp-installed-card">
                        <div class="mp-mini-head"><b>${esc(f.name || f.id)}</b>${icon('star', 'mp-ico-fav')}</div>
                        <div class="mp-card-chips">
                            <span class="mp-chip">${esc(SOURCE_LABELS[f.source] || f.source || '')}</span>
                            ${f.quant ? `<span class="mp-chip mp-chip-quant">${esc(f.quant)}</span>` : ''}
                        </div>
                        <div class="mp-card-actions">
                            ${m ? `<button class="mp-btn mp-btn-ghost" data-action="detail" data-model-id="${esc(m.id)}">${t('Details')}</button>` : ''}
                            <button class="mp-icon-btn" data-action="fav-remove" data-id="${esc(f.id)}" title="Retirer">${icon('x')}</button>
                        </div>
                    </div>`;
                }).join('')}
            </div>
        </section>`;
    }

    downloadsStripHTML() {
        const active = [...this.activeDownloads.values()];
        if (!active.length) return '';
        return `<section class="mp-dsec">
            <div class="mp-dsec-head"><h3 class="mp-dsec-title">${t('Downloads in progress')}</h3>
                <button class="mp-link-btn" data-action="nav" data-view="downloads">${t('See all')} ${icon('arrowRight')}</button></div>
            <div class="mp-dl-strip">${active.map(d => {
                const rec = this._dlRecord(d.download_id);
                const name = rec ? `${rec.model_name}${rec.file_label ? ' · ' + rec.file_label : ''}` : (d.current_file || d.file_name || t('download'));
                return `<div class="mp-dl-strip-item" data-dl="${esc(d.download_id)}">
                <span class="mp-dl-strip-name">${esc(name)}</span>
                <span class="mp-dl-strip-pct">${d.total_bytes ? Math.round(100 * (d.downloaded_bytes || 0) / d.total_bytes) + '%' : '…'}</span>
            </div>`;}).join('')}</div>
        </section>`;
    }

    // ---------- Add Model page ----------

    addModelHTML() {
        const st = this.importState;
        return `
            ${this.librarySubhead(t('Add a model'), t('Import a local GGUF file or search Hugging Face.'))}
            <section class="mp-dsec">
                <div class="mp-dropzone ${st.status === 'probing' ? 'mp-dropzone-busy' : ''}" data-action="gguf-browse">
                    <div class="mp-dropzone-icon">${icon('download')}</div>
                    <b>${t('Import your own model')}</b>
                    <span>${t('Drag & drop GGUF file(s) here or click to browse — shards and companion files are detected automatically.')}</span>
                    <em class="mp-dropzone-ext">.GGUF</em>
                    ${st.status === 'probing' ? `<div class="mp-dropzone-spin">${t('Analyzing file…')}</div>` : ''}
                </div>
                ${st.error ? `<div class="mp-import-error">${icon('alert')} ${esc(st.error)}</div>` : ''}
                ${st.status === 'ready' && st.info ? this.importPopupHTML() : ''}
            </section>
            <section class="mp-dsec">
                <div class="mp-dsec-head"><h3 class="mp-dsec-title">${t('Hugging Face')}</h3><span class="mp-chip mp-chip-ok">${t('Online')}</span></div>
                ${this.hfHTML(true)}
            </section>
            <section class="mp-dsec">
                <div class="mp-dsec-head"><h3 class="mp-dsec-title">${t('Recommended for your hardware')}</h3></div>
                ${this.heroGridHTML()}
            </section>
            ${this.categoriesGridHTML()}
            ${this.downloadsStripHTML()}
        `;
    }

    importPopupHTML() {
        const st = this.importState;
        const i = st.info;
        const isMmproj = !!i.is_mmproj;
        const installed = this.installedModels || [];
        const rows = [
            [t('Detected name'), i.name || i.file_name],
            [t('Size'), formatBytes(i.size_bytes)],
            [t('Architecture'), i.architecture || t('unknown')],
            [t('Quantization'), i.quant_name],
            [t('Context'), i.context_length ? `${i.context_length.toLocaleString()} tokens` : t('unknown')],
            [t('Type'), isMmproj ? t('Vision projector (mmproj)') : t('Model')],
            [t('Location'), isMmproj ? t('Folder of the chosen model') : t('Dedicated subfolder in the models folder')],
        ];
        const progressHtml = st.importing ? `<div class="mp-import-progress"><div class="mp-import-progress-bar" style="width:0%"></div></div><div class="mp-import-progress-pct">0%</div>` : '';
        const targetHtml = isMmproj ? `<div class="mp-plugin-field"><label>${t('Target model')}</label>
                    <select class="mp-search" id="mp-import-target">
                        <option value="">— ${t('Choose an installed model')} —</option>
                        ${installed.map(m => `<option value="${esc(m.path || m.name)}" ${st.targetModel === (m.path || m.name) ? 'selected' : ''}>${esc(m.name || m.path)}</option>`).join('')}
                    </select></div>
                ${!installed.length ? `<div class="mp-import-warn">${icon('alert')} ${t('No model installed: import the main GGUF model first.')}</div>` : ''}` :
            `<div class="mp-plugin-field"><label>${t('Custom name')}</label>
                    <input class="mp-search" id="mp-import-name" value="${esc(st.customName || '')}" placeholder="${t('GGUF filename')}"></div>`;
        const companionRow = (label, file, action) => `<div class="mp-import-row"><span>${esc(label)}</span>
            <b>${file ? esc(file.split(/[\\/]/).pop()) : `<button class="mp-btn mp-btn-ghost" data-action="${action}">${t('Choose file…')}</button>`}</b></div>`;
        const companionsHtml = isMmproj ? '' : `
            <div class="mp-plugin-field"><label>${t('Companion files (optional)')}</label>
                ${companionRow(t('Draft / MTP model'), st.draftFile, 'gguf-pick-draft')}
                ${companionRow(t('Vision projector (mmproj)'), st.mmprojFile, 'gguf-pick-mmproj')}
                ${(st.extraFiles && st.extraFiles.length) ? `<div class="mp-import-row"><span>${t('Additional files selected')}</span><b>${st.extraFiles.length}</b></div>` : ''}
            </div>
            <p class="mp-plugin-note">${t('Draft/speculative-decoding and vision files are copied next to the model. Support depends on the engine build.')}</p>`;
        return `<div class="mp-overlay" data-action="gguf-cancel-overlay">
            <div class="mp-import-card">
                <h3>${isMmproj ? t('Import mmproj') : t('Import model')}</h3>
                <div class="mp-import-rows">
                    ${rows.map(([k, v]) => `<div class="mp-import-row"><span>${esc(k)}</span><b>${esc(v)}</b></div>`).join('')}
                </div>
                ${targetHtml}
                ${companionsHtml}
                ${i.safety_warning ? `<div class="mp-import-warn">${icon('alert')} ${esc(i.safety_warning)}</div>` : ''}
                ${progressHtml}
                <p class="mp-plugin-note">${isMmproj
                    ? t('The vision projector will be copied into the chosen model folder (models/{model}/).', { model: '…' })
                    : t('The file will be copied into its own subfolder of the models folder — you can add its mmproj afterwards.')}</p>
                <div class="mp-card-actions">
                    <button class="mp-btn mp-btn-primary" data-action="gguf-confirm" ${st.importing || (isMmproj && !st.targetModel) ? 'disabled' : ''}>${st.importing ? t('Importing…') : t('Import')}</button>
                    <button class="mp-btn mp-btn-ghost" data-action="gguf-cancel">${t('Cancel')}</button>
                </div>
                ${st.error ? `<div class="mp-import-error">${icon('alert')} ${esc(st.error)}</div>` : ''}
            </div>
        </div>`;
    }

}
