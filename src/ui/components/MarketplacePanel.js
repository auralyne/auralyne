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

import * as _sh from './mpShared.js';
const { content_contains, esc, errText, mpNorm, isLoopbackMcpUrl, mpMatch, ICONS, icon, NAV_ICONS, libTags, libHas, libModalities, libMinQuantBytes, LIBRARY_CATEGORIES } = _sh;

// Feature modules: method classes mixed into MarketplacePanel.prototype.
import { MpShellMethods } from './mp-shell.js';
import { MpImportMethods } from './mp-import.js';
import { MpLibraryMethods } from './mp-library.js';
import { MpMediaMethods } from './mp-media.js';
import { MpPluginCardsMethods } from './mp-plugin-cards.js';
import { MpPluginViewsMethods } from './mp-plugin-views.js';
import { MpPluginDetailMethods } from './mp-plugin-detail.js';
import { MpPluginActionsMethods } from './mp-plugin-actions.js';
import { MpExploreMethods } from './mp-explore.js';
import { MpDetailMethods } from './mp-detail.js';
import { MpEventsMethods } from './mp-events.js';
import { applyMixins } from '../../utils/mixins.js';

export class MarketplacePanel {
    constructor() {
        this.isOpen = false;
        this.installedModels = [];
        this.hardwareInfo = null;

        // Navigation state
        this.view = 'discover';
        this.categoryId = null;
        this.navHistory = [];      // drill-down snapshots for "back" actions

        // Data caches
        this.discover = null;
        this.discoverLoading = false;
        this.discoverError = null;
        this.catalog = null;
        this.catalogLoading = false;
        this.catalogStatus = null;
        this.categories = null;
        this.categoryModels = null;
        this.favorites = [];
        this.downloads = [];
        this.activeDownloads = new Map(); // downloadId -> progress

        // Detail / compare overlays
        this.detail = null;        // { model, loading, error, tab }
        this.extDetailId = null;   // extension entry open in the detail overlay
        this.infoOverlay = null;   // { title, loading, text, error }
        this.compareSet = [];      // MarketplaceModel[]
        this.compareOpen = false;

        // Hugging Face explorer state
        this.hf = {
            // GGUF-only by default: the marketplace installs GGUF files,
            // safetensors/other repos are noise in search results.
            query: '', filters: new Set(['gguf']), sort: 'downloads',
            results: null, loading: false, error: null,
            repo: null, repoLoading: false, repoError: null,
            tokenConfigured: false, showTokenForm: false,
        };
        this._hfDebounce = null;

        // Library (Discover) page state
        this.libraryPage = 'home';    // 'home' | 'add' | 'plugins' | 'cat'
        this.activeCategory = null;
        this.catState = { q: '', size: 'any', arch: 'all', quant: 'all', sort: 'relevance' };
        this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', extraFiles: [] };
        this._catDebounce = null;
        this.plugins = {
            connectors: null, loading: false, error: null,
            status: {},             // id -> {state, detail, needs_auth, tools}
            // 'tool' | 'skill' | 'pack' | 'mcp' | null (= category grid)
            kind: null,
            query: '', filter: 'all',
            tools: null, packs: null, skills: null, catalog: null,
            skillsCatalog: null,   // GitHub skills release entries (CatalogSkill[])
            preview: null,          // {kind:'tool'|'pack'|'skill', token, data, path}
            busy: false,
        };

        // Legacy download state (kept for the old single-file flow)
        this.downloadingModel = null;
        this.downloadProgress = 0;
        this.downloadStatus = '';
        this.downloadSpeed = 0;
        this.downloadEta = 0;

        this.setupEventListeners();
    }

    // ---------- events ----------

    setupEventListeners() {
        if (!window.__TAURI__) return;
        const listen = (name, fn) => window.__TAURI__.event.listen(name, fn);

        listen('mp_download_progress', (e) => {
            this.onDownloadProgress(e.payload);
        });
        listen('mp_download_started', (e) => {
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });
        listen('mp_download_completed', (e) => {
            this.activeDownloads.delete(e.payload.id);
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.loadInstalledModels().then(() => this.refreshCurrentView());
        });
        listen('mp_download_failed', (e) => {
            this.activeDownloads.delete(e.payload.id);
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });
        listen('mp_download_cancelled', (e) => {
            this.activeDownloads.delete(e.payload.id);
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });
        listen('mp_download_verifying', (e) => {
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });
        listen('mp_download_paused', (e) => {
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });
        listen('mp_download_resumed', (e) => {
            this.downloads = [e.payload, ...this.downloads.filter(d => d.id !== e.payload.id)];
            this.refreshCurrentView();
        });

        // Legacy events — kept so the old download path still updates UI.
        listen('model_download_completed', () => {
            this.loadInstalledModels().then(() => this.refreshCurrentView());
        });

        // Native file drop (Tauri) — paths of dropped files.
        listen('tauri://file-drop', (e) => {
            const p = e.payload;
            const paths = Array.isArray(p) ? p : (p?.paths || []);
            const ggufs = paths.filter(x => /\.gguf$/i.test(x));
            if (ggufs.length && this.libraryPage === 'add') this.probeGgufSelection(ggufs);
        });

        // MCP OAuth progress — the flow blocks up to 5 min while the user
        // authorizes in the browser; reflect live stages on the card.
        listen('mcp:auth', (e) => {
            const { connector, stage } = e.payload || {};
            if (!connector) return;
            const card = document.querySelector(
                `.mp-ext-card[data-ext-id="${CSS.escape(connector)}"]`);
            if (!card) return;
            const tag = card.querySelector('.mp-ext-card-meta .mp-ext-status');
            if (!tag) return;
            const labels = {
                browser_opening: 'Opening browser…',
                waiting_for_user: 'Waiting for authorization…',
                exchanging_code: 'Finishing…',
                connected: 'Connected',
            };
            if (stage === 'connected') {
                // Final state comes from a real status refresh.
                this.plugins.connectors = null;
                this.loadPlugins().then(() => this.refreshExtCard(connector));
                return;
            }
            tag.className = 'mp-ext-status warn';
            tag.textContent = t(labels[stage] || 'Authorizing…');
        });

        // Background channel sync finished — refresh whichever list is
        // affected so auto-installed connectors and resynced catalogs
        // show up without a manual reload.
        listen('auralyne-content-sync', (e) => {
            const ch = e.payload?.channel;
            if (ch === 'mcps') {
                this.plugins.connectors = null;
                this.plugins.catalog = null;
                this.loadPlugins();
            } else if (ch === 'models') {
                this.loadInstalledModels().then(() => this.refreshCurrentView());
            }
        });

        // Chunked import progress (multi-GB GGUF copies).
        listen('mp_import_progress', (e) => {
            const st = this.importState;
            if (st && st.importing) {
                st.progress = e.payload;
                const bar = document.querySelector('.mp-import-progress-bar');
                const pct = document.querySelector('.mp-import-progress-pct');
                if (bar) bar.style.width = `${Math.round(e.payload.percent || 0)}%`;
                if (pct) pct.textContent = `${Math.round(e.payload.percent || 0)}%`;
            }
        });
    }

    // ---------- lifecycle ----------

    async init() {
        console.log('[Marketplace] Initializing');
        // Fire everything in parallel — nothing blocks the discover preload.
        // Re-render when the scan lands: the discover view may already be
        // painted with an empty "On your machine" section.
        this.loadInstalledModels().then(() => this.refreshCurrentView()).catch(() => {});
        this.loadFavorites();
        this.loadDownloads();
        this.loadViewData('discover');
        // Warm the extensions data in the background — the plugins view
        // then paints instantly instead of skeleton-flashing on first
        // visit (catalog/connectors/skills all resolve while the user
        // is still on the model library).
        this.loadPlugins().catch(() => {});
    }

    async open() {
        console.log('[Marketplace] open() called');
        this.isOpen = true;
        // Coming from the Extensions screen must land on the model
        // library, not stay stuck on the plugins page — and not on
        // whatever view tab was last active either (view/detail can be
        // stale from browsing before opening extensions).
        if (this.libraryPage === 'plugins') {
            this.libraryPage = 'home';
            this.plugins.kind = null;
            this.view = 'discover';
            this.detail = null;
            this.categoryId = null;
            // In-panel "back" must not resurrect the extensions page the
            // user just left via the sidebar.
            this.navHistory = [];
        }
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
            this.loadViewData(this.view);
            // The discover preload may still be in flight (or may have
            // failed before the models dir was ready) — refresh the
            // installed-models strip once the scan resolves.
            this.loadInstalledModels().then(() => this.refreshCurrentView()).catch(() => {});
        } catch (e) {
            console.error('[Marketplace] open() crashed:', e);
            // Restore a consistent closed state: isOpen=true + hidden page
            // would dead-lock every later nav click (early return).
            this.isOpen = false;
            document.getElementById('marketplace-page')?.classList.add('hidden');
            document.getElementById('app')?.classList.remove('overlay-open');
        }
    }

    close() {
        this.isOpen = false;
        const chatContainer = document.querySelector('.chat-container');
        const sidebar = document.querySelector('.sidebar');
        if (chatContainer) chatContainer.classList.remove('hidden');
        if (sidebar) sidebar.classList.remove('hidden');
        document.getElementById('app')?.classList.remove('overlay-open');
        document.getElementById('marketplace-page')?.classList.add('hidden');
    }

    // ---------- data loading ----------

    async loadInstalledModels() {
        try {
            const data = await modelService.discover();
            this.installedModels = data || [];
        } catch (e) {
            console.error('[Marketplace] discover failed', e);
            this.installedModels = [];
        }
    }

    async loadAllModels() { await this.loadInstalledModels(); }
    async loadHardwareInfo() {
        try { this.hardwareInfo = await marketplaceService.hardware(); }
        catch (e) { this.hardwareInfo = null; }
    }

    async loadFavorites() {
        try { this.favorites = await marketplaceService.favoritesList(); }
        catch { this.favorites = []; }
    }

    async loadDownloads() {
        try { this.downloads = await marketplaceService.downloadsList(); }
        catch { this.downloads = []; }
    }

    async loadViewData(view) {
        switch (view) {
            case 'discover':
                this.loadCatalog();
                this.loadHfTokenStatus();
                if (this.libraryPage === 'plugins') this.loadPlugins();
                return this.loadDiscover();
            case 'explore': return this.loadCatalog();
            case 'categories': return this.loadCategories();
            case 'huggingface': return this.loadHfTokenStatus();
            case 'my-models': return this.loadInstalledModels();
            case 'downloads': return this.loadDownloads();
            case 'favorites': return this.loadFavorites();
        }
    }

    async loadDiscover() {
        if (this.discover && !this.discoverError) return;
        this.discoverLoading = true; this.discoverError = null;
        try {
            this.discover = await marketplaceService.discover();
        } catch (e) {
            this.discoverError = e?.message || String(e);
        } finally {
            this.discoverLoading = false;
            if (this.isOpen) this.refreshCurrentView();
        }
    }

    async loadCatalog() {
        if (this.catalog && !this.catalogError) return;
        this.catalogLoading = true; this.catalogError = null;
        try {
            const [models, status] = await Promise.all([
                marketplaceService.listCatalog(),
                marketplaceService.catalogStatus(),
            ]);
            this.catalog = models;
            this.catalogStatus = status;
        } catch (e) {
            this.catalogError = e?.message || String(e);
            this.catalog = this.catalog || [];
        } finally {
            this.catalogLoading = false;
            if (this.isOpen) this.refreshCurrentView();
        }
    }

    async loadCategories() {
        if (this.categories) return;
        try { this.categories = await marketplaceService.categories(); this._catGrid = null; }
        catch { this.categories = []; }
        if (this.isOpen) this.refreshCurrentView();
    }

    async loadCategoryModels(catId) {
        this.categoryId = catId;
        this.categoryModels = null;
        try { this.categoryModels = await marketplaceService.categoryModels(catId); }
        catch (e) { this.categoryModels = []; console.error(e); }
        if (this.isOpen) this.refreshCurrentView();
    }

    async loadHfTokenStatus() {
        try { this.hf.tokenConfigured = (await marketplaceService.hfTokenStatus())?.configured || false; }
        catch { this.hf.tokenConfigured = false; }
    }

    // ---------- navigation ----------

    async navigate(view) {
        if (this.view === view && !this.categoryId) { this.render(); return; }
        this.navHistory = [];
        this.view = view;
        this.categoryId = null;
        this.detail = null;
        if (view === 'discover') { this.libraryPage = 'home'; this.activeCategory = null; }
        await this.render();
        this.loadViewData(view);
    }

    async openCategory(catId) {
        this.navPush();
        this.view = 'categories';
        this.categoryId = catId;
        this.detail = null;
        await this.render();
        this.loadCategoryModels(catId);
    }

    // Overlay-only re-render: detail/compare/info/ext-detail popups live
    // in #mp-overlays — patching just that node avoids rebuilding the
    // whole marketplace DOM (which flashed the page on every open).
    renderOverlays() {
        const host = document.getElementById('mp-overlays');
        if (!host) { this.render(); return; }
        host.innerHTML = `${this.detailHTML()}${this.extDetailHTML()}${this.compareHTML()}${this.infoOverlayHTML()}`;
        this.resolveMediaImages(host);
    }

    async openDetail(model) {
        this.detail = { model, loading: true, error: null, tab: 'presentation' };
        this.renderOverlays();
        try {
            // Re-fetch full detail (catalog entry may lack HF file list)
            const full = await marketplaceService.modelDetail(model.id);
            this.detail = { model: full, loading: false, error: null, tab: this.detail?.tab || 'presentation' };
        } catch (e) {
            this.detail = { model, loading: false, error: e?.message || String(e), tab: 'presentation' };
        }
        if (this.isOpen) this.renderOverlays();
    }

    closeDetail() { this.detail = null; this.renderOverlays(); }

    // Tab switch inside the model detail overlay: patch ONLY the tab
    // body + active states in place. A full render() rebuilt the whole
    // marketplace DOM and flashed the entire page for a tab change.
    setDetailTab(tab) {
        if (!this.detail || this.detail.tab === tab) return;
        this.detail.tab = tab;
        const detail = document.querySelector('.mp-overlay .mp-detail');
        if (!detail) { this.render(); return; }
        detail.querySelectorAll('.mp-tab').forEach(b => {
            b.classList.toggle('active', b.dataset.tab === tab);
        });
        const body = detail.querySelector('.mp-detail-body');
        if (body) {
            body.innerHTML = this.detailTabHTML(this.detail.model, tab);
            this.resolveMediaImages(body);
        }
    }

    // Compatibility of the quant the user would actually install
    // (recommended_quant first). More honest than the best quant —
    // nearly every multi-quant repo has *some* tiny quant that fits.
    // Quant installed by default: the engine's pick first, then the
    // catalog-flagged one — but never a quant that cannot run when a
    // compatible alternative exists.
    defaultQuantName(model) {
        if (model.recommended_quant) return model.recommended_quant;
        const BAD = new Set(['incompatible', 'discouraged']);
        const flagged = model.quantizations.find(q => q.recommended);
        if (flagged && !BAD.has(flagged.compatibility?.level)) return flagged.name;
        const b = bestCompat(model);
        if (b && !BAD.has(b.c.level)) return b.q.name;
        return flagged?.name || model.quantizations[0]?.name || '';
    }

    installCompat(model) {
        const name = this.defaultQuantName(model);
        const q = model.quantizations.find(x => x.name === name);
        return q?.compatibility ? { q, c: q.compatibility } : bestCompat(model);
    }

    // ---------- drill-down navigation history ----------

    navSnapshot() {
        const main = document.getElementById('mp-main');
        return {
            view: this.view,
            categoryId: this.categoryId,
            libraryPage: this.libraryPage,
            activeCategory: this.activeCategory,
            catState: { ...this.catState },
            hf: {
                query: this.hf.query,
                filters: new Set(this.hf.filters),
                sort: this.hf.sort,
                results: this.hf.results,
                repo: this.hf.repo,
            },
            exploreQuery: this._exploreQuery || '',
            scrollTop: main ? main.scrollTop : 0,
        };
    }

    navPush() {
        if (this._restoringNav || this._skipNextNavPush) {
            this._skipNextNavPush = false;
            return;
        }
        this.navHistory.push(this.navSnapshot());
        if (this.navHistory.length > 30) this.navHistory.shift();
    }

    async navBack(fallback) {
        const s = this.navHistory.pop();
        if (!s) { if (fallback) fallback(); return; }
        this._restoringNav = true;
        this.view = s.view;
        this.categoryId = s.categoryId;
        this.libraryPage = s.libraryPage;
        this.activeCategory = s.activeCategory;
        this.catState = s.catState;
        this.hf.query = s.hf.query;
        this.hf.filters = s.hf.filters;
        this.hf.sort = s.hf.sort;
        this.hf.results = s.hf.results;
        this.hf.repo = s.hf.repo;
        this.hf.repoError = null;
        this.hf.repoLoading = false;
        this.hf.lastRepoId = null;
        this._exploreQuery = s.exploreQuery;
        this.detail = null;
        this._restoringNav = false;
        await this.render();
        const m = document.getElementById('mp-main');
        if (m && s.scrollTop) m.scrollTop = s.scrollTop;
        this.loadViewData(this.view);
        if (this.view === 'categories' && this.categoryId) this.loadCategoryModels(this.categoryId);
    }

    // ---------- favorites ----------

    async toggleFavorite(model, quant) {
        try {
            const before = this.favorites.length;
            this.favorites = await marketplaceService.toggleFavorite(this.favorites, model, quant);
            if (this.favorites.length === before) {
                // removed
            }
        } catch (e) {
            console.error('[Marketplace] favorite toggle failed:', e);
            notifications.error({ title: t('Favorite'), description: String(e?.message || e) });
            return;
        }
        this.patchFavoriteUI(model);
    }

    // Star toggles must not rebuild the whole marketplace DOM (the old
    // render() flashed the entire page). Flip .fav on every star for
    // this model + refresh overlays; only the favorites list view
    // needs a real re-render since membership changed.
    patchFavoriteUI(model) {
        const isFav = marketplaceService.isFavorite(this.favorites, model);
        document.querySelectorAll(`button[data-action="fav"][data-model-id="${model.id}"]`)
            .forEach(b => b.classList.toggle('fav', isFav));
        // Discover/library home shows a "Your favorites" teaser — patch
        // it in place too (or drop it when the last fav was removed).
        const favsHost = document.getElementById('mp-favs');
        if (favsHost) {
            const html = this.favoritesSectionHTML();
            if (html) favsHost.outerHTML = html; else favsHost.remove();
        }
        this.renderOverlays();
        if (this.view === 'favorites') this.render();
    }

    // ---------- downloads ----------

    async startDownload(model, quantName, includeMmproj = false) {
        const source = model.source === 'huggingface' ? 'hf' : 'catalog';
        const modelId = model.source === 'huggingface'
            ? model.repo_id
            : model.id.replace(/^catalog:/, '');
        try {
            const res = await marketplaceService.downloadModel({
                source, model_id: modelId, quant_name: quantName, include_mmproj: includeMmproj,
            });
            this.activeDownloads.set(res.download_id, { download_id: res.download_id, downloaded_bytes: 0, total_bytes: 0 });
            this.closeDetail();
            this.navigate('downloads');
        } catch (e) {
            notifications.error({
                title: t('Download failed'),
                description: String(e?.message || e),
            });
        }
    }

    async cancelDownload(id) {
        try { await marketplaceService.downloadCancel(id); } catch (e) { console.error(e); }
    }

    async setDownloadPaused(id, paused) {
        try { await marketplaceService.downloadSetPaused(id, paused); }
        catch (e) { console.error(e); }
    }

    // ---------- hugging face ----------

    onHfQueryInput(value) {
        this.hf.query = value;
        clearTimeout(this._hfDebounce);
        this._hfDebounce = setTimeout(() => this.runHfSearch(), 400);
    }

    toggleHfFilter(f) {
        if (this.hf.filters.has(f)) this.hf.filters.delete(f); else this.hf.filters.add(f);
        this.runHfSearch();
        // Chip active states live outside the patched results block.
        if (this.isOpen) this.render();
    }

    setHfSort(sort) { this.hf.sort = sort; this.runHfSearch(); }

    async runHfSearch() {
        const q = this.hf.query.trim();
        if (!q) {
            this.hf.results = null;
            if (this.isOpen && !this.patchHfResults()) this.render();
            return;
        }
        this.hf.loading = true; this.hf.error = null;
        if (this.isOpen && !this.patchHfResults()) this.render();
        try {
            this.hf.results = await marketplaceService.hfSearch(
                q, [...this.hf.filters], this.hf.sort, 30);
        } catch (e) {
            this.hf.error = e?.message || String(e);
            this.hf.results = [];
        } finally {
            this.hf.loading = false;
            if (this.isOpen && !this.patchHfResults()) this.render();
        }
    }

    async openHfRepo(repoId) {
        // Callers that already pushed a nav snapshot (fav-open) skip ours.
        this.navPush();
        this.hf.repoLoading = true; this.hf.repoError = null; this.hf.repo = null;
        this.hf.lastRepoId = repoId;
        this.render();
        try {
            const repo = await marketplaceService.hfRepo(repoId);
            // User may have navigated away while the fetch was in flight.
            if (this.hf.lastRepoId === repoId) this.hf.repo = repo;
        } catch (e) {
            if (this.hf.lastRepoId === repoId) this.hf.repoError = e?.message || String(e);
        } finally {
            this.hf.repoLoading = false;
            if (this.isOpen) this.render();
        }
    }

    closeHfRepo() { this.hf.repo = null; this.hf.repoError = null; this.hf.lastRepoId = null; this.render(); }

    async saveHfToken() {
        const input = document.getElementById('mp-hf-token-input');
        const token = input?.value?.trim();
        if (!token) return;
        try {
            await marketplaceService.hfTokenSet(token);
            this.hf.tokenConfigured = true;
            this.hf.showTokenForm = false;
            input.value = '';
            this.render();
        } catch (e) {
            notifications.error({ title: t('Invalid token'), description: String(e?.message || e) });
        }
    }

    async clearHfToken() {
        await marketplaceService.hfTokenSet(null);
        this.hf.tokenConfigured = false;
        this.render();
    }

    // ---------- compare ----------

    toggleCompare(model) {
        const idx = this.compareSet.findIndex(m => m.id === model.id);
        if (idx >= 0) this.compareSet.splice(idx, 1);
        else if (this.compareSet.length < 3) this.compareSet.push(model);
        this.compareOpen = this.compareSet.length >= 2;
        this.renderOverlays();
    }

    // ---------- render ----------

    // Run a DOM-mutating render while preserving the focused input's
    // focus and caret — full innerHTML swaps would otherwise steal
    // focus on every keystroke/search result refresh.
    _withFocusPreserved(fn) {
        const ae = document.activeElement;
        const focusId = ae && ae.id ? ae.id : null;
        const selStart = ae && typeof ae.selectionStart === 'number' ? ae.selectionStart : null;
        const selEnd = ae && typeof ae.selectionEnd === 'number' ? ae.selectionEnd : null;
        fn();
        if (focusId) {
            const el = document.getElementById(focusId);
            if (el && el !== document.activeElement) {
                el.focus();
                if (selStart != null) { try { el.setSelectionRange(selStart, selEnd); } catch {} }
            }
        }
    }

    async render() {
        const content = document.getElementById('marketplace-content');
        if (!content) return;
        // Preserve scroll when re-rendering the same view (detail
        // overlay open/close, filter changes) — the scroll container
        // is rebuilt with innerHTML and would jump back to top.
        const sig = `${this.view}|${this.categoryId}|${this.libraryPage}|${this.activeCategory}`;
        const sameView = sig === this._lastViewSig;
        // Extensions gets a calmer backdrop: the pixel scenery dims so it
        // reads as atmosphere, not competition for the listings.
        document.getElementById('marketplace-page')?.classList.toggle('ext-mode',
            this.view === 'discover' && this.libraryPage === 'plugins');
        const prevMain = document.getElementById('mp-main');
        const savedScroll = sameView && prevMain ? prevMain.scrollTop : 0;
        this._lastViewSig = sig;
        try {
            this._withFocusPreserved(() => {
                content.innerHTML = this.shellHTML();
                this.bindEvents(content);
            });
            this.resolveMediaImages(content);
            if (savedScroll) {
                requestAnimationFrame(() => {
                    const m = document.getElementById('mp-main');
                    if (m) m.scrollTop = savedScroll;
                });
            }
        } catch (e) {
            console.error('[Marketplace] render() crashed:', e);
            content.innerHTML = `<div class="mp-view"><div class="mp-error">Erreur d'affichage : ${esc(e?.message || e)}<br><small>${esc(e?.stack || '')}</small></div></div>`;
        }
    }

    refreshCurrentView() {
        if (!this.isOpen) return;
        // Don't re-render while the user is typing — progress events fire
        // ~1/s during downloads and would steal focus from search inputs.
        const ae = document.activeElement;
        if (ae && (ae.tagName === 'INPUT' || ae.tagName === 'TEXTAREA' || ae.tagName === 'SELECT')
            && content_contains(ae)) return;
        this.render();
    }

    // Progress ticks arrive several times per second — patch the download
    // row in place instead of rebuilding the whole view (which made the
    // progress bar flicker and restart its CSS transition every tick).
    // Progress payloads carry `current_file`, which alternates between the
    // model and its mmproj as parallel files download — using it directly
    // makes the displayed name flicker. The download record's file_label
    // (quant name) is stable for the whole download.
    _dlRecord(id) {
        return this.downloads.find(d => d.id === id);
    }

    onDownloadProgress(p) {
        this.activeDownloads.set(p.download_id, p);
        // Library pages show a compact strip — patch its percent in place.
        if (this.isOpen && this.view === 'discover') {
            const item = document.querySelector(`.mp-dl-strip-item[data-dl="${p.download_id}"]`);
            if (item) {
                const pctEl = item.querySelector('.mp-dl-strip-pct');
                if (pctEl) pctEl.textContent = p.total_bytes ? Math.round(100 * p.downloaded_bytes / p.total_bytes) + '%' : '…';
            }
            return;
        }
        // Progress is only visible on the downloads view — rendering on
        // every tick while the user browses another tab made the whole
        // page flicker for nothing.
        if (!this.isOpen || this.view !== 'downloads') return;
        const row = document.querySelector(`.mp-dl-row[data-dl-id="${p.download_id}"]`);
        if (row) {
            const pct = p.total_bytes ? Math.min(100, (p.downloaded_bytes / p.total_bytes) * 100) : 0;
            const bar = row.querySelector('.mp-dl-bar div');
            if (bar) bar.style.width = `${pct}%`;
            const meta = row.querySelector('.mp-dl-meta');
            if (meta) {
                const rec = this._dlRecord(p.download_id);
                const label = rec?.file_label || rec?.model_name || p.current_file || p.file_label || '';
                meta.textContent = `${label} · ${formatBytes(p.downloaded_bytes)} / ${formatBytes(p.total_bytes)} · ${formatSpeed(p.speed_bps)} · ${formatEta(p.eta_seconds)}`;
            }
            return;
        }
        this.refreshCurrentView();
    }


    // ---------- plugin kinds ----------

    PLUGIN_KINDS = [
        { id: 'tool', label: 'Tool', icon: 'wrench', desc: 'Internal Auralyne tool — a script (Python, Node, command…) exposed to the model as a native tool.' },
        { id: 'skill', label: 'Skill', icon: 'book', desc: 'SKILL.md capability + resources, injected into context when enabled.' },
        { id: 'pack', label: 'Pack', icon: 'package', desc: 'Local bundle (zip/folder): skills + tools + MCP connectors installed together.' },
        { id: 'mcp', label: 'MCP', icon: 'extension', desc: 'Model Context Protocol connector — local (stdio) or remote (HTTPS, SSE, API key).' },
    ];

    // Square brand logos for extension cards — real logos for known
    // connectors, gradient+icon for everything else.
    static PLUGIN_ART = {
        filesystem: logoFilesystem, github: logoGithub, 'arduino-esp32': logoArduino,
        postgres: logoPostgres, docker: logoDocker, youtube: logoYoutube, obsidian: logoObsidian,
        notion: logoNotion, discord: logoDiscord, huggingface: logoHuggingface,
        onedrive: logoOnedrive, outlook: logoOutlook, health: logoHealth,
        dropbox: logoDropbox, canva: logoCanva, 'database-sqlite': logoSqlite,
    };

    static PLUGIN_ICONS = {
        github: 'git', filesystem: 'folder', postgres: 'database', docker: 'package',
        youtube: 'video', obsidian: 'book', notion: 'book', discord: 'nodes',
        huggingface: 'globe', 'cloud-storage': 'folder',
        'smart-home': 'zap', onedrive: 'folder', 'creative-blender': 'layers',
        'arduino-esp32': 'zap', 'database-sqlite': 'database',
        'coding-expert': 'code', 'deep-research': 'globe', 'embedded-engineer': 'zap',
        'data-analyst': 'database', 'technical-writer': 'book', 'autonomous-planner': 'nodes',
        'security-auditor': 'alert', 'linux-admin': 'settings', 'database-architect': 'database',
        'ui-ux-designer': 'eye', 'electronics-expert': 'zap', 'math-tutor': 'book',
        'scientific-researcher': 'eye', 'seo-specialist': 'globe', 'project-manager': 'clock',
        'tech-support': 'wrench', outlook: 'globe', health: 'zap', dropbox: 'box',
    };

}

applyMixins(MarketplacePanel, [
    MpShellMethods,
    MpImportMethods,
    MpLibraryMethods,
    MpMediaMethods,
    MpPluginCardsMethods,
    MpPluginViewsMethods,
    MpPluginDetailMethods,
    MpPluginActionsMethods,
    MpExploreMethods,
    MpDetailMethods,
    MpEventsMethods,
]);


export const marketplacePanel = new MarketplacePanel();
