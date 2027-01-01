// MarketplacePanel — Library pages, categories, plugin loader.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { esc, mpMatch, icon, LIBRARY_CATEGORIES, libTrustedPublisher } = _sh;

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

export class MpLibraryMethods {
    async openPlugins() {
        this.view = 'discover';
        this.categoryId = null;
        this.detail = null;
        this.libraryPage = 'plugins';
        this.activeCategory = null;
        this.plugins.kind = null;
        this.plugins.filter = 'all';
        this.isOpen = true;
        try {
            const chatContainer = document.querySelector('.chat-container');
            if (chatContainer) chatContainer.classList.add('hidden');
            document.getElementById('app')?.classList.add('overlay-open');
            const marketplacePage = document.getElementById('marketplace-page');
            if (marketplacePage) {
                mountAppBackground(marketplacePage);
                marketplacePage.classList.remove('hidden');
            }
            await this.render();
            this.loadViewData('discover');
            this.loadPlugins();
        } catch (e) {
            console.error('[Marketplace] openPlugins() crashed:', e);
            // Same desync guard as open(): never leave isOpen=true on a
            // hidden page — it dead-locks the sidebar nav until reload.
            this.isOpen = false;
            document.getElementById('marketplace-page')?.classList.add('hidden');
            document.getElementById('app')?.classList.remove('overlay-open');
        }
    }

    openLibraryPage(page) {
        this.navPush();
        this.libraryPage = page;
        this.activeCategory = null;
        this.catState = { q: '', size: 'any', arch: 'all', quant: 'all', sort: 'relevance' };
        if (page === 'plugins') this.loadPlugins();
        if (page === 'add') { this.loadCatalog(); this.loadHfTokenStatus(); }
        this.render();
    }

    openLibraryCategory(catId) {
        const cat = LIBRARY_CATEGORIES.find(c => c.id === catId);
        if (!cat) return;
        this.navPush();
        this.libraryPage = 'cat';
        this.activeCategory = catId;
        this.catState = { q: '', size: 'any', arch: 'all', quant: 'all', sort: 'relevance' };
        if (!this.catalog) this.loadCatalog();
        this.render();
    }

    // ---------- library category page ----------

    libQuantName(m) {
        return this.defaultQuantName(m);
    }

    libSizeBucket(m) {
        const p = m.total_params_b;
        if (!p) return null;
        if (p < 8) return 'small';
        if (p <= 20) return 'medium';
        return 'large';
    }

    categoryModelsFiltered() {
        const cat = LIBRARY_CATEGORIES.find(c => c.id === this.activeCategory);
        if (!cat) return { cat: null, models: [] };
        const cs = this.catState;
        let ms = (this.catalog || []).filter(cat.pred);
        const q = (cs.q || '').trim();
        if (q) ms = ms.filter(m => mpMatch(
            [m.name, m.description, m.publisher, m.architecture, ...(m.categories || [])], q));
        if (cs.arch !== 'all') ms = ms.filter(m => m.architecture === cs.arch);
        if (cs.quant !== 'all') ms = ms.filter(m => this.libQuantName(m) === cs.quant);
        if (cs.size !== 'any') ms = ms.filter(m => this.libSizeBucket(m) === cs.size);
        // Relevance sort surfaces vetted publishers (official labs, known
        // quantizers) first — unknown publishers stay reachable below.
        if (cs.sort === 'relevance') {
            ms = ms.map((m, i) => [m, i])
                .sort((a, b) => (Number(libTrustedPublisher(b[0])) - Number(libTrustedPublisher(a[0]))) || (a[1] - b[1]))
                .map(x => x[0]);
        }
        // Popularity/date sorts bypass the relevance score, so models
        // that cannot run on this machine (best quant = Incompatible)
        // would surface at the top. Hide them from those sorts — they
        // remain reachable via "pertinence" and search.
        const runnable = (m) => {
            const bc = bestCompat(m);
            return !bc || bc.c.level !== 'incompatible';
        };
        if (cs.sort === 'popular') {
            ms = ms.filter(runnable).sort((a, b) => (b.downloads || b.likes || 0) - (a.downloads || a.likes || 0));
        } else if (cs.sort === 'recent') {
            ms = ms.filter(runnable).sort((a, b) => String(b.last_modified || '').localeCompare(String(a.last_modified || '')));
        }
        return { cat, models: ms };
    }

    categoryPageHTML() {
        const { cat, models } = this.categoryModelsFiltered();
        if (!cat) return this.libraryHomeHTML(this.discover || {});
        const cs = this.catState;
        const all = (this.catalog || []).filter(cat.pred);
        const archs = [...new Set(all.map(m => m.architecture).filter(Boolean))].sort();
        const qfreq = {};
        all.forEach(m => { const n = this.libQuantName(m); if (n) qfreq[n] = (qfreq[n] || 0) + 1; });
        const quants = Object.entries(qfreq).sort((a, b) => b[1] - a[1]).slice(0, 12).map(([n]) => n);
        const opt = (v, label, cur) => `<option value="${esc(v)}" ${cur === v ? 'selected' : ''}>${esc(label)}</option>`;

        return `
            ${this.librarySubhead(cat.label, cat.desc)}
            <div class="mp-cat-toolbar">
                <input class="mp-search" id="mp-cat-search" placeholder="${t('Search in {cat}…', { cat: esc(t(cat.label)) })}" value="${esc(cs.q)}">
                <select class="mp-select" data-cat-filter="size">
                    ${opt('any', t('All sizes'), cs.size)}${opt('small', '< 8B', cs.size)}${opt('medium', '8–20B', cs.size)}${opt('large', '> 20B', cs.size)}
                </select>
                <select class="mp-select" data-cat-filter="arch">
                    ${opt('all', t('All architectures'), cs.arch)}${archs.map(a => opt(a, a, cs.arch)).join('')}
                </select>
                <select class="mp-select" data-cat-filter="quant">
                    ${opt('all', t('All quants'), cs.quant)}${quants.map(q2 => opt(q2, q2, cs.quant)).join('')}
                </select>
                <select class="mp-select" data-cat-filter="sort">
                    ${opt('relevance', t('Sort: relevance'), cs.sort)}${opt('popular', t('Popularity'), cs.sort)}${opt('recent', t('Publication date'), cs.sort)}
                </select>
            </div>
            <div class="mp-card-grid">
                ${models.map(m => this.modelCard(m)).join('') || `<div class="mp-empty">${t('No model matches the filters.')}</div>`}
            </div>
            <p class="mp-cat-count">${models.length} ${t(models.length > 1 ? 'models' : 'model')}</p>
        `;
    }

    installedSectionHTML() {
        const installed = this.installedModels || [];
        const shown = installed.slice(0, 4);
        const capBadge = (m, kind) => {
            const st = m?.capabilities?.[kind]?.status;
            return st === 'Supported' ? `<span class="mp-chip mp-chip-cap">${kind === 'vision' ? 'vision' : kind}</span>` : '';
        };
        return `<section class="mp-dsec">
            <div class="mp-dsec-head">
                <h3 class="mp-dsec-title">${t('On your machine')}</h3>
                ${installed.length ? `<button class="mp-link-btn" data-action="nav" data-view="my-models">${installed.length} ${t(installed.length > 1 ? 'installed' : 'installed')} · ${t('See all')} →</button>` : ''}
            </div>
            ${shown.length ? `<div class="mp-installed-strip">
                ${shown.map(m => { const fn_ = this.installedFileName(m); return `<div class="mp-installed-card">
                    <div class="mp-mini-head"><b>${esc(this.installedDisplayName(m))}</b></div>
                    <div class="mp-card-chips">${capBadge(m, 'vision')}${capBadge(m, 'thinking')}${capBadge(m, 'tools')}</div>
                    <div class="mp-card-actions">
                        <button class="mp-btn mp-btn-ghost" data-action="open-installed" data-file="${esc(fn_)}">${t('Open')} ${icon('arrowRight')}</button>
                    </div>
                </div>`; }).join('')}
            </div>` : `<div class="mp-empty mp-empty-inline">${t('No model installed — explore the catalog below.')}</div>`}
        </section>`;
    }

    // Base-model key: strip quant/edition suffixes so that
    // "gemma-4-12B-it", "gemma-4-12b-it-qat" and "…-q4_0" collapse
    // into one recommendation slot.
    baseModelKey(m) {
        return computeBaseModelKey(m);
    }

    // keep: optional predicate — when several catalog variants share a
    // base model, prefer the ones passing it (e.g. official publishers)
    // before falling back to raw score.
    recommendedPool(keep) {
        return computeRecommendedPool(this.discover, keep);
    }

    // ---------- plugins (extensions) ----------

    async loadPlugins() {
        const p = this.plugins;
        // openPlugins()/loadViewData()/content-sync can fire this while a
        // previous load is still in flight — share one promise instead of
        // duplicating every IPC call.
        if (p._inflight) return p._inflight;
        p._inflight = this._loadPluginsInner().finally(() => { p._inflight = null; });
        return p._inflight;
    }

    async _loadPluginsInner() {
        const p = this.plugins;
        const jobs = [];
        if (!p.connectors) jobs.push((async () => {
            try { p.connectors = await tauriClient.getMcpConnectors(); }
            catch (e) { p.error = e?.message || String(e); p.connectors = []; }
        })());
        jobs.push((async () => {
            try {
                const list = await tauriClient.mcpConnectorsStatus();
                p.status = {};
                for (const s of list || []) p.status[s.connector_id] = s;
            } catch (_) { /* status is best-effort */ }
        })());
        if (p.tools === null) jobs.push((async () => {
            try { p.tools = await tauriClient.pluginsToolsList(); } catch (e) { p.tools = []; }
        })());
        if (p.packs === null) jobs.push((async () => {
            try { p.packs = await tauriClient.pluginsPackList(); } catch (e) { p.packs = []; }
        })());
        if (p.skills === null) jobs.push((async () => {
            try { p.skills = await tauriClient.skillsList(); } catch (e) { p.skills = []; }
        })());
        // An empty catalog is retried on every load — a transient fetch
        // failure must not leave the Extensions view blank all session.
        if (p.catalog === null || (Array.isArray(p.catalog) && p.catalog.length === 0)) jobs.push((async () => {
            try { p.catalog = await tauriClient.pluginsCatalogList(); } catch (e) { p.catalog = []; }
        })());
        // Skills catalog (GitHub `skills` release): installable skill
        // bundles merged into the extensions grid as kind:'skill' cards.
        // Local cache read — cheap enough to refresh on every load.
        jobs.push((async () => {
            try { p.skillsCatalog = await tauriClient.skillsCatalogList(); }
            catch (e) { p.skillsCatalog = p.skillsCatalog || []; }
        })());
        // Installed-model scan feeds the "new user" check that pins the
        // official packs — only fetched while the list is empty.
        if (!this.installedModels?.length) jobs.push(this.loadInstalledModels());
        if (!jobs.length) return;
        p.loading = true; p.error = null;
        await Promise.all(jobs);
        p.loading = false;
        if (this.isOpen) this.render();
    }

}
