// MarketplacePanel — intelligent model marketplace.
// Multi-view shell: Découvrir / Explorer / Catégories / Hugging Face /
// Mes modèles / Téléchargements / Favoris + model detail + comparator.
// All domain logic lives in Rust (marketplace module) and
// MarketplaceService; this file is presentation + orchestration only.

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

function content_contains(el) {
    const c = document.getElementById('marketplace-content');
    return c ? c.contains(el) : false;
}

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
// Raw backend/exception text -> actionable message (+ hint when known).
const errText = (e) => {
    const d = describeError(e);
    return d.hint ? `${d.description} — ${d.hint}` : d.description;
};

// Search tolerant to spacing/punctuation: "qwen 4" must match
// "Qwen4-35B-A3B". Normalizes both haystack and query by stripping
// everything but letters/digits, then substring-matches.
const mpNorm = (s) => String(s ?? '').toLowerCase().replace(/[^a-z0-9]+/g, '');
// Loopback MCP endpoints (Figma desktop Dev Mode, local bridges) are
// plain local HTTP services — OAuth discovery does not apply to them.
const isLoopbackMcpUrl = (u) => {
    try {
        const h = new URL(String(u || '')).hostname.toLowerCase();
        return h === 'localhost' || h.endsWith('.localhost') || h === '::1' || h.startsWith('127.');
    } catch { return false; }
};
const mpMatch = (fields, q) => {
    const nq = mpNorm(q);
    if (!nq) return true;
    const raw = String(q).toLowerCase();
    return fields.some(f => {
        const s = String(f ?? '');
        return s.toLowerCase().includes(raw) || mpNorm(s).includes(nq);
    });
};

// Inline SVG icon set (stroke style, 24x24 viewBox).
const ICONS = {
    sparkles: '<path d="M12 4l1.7 4.6 4.6 1.7-4.6 1.7L12 16.6l-1.7-4.6-4.6-1.7 4.6-1.7z"/><path d="M18.5 15.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>',
    grid: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3c2.8 3.2 2.8 14.8 0 18"/><path d="M12 3c-2.8 3.2-2.8 14.8 0 18"/>',
    box: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5"/><path d="M12 12v9"/>',
    download: '<path d="M12 4v10m0 0l-4-4m4 4l4-4"/><path d="M5 15v3a1.5 1.5 0 001.5 1.5h11A1.5 1.5 0 0019 18v-3"/>',
    star: '<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z"/>',
    code: '<path d="M8.5 7L4 12l4.5 5"/><path d="M15.5 7L20 12l-4.5 5"/>',
    nodes: '<circle cx="6" cy="6" r="2.4"/><circle cx="18" cy="8" r="2.4"/><circle cx="12" cy="18" r="2.4"/><path d="M8 7.2l7.5.6M7 8l3.5 7.5M16.8 10l-3.2 6"/>',
    eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>',
    layers: '<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/><path d="M3 17.5l9 5 9-5" opacity="0.5"/>',
    image: '<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="M4 17l5-4 4 3 3-2.5 4 3.5"/>',
    video: '<rect x="3" y="6" width="13" height="12" rx="2"/><path d="M16 10.5l5-3v9l-5-3"/>',
    audio: '<path d="M4 10v4"/><path d="M8 7v10"/><path d="M12 4v16"/><path d="M16 8v8"/><path d="M20 11v2"/>',
    link: '<path d="M10 14a4 4 0 006 0l3-3a4 4 0 00-6-6l-1.5 1.5"/><path d="M14 10a4 4 0 00-6 0l-3 3a4 4 0 006 6l1.5-1.5"/>',
    zap: '<path d="M13 3L5 13.5h5L11 21l8-10.5h-5z"/>',
    share: '<circle cx="6" cy="6" r="2.4"/><circle cx="18" cy="8" r="2.4"/><circle cx="12" cy="18" r="2.4"/><path d="M8 7l8 .5M7 8.5l4 7.5M16.5 10.5l-3.5 5.5"/>',
    unlock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 017-2.2"/>',
    plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
    extension: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/><path d="M13 7.5h4.5a2 2 0 012 2V13"/><path d="M7.5 13v4.5a2 2 0 002 2H13"/>',
    folder: '<path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/>',
    git: '<circle cx="6" cy="6" r="2.4"/><circle cx="6" cy="18" r="2.4"/><circle cx="18" cy="8" r="2.4"/><path d="M6 8.5v7"/><path d="M18 10.5c0 4-5.5 3-9 5"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
    database: '<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
    alert: '<path d="M12 4l9.5 16h-19z"/><path d="M12 10v4"/><path d="M12 17.5v.5"/>',
    check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    x: '<path d="M6 6l12 12"/><path d="M18 6L6 18"/>',
    settings: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
    swap: '<path d="M7 4L3 8l4 4"/><path d="M3 8h18"/><path d="M17 20l4-4-4-4"/><path d="M21 16H3"/>',
    arrowRight: '<path d="M5 12h14"/><path d="M13 6l6 6-6 6"/>',
    arrowUpRight: '<path d="M7 17L17 7"/><path d="M9 7h8v8"/>',
    wrench: '<path d="M14.5 6.5a4 4 0 00-5.6 5L4 16.4V20h3.6l4.9-4.9a4 4 0 005-5.6l-2.8 2.8-2.4-.6-.6-2.4z"/>',
    book: '<path d="M5 4h11a3 3 0 013 3v13H8a3 3 0 01-3-3z"/><path d="M5 17a3 3 0 013-3h11"/>',
    package: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5"/><path d="M12 12v9"/>',
    dot: '<circle cx="12" cy="12" r="4" fill="currentColor" stroke="none"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="M10.5 12.5L20 3"/><path d="M16 7l3 3"/><path d="M13.5 9.5l2.5 2.5"/>',
};

const icon = (name, cls = '') =>
    `<svg class="mp-ico ${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ICONS.dot}</svg>`;

const NAV_ICONS = {
    discover: 'sparkles', explore: 'search', categories: 'grid',
    huggingface: 'globe', 'my-models': 'box', downloads: 'download', favorites: 'star',
};

// Library categories (Add Model / home grid). Predicates run over catalog models.
const libTags = (m) => (m.categories || []).concat(m.tags || []).map(t => String(t).toLowerCase());
const libHas = (m, ...ks) => libTags(m).some(t => ks.some(k => t.includes(k)));
const libModalities = (m) => (m.extra?.modalities || []).map(x => String(x).toLowerCase());
const libMinQuantBytes = (m) => (m.quantizations || []).reduce((mn, q) => Math.min(mn, q.total_bytes || Infinity), Infinity);

const LIBRARY_CATEGORIES = [
    { id: 'coding',      label: 'Coding',            icon: 'code', desc: 'Models specialized in programming',
      pred: m => libHas(m, 'coding', 'code') },
    { id: 'general',     label: 'General Purpose',   icon: 'sparkles', desc: 'All-purpose assistants',
      pred: m => libHas(m, 'generalist', 'general', 'chat', 'assistant') },
    { id: 'reasoning',   label: 'Reasoning',         icon: 'nodes', desc: 'Reasoning and logic',
      pred: m => libHas(m, 'reasoning', 'reason', 'think') },
    { id: 'vision',      label: 'Vision',            icon: 'eye', desc: 'Image understanding',
      pred: m => !!m.vision || libHas(m, 'vision') },
    { id: 'multimodal',  label: 'Multimodal',        icon: 'layers', desc: 'Text, image and audio',
      pred: m => libHas(m, 'multimodal', 'omni') || libModalities(m).includes('audio') },
    { id: 'image-gen',   label: 'Image Generation',  icon: 'image', desc: 'Image generation',
      pred: m => libHas(m, 'image', 'diffusion', 'flux', 'sdxl', 'stable-diffusion', 'dall') },
    { id: 'video-gen',   label: 'Video Generation',  icon: 'video', desc: 'Video generation',
      pred: m => libHas(m, 'video') },
    { id: 'audio',       label: 'Audio',             icon: 'audio', desc: 'Audio transcription and generation',
      pred: m => libHas(m, 'audio', 'tts', 'stt', 'speech', 'whisper', 'transcri') },
    { id: 'embedding',   label: 'Embedding',         icon: 'link', desc: 'Vector representations',
      pred: m => libHas(m, 'embed') },
    { id: 'small',       label: 'Small Models',      icon: 'zap', desc: 'Lightweight, fast models',
      pred: m => libHas(m, 'lightweight', 'small', 'edge') || libMinQuantBytes(m) < 4e9 },
    { id: 'moe',         label: 'MoE Models',        icon: 'share', desc: 'Mixture of Experts architectures',
      pred: m => !!m.extra?.is_moe || /moe/i.test(m.architecture || '') || libHas(m, 'moe') },
    { id: 'uncensored',  label: 'Uncensored',        icon: 'unlock', desc: 'Models with fewer restrictions',
      pred: m => libHas(m, 'uncensored', 'abliterated', 'unrestrict', 'dolphin') },
];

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

        // Library (Découvrir) page state
        this.libraryPage = 'home';    // 'home' | 'add' | 'plugins' | 'cat'
        this.activeCategory = null;
        this.catState = { q: '', size: 'any', arch: 'all', quant: 'all', sort: 'relevance' };
        this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '' };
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

        // Legacy events — kept so the old download path still updates UI.
        listen('model_download_completed', () => {
            this.loadInstalledModels().then(() => this.refreshCurrentView());
        });

        // Native file drop (Tauri) — paths of dropped files.
        listen('tauri://file-drop', (e) => {
            const p = e.payload;
            const paths = Array.isArray(p) ? p : (p?.paths || []);
            const gguf = paths.find(x => /\.gguf$/i.test(x));
            if (gguf && this.libraryPage === 'add') this.probeGguf(gguf);
        });

        // MCP OAuth progress — the flow blocks up to 5 min while the user
        // authorizes in the browser; reflect live stages on the card.
        listen('mcp:auth', (e) => {
            const { connector, stage } = e.payload || {};
            if (!connector) return;
            const card = document.querySelector(
                `.mp-ext-card[data-ext-id="${CSS.escape(connector)}"]`);
            if (!card) return;
            const tag = card.querySelector('.mp-ext-tags .mp-ext-status');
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
        this.loadInstalledModels().catch(() => {});
        this.loadFavorites();
        this.loadDownloads();
        this.loadViewData('discover');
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
        } catch (e) {
            console.error('[Marketplace] open() crashed:', e);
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

    async openDetail(model) {
        this.detail = { model, loading: true, error: null, tab: 'presentation' };
        await this.render();
        try {
            // Re-fetch full detail (catalog entry may lack HF file list)
            const full = await marketplaceService.modelDetail(model.id);
            this.detail = { model: full, loading: false, error: null, tab: this.detail?.tab || 'presentation' };
        } catch (e) {
            this.detail = { model, loading: false, error: e?.message || String(e), tab: 'presentation' };
        }
        if (this.isOpen) this.render();
    }

    closeDetail() { this.detail = null; this.render(); }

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
        const before = this.favorites.length;
        this.favorites = await marketplaceService.toggleFavorite(this.favorites, model, quant);
        if (this.favorites.length === before) {
            // removed
        }
        this.render();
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
        this.render();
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
        ${this.detailHTML()}
        ${this.compareHTML()}`;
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
                    <span class="mp-card-publisher">${esc(model.publisher || SOURCE_LABELS[model.source] || model.source)}</span>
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
        return `<section class="mp-dsec">
            <div class="mp-dsec-head">
                <h3 class="mp-dsec-title">${t('Your favorites')}</h3>
                <button class="mp-link-btn" data-action="nav" data-view="favorites">Voir tout ${icon('arrowRight')}</button>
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
                <button class="mp-link-btn" data-action="nav" data-view="downloads">Voir tout ${icon('arrowRight')}</button></div>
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
                    <span>${t('Drag & drop your GGUF file here or click to browse your files.')}</span>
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
        return `<div class="mp-overlay" data-action="gguf-cancel-overlay">
            <div class="mp-import-card">
                <h3>${isMmproj ? t('Import mmproj') : t('Import model')}</h3>
                <div class="mp-import-rows">
                    ${rows.map(([k, v]) => `<div class="mp-import-row"><span>${esc(k)}</span><b>${esc(v)}</b></div>`).join('')}
                </div>
                ${!i.llama_supported && !isMmproj ? `<div class="mp-import-warn">${icon('alert')} ${t("Architecture '{arch}' may not be supported by llama.cpp.", { arch: esc(i.architecture || '?') })}</div>` : ''}
                ${targetHtml}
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

    async probeGguf(path) {
        if (!path) return;
        this.importState = { status: 'probing', path, info: null, error: null, importing: false, customName: '', progress: null, targetModel: '' };
        if (this.isOpen) this.render();
        try {
            const info = await marketplaceService.ggufProbe(path);
            if (info.ok) {
                const stem = (info.name || info.file_name || 'model').replace(/\.gguf$/i, '');
                this.importState = { status: 'ready', path, info, error: null, importing: false, customName: stem, progress: null, targetModel: '' };
            } else {
                this.importState = { status: 'idle', path: '', info: null, error: info.error || 'Fichier GGUF invalide', importing: false, customName: '' };
            }
        } catch (e) {
            this.importState = { status: 'idle', path: '', info: null, error: e?.message || String(e), importing: false, customName: '' };
        }
        if (this.isOpen) this.render();
    }

    async browseGguf() {
        try {
            const path = await window.__TAURI__.dialog.open({
                filters: [{ name: 'GGUF', extensions: ['gguf'] }],
                multiple: false, directory: false,
            });
            if (path) this.probeGguf(path);
        } catch (e) { console.error('gguf browse:', e); }
    }

    async confirmImport() {
        const st = this.importState;
        if (!st.info || st.importing) return;
        st.importing = true; st.error = null; st.progress = null;
        this.render();
        try {
            let res;
            if (st.info.is_mmproj) {
                const target = st.targetModel;
                if (!target) throw new Error(t('Choose the target model for this mmproj.'));
                res = await marketplaceService.mmprojImport(st.path, target);
            } else {
                const nameInput = document.getElementById('mp-import-name');
                const customName = nameInput?.value?.trim() || null;
                res = await marketplaceService.ggufImport(st.path, customName);
            }
            this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '' };
            await this.loadInstalledModels();
            if (this.isOpen) {
                // Brief confirmation then back to home.
                this.render();
                setTimeout(() => { this.libraryPage = 'home'; this.render(); }, 400);
            }
            console.log('GGUF imported:', res.file_name);
        } catch (e) {
            st.importing = false;
            st.error = e?.message || String(e);
            if (this.isOpen) this.render();
        }
    }

    cancelImport() {
        this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '' };
        this.render();
    }

    // Deep-link used by the sidebar "Skills"/extensions entries: open the
    // marketplace straight on the extensions browse view.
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
                    ${opt('any', 'Toutes tailles', cs.size)}${opt('small', '< 8B', cs.size)}${opt('medium', '8–20B', cs.size)}${opt('large', '> 20B', cs.size)}
                </select>
                <select class="mp-select" data-cat-filter="arch">
                    ${opt('all', 'Toutes archs', cs.arch)}${archs.map(a => opt(a, a, cs.arch)).join('')}
                </select>
                <select class="mp-select" data-cat-filter="quant">
                    ${opt('all', 'Toutes quants', cs.quant)}${quants.map(q2 => opt(q2, q2, cs.quant)).join('')}
                </select>
                <select class="mp-select" data-cat-filter="sort">
                    ${opt('relevance', 'Tri : pertinence', cs.sort)}${opt('popular', 'Popularité', cs.sort)}${opt('recent', 'Date de publication', cs.sort)}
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
                        <button class="mp-btn mp-btn-ghost" data-action="open-installed" data-file="${esc(fn_)}">Ouvrir ${icon('arrowRight')}</button>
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
        if (!jobs.length) return;
        p.loading = true; p.error = null;
        await Promise.all(jobs);
        p.loading = false;
        if (this.isOpen) this.render();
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
        'cloud-storage': logoGdrive, 'smart-home': logoSmartHome, 'creative-blender': logoBlender,
        postgres: logoPostgres, docker: logoDocker, youtube: logoYoutube, obsidian: logoObsidian,
        notion: logoNotion, discord: logoDiscord, calendar: logoCalendar, huggingface: logoHuggingface,
        onedrive: logoOnedrive, gmail: logoGmail, outlook: logoOutlook, health: logoHealth,
        dropbox: logoDropbox, canva: logoCanva, 'database-sqlite': logoSqlite, gdrive: logoGdrive,
    };

    static PLUGIN_ICONS = {
        github: 'git', filesystem: 'folder', postgres: 'database', docker: 'package',
        youtube: 'video', obsidian: 'book', notion: 'book', discord: 'nodes',
        calendar: 'clock', huggingface: 'globe', 'cloud-storage': 'folder',
        'smart-home': 'zap', onedrive: 'folder', 'creative-blender': 'layers',
        'arduino-esp32': 'zap', 'database-sqlite': 'database',
        'coding-expert': 'code', 'deep-research': 'globe', 'embedded-engineer': 'zap',
        'data-analyst': 'database', 'technical-writer': 'book', 'autonomous-planner': 'nodes',
        'security-auditor': 'alert', 'linux-admin': 'settings', 'database-architect': 'database',
        'ui-ux-designer': 'eye', 'electronics-expert': 'zap', 'math-tutor': 'book',
        'scientific-researcher': 'eye', 'seo-specialist': 'globe', 'project-manager': 'clock',
        'tech-support': 'wrench', outlook: 'globe', health: 'zap', dropbox: 'box',
    };

    // Catalog media shipped by the models-* release: <img data-media>
    // placeholders are resolved lazily to data:/https URLs after each
    // render (backend caches fetched files on disk).
    mediaImgHTML(reference, cls = 'mp-card-logo') {
        if (!reference) return '';
        const safe = String(reference).replace(/"/g, '&quot;');
        return `<img class="${cls}" data-media="${safe}" alt="" loading="lazy" draggable="false">`;
    }

    resolveMediaImages(root) {
        const imgs = root.querySelectorAll('img[data-media]');
        for (const img of imgs) {
            const ref = img.dataset.media;
            if (!ref || img.dataset.resolving) continue;
            img.dataset.resolving = '1';
            marketplaceService.mediaUrl(ref).then(url => {
                if (url) img.src = url;
                else this.swapExtArtFallback(img);
            });
        }
        // Skills-catalog artwork (skills release media/ files).
        const skImgs = root.querySelectorAll('img[data-skills-media]');
        for (const img of skImgs) {
            const ref = img.dataset.skillsMedia;
            if (!ref || img.dataset.resolving) continue;
            img.dataset.resolving = '1';
            tauriClient.skillsCatalogMedia(ref).then(url => {
                if (url) img.src = url;
                else this.swapExtArtFallback(img);
            }).catch(() => this.swapExtArtFallback(img));
        }
    }

    // Remote category i18n: categories.json may carry per-language
    // label/description overrides — pick the UI language, fallback EN/base.
    catText(c, field) {
        const map = c?.[`${field}_i18n`];
        const v = map?.[getLang()] || map?.en;
        return v || c?.[field] || '';
    }

    // Library-grid overrides shipped by categories.json (`grid` field).
    catGridOverride() {
        if (this._catGrid) return this._catGrid;
        const map = new Map();
        for (const c of this.categories || []) {
            if (c?.grid) map.set(c.grid, c);
        }
        this._catGrid = map;
        return map;
    }

    // Fallback artwork when a catalog logo URL fails (dead CDN slug,
    // offline): bundled PLUGIN_ART asset first, deterministic
    // gradient+icon last.
    pluginArtFallbackHTML(entry) {
        const id = entry.id || '';
        const img = MarketplacePanel.PLUGIN_ART[id];
        const kind = entry.kind || 'tool';
        const ic = MarketplacePanel.PLUGIN_ICONS[id] || this.PLUGIN_KINDS.find(k => k.id === kind)?.icon || 'package';
        if (img) return `<div class="mp-ext-logo"><img src="${img}" alt="" loading="lazy" draggable="false" data-art-fallback="1"></div>`;
        let h = 0; for (const ch of id) h = (h * 31 + ch.charCodeAt(0)) % 360;
        return `<div class="mp-ext-art" style="background:linear-gradient(135deg,hsl(${h} 55% 22%),hsl(${(h + 45) % 360} 60% 12%))">${icon(ic, 'mp-ext-art-icon')}</div>`;
    }

    findExtEntry(id) {
        const p = this.plugins;
        return this.mergedCatalog().find(c => c.id === id)
            || this.installedOnlyEntries().find(c => c.id === id)
            || null;
    }

    // Swap a broken card image for the bundled/gradient fallback.
    // Called from the delegated error listener and media resolution.
    swapExtArtFallback(img) {
        if (img.dataset?.artFallback) { img.style.display = 'none'; return; }
        const card = img.closest('.mp-ext-card');
        if (!card) { img.style.display = 'none'; return; }
        const entry = this.findExtEntry(card.dataset.extId);
        const box = img.closest('.mp-ext-logo') || img.closest('.mp-ext-art');
        if (!entry || !box) { img.style.display = 'none'; return; }
        box.outerHTML = this.pluginArtFallbackHTML(entry);
    }

    pluginArtHTML(entry) {
        const id = entry.id || '';
        // Catalog-provided artwork (official MCP channel) wins over the
        // bundled icon set and the deterministic gradient fallback.
        if (entry.logo) {
            const safe = String(entry.logo).replace(/"/g, '&quot;');
            if (entry.logo.startsWith('http')) {
                return `<div class="mp-ext-logo"><img src="${safe}" alt="" loading="lazy" draggable="false"></div>`;
            }
            // Skills-catalog media lives in the skills release — resolved
            // through skills_catalog_media, not the models catalog media.
            if (entry._skillsCatalog) {
                return `<div class="mp-ext-logo"><img class="mp-skills-media" data-skills-media="${safe}" alt="" loading="lazy" draggable="false"></div>`;
            }
            return `<div class="mp-ext-logo"><img data-media="${safe}" alt="" loading="lazy" draggable="false"></div>`;
        }
        return this.pluginArtFallbackHTML(entry);
    }

    // Rough context cost of an extension's tools (~140 tokens/schema).
    // Catalog entries carry an `est_tokens` estimate; running connectors
    // report their real tool count via mcp_connectors_status.
    extTokenEstimate(e) {
        if (e.kind === 'mcp') {
            const st = this.plugins.status?.[e.id];
            const n = st?.tools?.length;
            if (n) return n * 140;
        }
        return e.est_tokens || 0;
    }

    fmtTokens(n) {
        if (!n) return '';
        return n >= 1000 ? `${(n / 1000).toFixed(n % 1000 ? 1 : 0)}k` : String(n);
    }

    // Left foot cell: token cost when not installed, enable switch when
    // installed (disabled connectors cost zero inference tokens).
    extFootLeft(e, inst) {
        if (!inst) {
            const est = this.extTokenEstimate(e);
            return est
                ? `<span class="mp-ext-tokens" title="${t('Estimated cost of tools injected into context on every message')}">≈ +${this.fmtTokens(est)} ${t('tokens')}</span>`
                : '<span class="mp-ext-tokens">&nbsp;</span>';
        }
        const kind = e.kind;
        if (kind === 'mcp') {
            const enabled = inst.enabled !== false;
            return `<button class="mp-switch ${enabled ? 'on' : ''}" data-action="plugin-enable" data-id="${esc(e.id)}" data-enabled="${enabled ? '0' : '1'}" title="${enabled ? t('Disable (saves tokens)') : t('Enable')}"></button>`;
        }
        if (kind === 'tool') {
            return `<button class="mp-switch ${inst.enabled ? 'on' : ''}" data-action="tool-enable" data-id="${esc(e.id)}" data-enabled="${inst.enabled ? '0' : '1'}" title="${inst.enabled ? t('Disable') : t('Enable')}"></button>`;
        }
        if (kind === 'skill' && inst.kind !== 'core') {
            return `<button class="mp-switch ${inst.enabled ? 'on' : ''}" data-action="skill-enable" data-id="${esc(e.id)}" data-enabled="${inst.enabled ? '0' : '1'}" title="${inst.enabled ? t('Disable') : t('Enable')}"></button>`;
        }
        return '<span class="mp-ext-tokens">&nbsp;</span>';
    }

    // Right foot cell: contextual actions per kind/state.
    extFootRight(e, inst) {
        const p = this.plugins;
        if (!inst) {
            return `<button class="mp-btn mp-btn-primary" data-action="catalog-install" data-id="${esc(e.id)}" ${p.busy ? 'disabled' : ''}>${t('Install')}</button>`;
        }
        const kind = e.kind;
        if (kind === 'mcp') {
            const st = p.status?.[e.id];
            const cfg = inst.config || e.connector?.config || {};
            const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
                || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
            // Remote connectors get the browser OAuth flow; stdio
            // autoauth servers (gmail, gdrive, calendar…) authenticate
            // themselves — the button enables them and tells the user
            // the browser will open on first tool use.
            // needs_auth wins over 'running': remote connectors can list
            // tools anonymously, so a live session does NOT mean the
            // user authorized — they still need the Connect/OAuth button.
            const showConnect = inst.enabled !== false && !hasExplicitAuth && (st?.needs_auth || st?.state !== 'running');
            return `<div class="mp-ext-actions">
                ${showConnect ? `<button class="mp-btn mp-btn-primary" data-action="ext-connect" data-id="${esc(e.id)}">${t('Connect')}</button>` : ''}
                <button class="mp-btn mp-btn-ghost mp-ext-uninstall" data-action="plugin-remove" data-id="${esc(e.id)}">${t('Uninstall')}</button>
            </div>`;
        }
        if (kind === 'skill' && inst.kind === 'core') {
            return `<div class="mp-ext-actions"><span class="mp-ext-status on">${t('Built-in')}</span></div>`;
        }
        return `<div class="mp-ext-actions">
            <button class="mp-btn mp-btn-ghost mp-ext-uninstall" data-action="${kind === 'pack' ? 'pack-delete' : kind === 'tool' ? 'tool-delete' : 'skill-delete'}" data-id="${esc(e.id)}">${t('Uninstall')}</button>
        </div>`;
    }

    // Connection status chip shown in the card's tag row (keeps the foot
    // on a single line — status + buttons used to wrap and shift cards).
    extStatusTag(e, inst) {
        if (e.kind !== 'mcp' || !inst) return '';
        const st = this.plugins.status?.[e.id];
        if (inst.enabled === false) return `<span class="mp-ext-status off">${t('Disabled')}</span>`;
        // A running session is not proof of auth: remote connectors can
        // list tools anonymously. needs_auth wins over every state —
        // the connector cannot actually serve calls until authorized.
        if (st?.needs_auth) return `<span class="mp-ext-status warn">${t('Authorization required')}</span>`;
        if (!st || st.state === 'stopped') return `<span class="mp-ext-status off">${t('Stopped')}</span>`;
        if (st.state === 'running') return `<span class="mp-ext-status on">${t('Connected')}${st.tools?.length ? ` · ${st.tools.length} ${t('tools')}` : ''}</span>`;
        if (st.state === 'auth_required') return `<span class="mp-ext-status warn">${t('Authorization required')}</span>`;
        return `<span class="mp-ext-status err">${t('Failed')}</span>`;
    }

    pluginCardHTML(e) {
        const kindLabel = t({ tool: 'Tool', skill: 'Skill', pack: 'Pack', mcp: 'MCP' }[e.kind] || e.kind);
        const ver = e.version ? `v${esc(e.version)}` : '';
        // Resolve the installed record (catalog flag may lag the lists).
        const p = this.plugins;
        const inst = e.kind === 'mcp' ? (p.connectors || []).find(c => c.id === e.id)
            : e.kind === 'skill' ? (p.skills || []).find(s => s.id === e.id)
            : e.kind === 'tool' ? (p.tools || []).find(t => t.id === e.id)
            : e.kind === 'pack' ? (p.packs || []).find(x => x.id === e.id)
            : null;
        const installed = !!(e.installed || inst);
        const instObj = installed ? (inst || { enabled: true }) : null;
        return `<div class="mp-ext-card" data-ext-id="${esc(e.id)}">
            ${this.pluginArtHTML(e)}
            <div class="mp-ext-body">
                <div class="mp-ext-tags"><span class="mp-ext-kind k-${esc(e.kind)}">${kindLabel}</span>${ver ? `<span class="mp-ext-ver">${ver}</span>` : ''}${this.extStatusTag(e, instObj)}</div>
                <b class="mp-ext-name">${esc(e.name)}</b>
                <p class="mp-ext-desc">${esc(e.description || '')}</p>
                <div class="mp-ext-foot">
                    ${this.extFootLeft(e, instObj)}
                    ${this.extFootRight(e, instObj)}
                </div>
            </div>
        </div>`;
    }

    // Plugins catalog (local/remote/official MCP channel) + the GitHub
    // skills release merged as kind:'skill' entries. `_skillsCatalog`
    // marks entries that must install through skills_catalog_install
    // (bundle zips), not plugins_catalog_install.
    mergedCatalog() {
        const p = this.plugins;
        const base = p.catalog || [];
        const seen = new Set(base.map(c => c.id));
        const skills = (p.skillsCatalog || [])
            .filter(s => s.id && !seen.has(s.id))
            .map(s => ({
                id: s.id,
                name: s.name || s.id,
                kind: 'skill',
                version: s.version || '',
                description: s.description || '',
                author: s.author || '',
                installed: !!s.installed,
                installed_version: s.installed_version || '',
                update_available: !!s.update_available,
                depends_on: [],
                origin: 'skills-catalog',
                source_label: s.source?.asset || '',
                logo: s.logo || null,
                website: null,
                est_tokens: 0,
                _skillsCatalog: true,
            }));
        return [...base, ...skills];
    }

    // Installed items that are not in the catalog still get a card.
    installedOnlyEntries() {
        const p = this.plugins;
        const catIds = new Set(this.mergedCatalog().map(c => c.id));
        const out = [];
        for (const s of p.skills || []) {
            // Core skills are NOT in the remote catalog (it only ships
            // MCPs) — skipping them here would hide every installed
            // skill. They render as "Built-in" cards instead.
            if (catIds.has(s.id)) continue;
            out.push({ id: s.id, name: s.name || s.id, kind: 'skill', version: s.version || '', description: s.description || '', installed: true });
        }
        for (const c of p.connectors || []) {
            if (catIds.has(c.id)) continue;
            out.push({ id: c.id, name: c.name || c.id, kind: 'mcp', version: '', description: c.description || '', installed: true,
                logo: c.config?.logo, website: c.config?.website });
        }
        for (const t of p.tools || []) {
            if (catIds.has(t.id)) continue;
            out.push({ id: t.id, name: t.name || t.id, kind: 'tool', version: t.version || '', description: t.description || '', installed: true });
        }
        for (const pk of p.packs || []) {
            if (catIds.has(pk.id)) continue;
            out.push({ id: pk.id, name: pk.name || pk.id, kind: 'pack', version: pk.version || '', description: pk.description || '', installed: true });
        }
        return out;
    }

    pluginBrowseHTML() {
        const p = this.plugins;
        const q = (p.query || '').toLowerCase();
        const f = p.filter || 'all';
        const catalog = this.mergedCatalog();
        const installedOnly = this.installedOnlyEntries();
        let entries = f === 'installed'
            ? installedOnly
            : [...catalog, ...installedOnly].filter(e => f === 'all' || e.kind === f);
        if (q) entries = entries.filter(e =>
            (e.name || '').toLowerCase().includes(q) || (e.description || '').toLowerCase().includes(q) || (e.id || '').toLowerCase().includes(q));
        const chips = [['all', 'All'], ['skill', 'Skills'], ['mcp', 'MCP connectors'], ['pack', 'Packs'], ['tool', 'Tools'], ['installed', 'Installed']]
            .map(([id, label]) => `<button class="mp-ext-chip ${f === id ? 'on' : ''}" data-action="ext-kind" data-kind="${id}">${label}</button>`).join('');
        const cards = entries.map(e => this.pluginCardHTML(e)).join('');
        const previews = ['tool', 'skill', 'pack'].map(k => this.pluginPreviewHTML(k)).join('');
        return `<div class="mp-plugins mp-ext">
            <div class="mp-ext-head">
                <div>
                    <h2 class="mp-ext-title">${t('Extensions')}</h2>
                    <p class="mp-view-sub mp-tight">${t('Skills, MCP connectors, tools and packs — everything installs and is managed here. Disabled connectors consume no tokens.')}</p>
                </div>
                <button class="mp-btn mp-btn-ghost" data-action="catalog-reload" title="Actualiser le catalogue">⟳</button>
            </div>
            <div class="mp-ext-toolbar">
                <div class="mp-ext-search">${icon('search')}<input id="mp-ext-search" type="text" placeholder="${t('Search an extension…')}" value="${esc(p.query || '')}"></div>
                <div class="mp-ext-chips">${chips}</div>
            </div>
            <div class="mp-ext-actions-row">
                <button class="mp-btn mp-btn-ghost" data-action="tool-import-file">+ Outil</button>
                <button class="mp-btn mp-btn-ghost" data-action="skill-import-file">+ Skill</button>
                <button class="mp-btn mp-btn-ghost" data-action="pack-import-file">+ Pack</button>
            </div>
            ${previews}
            ${p.catalog === null && !p.skills ? '<div class="mp-skeleton-block"></div>' : ''}
            ${p.error ? `<div class="mp-error">${esc(errText(p.error))} <button class="mp-btn" data-action="plugin-retry">${t('Retry')}</button></div>` : ''}
            ${entries.length ? `<div class="mp-ext-grid">${cards}</div>`
                : `<div class="mp-empty">${q ? t('No results for “{q}”', { q: esc(p.query) }) : t('No extension in this category.')}</div>`}
            <p class="mp-plugin-note" style="margin-top:14px">${t('The catalog reads')} <code>data/plugins/catalog.json</code>. ${t('A disabled MCP connector exposes no tools to the model — its tokens are no longer injected into the context.')}</p>
        </div>`;
    }

    pluginsHTML() {
        // Single management surface: everything lives on the extensions
        // grid — no per-kind drill-down panels.
        return this.pluginBrowseHTML();
    }

    // ----- tools -----

    async loadPluginTools(silent) {
        if (this.plugins.tools) return;
        try { this.plugins.tools = await tauriClient.pluginsToolsList(); }
        catch (e) { this.plugins.tools = []; notifications.error({ title: t('Tools'), description: String(e?.message || e) }); }
        if (this.isOpen && !silent) this.render();
    }


    // ----- skills -----

    async loadPluginSkills(silent) {
        if (this.plugins.skills) return;
        try { this.plugins.skills = await tauriClient.skillsList(); }
        catch (e) { this.plugins.skills = []; notifications.error({ title: t('Skills'), description: String(e?.message || e) }); }
        if (this.isOpen && !silent) this.render();
    }


    // ----- packs -----

    async loadPluginPacks() {
        if (this.plugins.packs) return;
        try { this.plugins.packs = await tauriClient.pluginsPackList(); }
        catch (e) { this.plugins.packs = []; notifications.error({ title: t('Packs'), description: String(e?.message || e) }); }
        if (this.isOpen) this.render();
    }


    // ----- shared import preview -----

    pluginPreviewHTML(kind) {
        const pv = this.plugins.preview;
        if (!pv || pv.kind !== kind) return '';
        const d = pv.data || {};
        let lines = '';
        if (kind === 'tool') {
            lines = (d.candidates || []).map(c => `
                <div class="mp-plugin-row">
                    <span class="mp-plugin-icon">${icon('wrench')}</span>
                    <div class="mp-plugin-info">
                        <div class="mp-plugin-name"><b>${esc(c.name || c.id)}</b> <code class="mp-plugin-config">${esc(c.id)}</code></div>
                        <p>${esc(c.description || '')}</p>
                        ${c.command ? `<code class="mp-plugin-config">${esc(c.command.slice(0, 110))}</code>` : ''}
                        ${(c.warnings || []).map(w => `<p class="mp-plugin-note">⚠ ${esc(w)}</p>`).join('')}
                        ${(c.errors || []).map(er => `<p class="mp-plugin-note" style="color:var(--danger,#e55)">✕ ${esc(er)}</p>`).join('')}
                    </div>
                </div>`).join('');
        } else if (kind === 'pack') {
            lines = `<div class="mp-plugin-info" style="padding:8px 0">
                <p><b>${esc(d.name || '')}</b> ${d.version ? `<span class="mp-chip">v${esc(d.version)}</span>` : ''}</p>
                <p>${esc(d.description || '')}</p>
                <p class="mp-plugin-note">${(d.skills || []).length} skills (${(d.skills || []).map(esc).join(', ') || '—'})<br>
                ${(d.tools || []).length} outils (${(d.tools || []).map(esc).join(', ') || '—'})<br>
                ${(d.mcp || []).length} connecteurs MCP (${(d.mcp || []).map(esc).join(', ') || '—'})</p>
                ${(d.warnings || []).map(w => `<p class="mp-plugin-note">⚠ ${esc(w)}</p>`).join('')}
                ${(d.errors || []).map(er => `<p class="mp-plugin-note" style="color:var(--danger,#e55)">✕ ${esc(er)}</p>`).join('')}
            </div>`;
        } else {
            lines = (d.candidates || []).map(c => `
                <div class="mp-plugin-row">
                    <span class="mp-plugin-icon">${icon('book')}</span>
                    <div class="mp-plugin-info">
                        <div class="mp-plugin-name"><b>${esc(c.name || c.id)}</b> <code class="mp-plugin-config">${esc(c.id)}</code></div>
                        <p>${esc(c.description || '')}</p>
                        <p class="mp-plugin-note">${c.file_count || 0} fichiers · ${(c.subskills || []).length} sous-skills</p>
                        ${(c.warnings || []).map(w => `<p class="mp-plugin-note">⚠ ${esc(w)}</p>`).join('')}
                        ${(c.errors || []).map(er => `<p class="mp-plugin-note" style="color:var(--danger,#e55)">✕ ${esc(er)}</p>`).join('')}
                    </div>
                </div>`).join('');
        }
        const hasErrors = kind === 'pack'
            ? (d.errors || []).length > 0
            : (d.candidates || []).every(c => (c.errors || []).length > 0);
        const canInstall = !hasErrors && pv.token;
        return `<div class="mp-plugin-form">
            <h3 class="mp-dsec-title">${t('Import confirmation')}</h3>
            ${lines}
            <div class="mp-card-actions">
                <button class="mp-btn mp-btn-primary" data-action="plugin-install" data-kind="${kind}" ${canInstall && !p.busy ? '' : 'disabled'}>${t('Install')}</button>
                ${pv.needsOverwrite ? `<button class="mp-btn" data-action="plugin-install" data-kind="${kind}" data-overwrite="1" ${!p.busy ? '' : 'disabled'}>${t('Replace anyway')}</button>` : ''}
                <button class="mp-btn mp-btn-ghost" data-action="plugin-discard" data-kind="${kind}">${t('Cancel')}</button>
            </div>
        </div>`;
    }

    // ----- plugin actions -----

    async loadPluginCatalog() {
        if (this.plugins.catalog && this.plugins.catalog.length) return;
        try { this.plugins.catalog = await tauriClient.pluginsCatalogList(); }
        catch (e) { this.plugins.catalog = []; }
        if (this.isOpen) this.render();
    }

    async pickPluginSource(kind) {
        // kind: 'tool' | 'pack' | 'skill'
        const p = this.plugins;
        p.busy = true; this.render();
        try {
            let path = '';
            if (kind === 'skill') {
                const files = await tauriClient.skillsPickFiles();
                if (files && files.length) path = files[0];
                else {
                    const folder = await tauriClient.skillsPickFolder();
                    if (folder) path = folder;
                }
                if (!path) { p.busy = false; this.render(); return; }
                const lower = path.toLowerCase();
                const preview = lower.endsWith('.md')
                    ? await tauriClient.skillsImportPreviewMd(path)
                    : lower.endsWith('.zip')
                        ? await tauriClient.skillsImportPreviewZip(path)
                        : await tauriClient.skillsImportPreviewFolder(path);
                p.preview = { kind: 'skill', token: preview.token, data: preview, path };
            } else {
                const files = await tauriClient.pluginsPickFiles();
                if (files && files.length) path = files[0];
                else {
                    const folder = await tauriClient.pluginsPickFolder();
                    if (folder) path = folder;
                }
                if (!path) { p.busy = false; this.render(); return; }
                const preview = kind === 'tool'
                    ? await tauriClient.pluginsToolPreview(path)
                    : await tauriClient.pluginsPackPreview(path);
                p.preview = { kind, token: preview.token, data: preview, path };
            }
            p.busy = false;
            this.render();
        } catch (e) {
            p.busy = false;
            notifications.error({ title: t('Import failed'), description: String(e?.message || e) });
            this.render();
        }
    }

    async installPluginPreview(kind, overwrite) {
        const p = this.plugins;
        const pv = p.preview;
        if (!pv || pv.kind !== kind) return;
        p.busy = true; this.render();
        try {
            if (kind === 'tool') {
                const ids = await tauriClient.pluginsToolInstall(pv.token, !!overwrite);
                notifications.success({ title: t('Tool installed'), description: ids.join(', ') });
                p.tools = null; await this.loadPluginTools();
            } else if (kind === 'pack') {
                const info = await tauriClient.pluginsPackInstall(pv.token, !!overwrite);
                notifications.success({ title: t('Pack installed'), description: `${info.name} — ${info.skills.length} skills, ${info.tools.length} outils, ${info.mcp.length} MCP` });
                p.packs = null; p.tools = null; p.skills = null;
                await this.loadPluginPacks(); await this.loadPluginTools(); await this.loadPluginSkills();
            } else {
                const ids = await tauriClient.skillsInstall(pv.token, !!overwrite);
                notifications.success({ title: t('Skill installed'), description: ids.join(', ') });
                p.skills = null; await this.loadPluginSkills();
            }
            p.preview = null;
        } catch (e) {
            const msg = String(e?.message || e);
            if (!overwrite && /already exists|existe/i.test(msg)) {
                pv.needsOverwrite = true;
            } else {
                notifications.error({ title: t('Install failed'), description: msg });
            }
        }
        p.busy = false;
        this.render();
    }

    async discardPluginPreview(kind) {
        const pv = this.plugins.preview;
        if (pv && pv.kind === kind) {
            try {
                if (kind === 'skill') await tauriClient.skillsDiscard(pv.token);
                else if (kind === 'tool') await tauriClient.pluginsToolDiscard(pv.token);
                // packs share the same staging root; discard via tool discard is fine
                else await tauriClient.pluginsToolDiscard(pv.token);
            } catch (_) {}
            this.plugins.preview = null;
            this.render();
        }
    }

    async togglePluginTool(id, enabled) {
        try {
            await tauriClient.pluginsToolSetEnabled(id, enabled);
            const t = (this.plugins.tools || []).find(x => x.id === id);
            if (t) t.enabled = enabled;
            this.patchExtCard(id);
        } catch (e) {
            notifications.error({ title: t('Action failed'), description: String(e?.message || e) });
        }
    }

    async deletePluginTool(id) {
        const doDelete = async () => {
            try {
                await tauriClient.pluginsToolDelete(id);
                this.plugins.tools = (this.plugins.tools || []).filter(t => t.id !== id);
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Delete the tool?'),
            description: t('The tool "{id}" will be removed (moved to .trash).', { id }),
            actions: [
                { label: t('Delete'), onClick: doDelete, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    async togglePluginSkill(id, enabled) {
        try {
            await tauriClient.skillsSetEnabled(id, enabled);
            const s = (this.plugins.skills || []).find(x => x.id === id);
            if (s) s.enabled = enabled;
            this.patchExtCard(id);
        } catch (e) {
            notifications.error({ title: t('Action failed'), description: String(e?.message || e) });
        }
    }

    async deletePluginSkill(id) {
        const doDelete = async () => {
            try {
                await tauriClient.skillsDelete(id);
                this.plugins.skills = null;
                try { this.plugins.skillsCatalog = await tauriClient.skillsCatalogList(); } catch (e) { /* keep stale */ }
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                await this.loadPluginSkills(false);
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Delete the skill?'),
            description: t('The skill "{id}" will be moved to the skills trash.', { id }),
            actions: [
                { label: t('Delete'), onClick: doDelete, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    async deletePluginPack(id) {
        const doDelete = async () => {
            try {
                await tauriClient.pluginsPackDelete(id);
                this.plugins.packs = (this.plugins.packs || []).filter(x => x.id !== id);
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                this.plugins.tools = null; this.plugins.skills = null;
                await this.loadPluginTools(false); await this.loadPluginSkills(false);
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Delete the pack?'),
            description: t('The pack "{id}" and the items it installed (skills, tools, MCP) will be removed.', { id }),
            actions: [
                { label: t('Delete'), onClick: doDelete, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    async installCatalogEntry(id) {
        const p = this.plugins;
        const before = new Set((p.connectors || []).map(c => c.id));
        const entry = this.mergedCatalog().find(c => c.id === id);
        const kind = entry?.kind;
        p.busy = true; this.render();
        notifications.info({
            title: t('Installing…'),
            description: kind === 'mcp'
                ? t('“{name}” — first launch may download the server (npx)…', { name: entry?.name || id })
                : t('“{name}”', { name: entry?.name || id }),
        });
        try {
            // Skills-catalog entries install through their own channel
            // (release-asset bundles, sha256-verified) — not the generic
            // plugins_catalog_install path.
            const msg = entry?._skillsCatalog
                ? (await tauriClient.skillsCatalogInstall(id, false)).join(', ')
                : await tauriClient.pluginsCatalogInstall(id);
            notifications.success({ title: t('Extension installed'), description: entry?.name || msg });
            // Flip the catalog flag locally instead of nulling the whole
            // catalog — refetching it made the grid empty out and refill
            // (the visible "page refresh" on every install/uninstall).
            if (entry) entry.installed = true;
            // Only refetch the list this install actually touched — a
            // full loadPlugins() re-fetched connectors/status/catalog and
            // made every card blink on each skill install.
            if (kind === 'skill') {
                p.skills = null;
                try { p.skillsCatalog = await tauriClient.skillsCatalogList(); } catch (e) { /* keep stale */ }
                await this.loadPluginSkills(true);
            } else if (kind === 'tool') {
                p.tools = null;
                await this.loadPluginTools(true);
            } else if (kind === 'pack') {
                p.packs = null; p.tools = null; p.skills = null;
                await this.loadPluginPacks(); await this.loadPluginTools(true); await this.loadPluginSkills(true);
            } else {
                p.connectors = null;
                await this.loadPlugins();
            }
            // Remote MCP connectors without stored credentials open the
            // OAuth flow immediately — the browser only ever launches from
            // this explicit install click (or the "Autoriser" button),
            // never automatically at startup.
            if (kind === 'mcp') {
                const conn = (p.connectors || []).find(c => !before.has(c.id))
                    || (p.connectors || []).find(c => c.id === id);
                if (conn) this.maybeAuthorizeAfterInstall(conn);
            }
            if (this.isOpen) this.render();
        } catch (e) {
            notifications.error({ title: t('Install failed'), description: String(e?.message || e) });
        }
        p.busy = false;
        if (this.isOpen) this.render();
    }

    // After a catalog install: remote connectors (url / http / sse) that
    // carry no explicit credential and no stored OAuth tokens get the
    // browser authorization flow right away.
    maybeAuthorizeAfterInstall(conn) {
        const cfg = conn.config || {};
        const transport = String(cfg.transport || cfg.type || '').toLowerCase();
        const remote = !!cfg.url
            || ['http', 'sse', 'streamable-http', 'streamable_http'].includes(transport);
        if (!remote) return;
        if (cfg.url && isLoopbackMcpUrl(cfg.url)) return;
        const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
            || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
        if (hasExplicitAuth) return;
        tauriClient.mcpConnectorHasOAuth(conn.id).then(has => {
            if (has) return null;
            notifications.info({
                title: t('Authorization required'),
                description: t('Opening the browser to authorize “{name}”…', { name: conn.name || conn.id }),
            });
            return tauriClient.authorizeMcpOAuth(conn.id);
        }).then(() => {
            this.plugins.connectors = null;
            this.loadPlugins();
        }).catch(e => {
            notifications.show({
                type: 'error',
                title: t('OAuth authorization failed'),
                description: String(e?.message || e),
            });
        });
    }


    async removePlugin(id) {
        const doRemove = async () => {
            try {
                await tauriClient.removeMcpConnector(id);
                this.plugins.connectors = (this.plugins.connectors || []).filter(c => c.id !== id);
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Uninstall connector?'),
            description: t('The connector "{id}" will be removed — its tools will no longer be exposed to the model.', { id }),
            actions: [
                { label: t('Uninstall'), onClick: doRemove, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    async authorizePluginOAuth(id) {
        const name = (this.plugins.connectors || []).find(c => c.id === id)?.name || id;
        const doAuth = async () => {
            try {
                await tauriClient.authorizeMcpOAuth(id);
                notifications.info({ title: t('Connected'), description: t('{name} authorized via OAuth.', { name }) });
                this.plugins.connectors = null;
                await this.loadPlugins();
            } catch (e) {
                // show() bypasses error enrichment: OAuth failures carry
                // the provider's real response (invalid_grant, etc.) which
                // the generic rules would hide.
                notifications.show({
                    type: 'error',
                    title: t('OAuth authorization failed'),
                    description: String(e?.message || e),
                });
            }
        };
        // No confirmation: the user already asked to connect — open the
        // provider page straight away.
        doAuth();
    }

    // Rebuild just one card after install/uninstall — a full grid
    // re-render made the whole page visibly refresh on every action.
    refreshExtCard(id) {
        const card = document.querySelector(`.mp-ext-card[data-ext-id="${CSS.escape(id)}"]`);
        if (!card) return;
        const e = (this.plugins.catalog || []).find(c => c.id === id)
            || this.installedOnlyEntries().find(c => c.id === id);
        if (e) card.outerHTML = this.pluginCardHTML(e);
        else card.remove();
    }

    // Patch a single extension card in place after a toggle — flipping
    // the switch used to rebuild the whole grid (the visible "page
    // refresh" on every click).
    patchExtCard(id) {
        const card = document.querySelector(`.mp-ext-card[data-ext-id="${CSS.escape(id)}"]`);
        if (!card) return;
        const p = this.plugins;
        const inst = (p.connectors || []).find(c => c.id === id)
            || (p.tools || []).find(t => t.id === id)
            || (p.skills || []).find(s => s.id === id)
            || (p.packs || []).find(x => x.id === id);
        if (!inst) return;
        const enabled = inst.enabled !== false;
        const sw = card.querySelector('.mp-switch');
        if (sw) {
            sw.classList.toggle('on', enabled);
            sw.dataset.enabled = enabled ? '0' : '1';
        }
        const e = (p.catalog || []).find(c => c.id === id)
            || this.installedOnlyEntries().find(c => c.id === id);
        const tag = card.querySelector('.mp-ext-tags .mp-ext-status');
        if (tag && e) {
            const html = this.extStatusTag(e, inst);
            if (html) {
                const tmp = document.createElement('span');
                tmp.innerHTML = html;
                const node = tmp.firstElementChild;
                if (node) tag.replaceWith(node);
            } else tag.remove();
        }
    }

    async togglePlugin(id, enabled) {
        try {
            await tauriClient.setMcpConnectorEnabled(id, enabled);
            const c = (this.plugins.connectors || []).find(x => x.id === id);
            if (c) c.enabled = enabled;
            this.patchExtCard(id);
            // Refresh runtime status in the background, then patch the
            // status chip once — no full re-render on toggle.
            try {
                const list = await tauriClient.mcpConnectorsStatus();
                this.plugins.status = {};
                for (const s of list || []) this.plugins.status[s.connector_id] = s;
                this.patchExtCard(id);
            } catch (_) { /* status is best-effort */ }
        } catch (e) {
            notifications.error({ title: t('Action failed'), description: String(e?.message || e) });
        }
    }


    // "Connecter" on an installed MCP card — one backend command handles
    // every case: remote connectors run the OAuth browser flow, stdio
    // autoauth packages spawn their `auth` subcommand (which opens the
    // provider consent page immediately), credentialed connectors just
    // get (re)started.
    async connectPlugin(id) {
        const conn = (this.plugins.connectors || []).find(c => c.id === id);
        if (!conn) return;
        const cfg = conn.config || {};
        const remote = !!cfg.url
            || ['http', 'sse', 'streamable-http', 'streamable_http'].includes(String(cfg.transport || '').toLowerCase());
        const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
            || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
        const name = conn.name || id;
        const loopback = !!cfg.url && isLoopbackMcpUrl(cfg.url);
        if (remote && !hasExplicitAuth && !loopback) {
            notifications.info({
                title: t('Authorization in progress'),
                description: t('The authorization page for « {name} » will open in your browser.', { name }),
            });
        } else if (!hasExplicitAuth && !remote) {
            notifications.info({
                title: t('Authorization in progress'),
                description: t('The authorization page for « {name} » opens in your browser — finish signing in then come back here.', { name }),
            });
        }
        try {
            await tauriClient.mcpConnectorConnect(id);
            this.plugins.connectors = null;
            this.plugins.status = null;
            await this.loadPlugins();
            this.patchExtCard(id);
            this.refreshExtCard(id);
            // "Connect" must reflect the real session state — a spawned
            // npx process is not proof the connector actually works.
            const st = this.plugins.status?.[id];
            if (st?.state === 'running' && !st?.needs_auth) {
                notifications.info({
                    title: t('Connected'),
                    description: t('« {name} » is authorized and active ({count} tools).', { name, count: st.tools?.length ?? 0 }),
                });
            } else if (st?.needs_auth || st?.state === 'auth_required') {
                notifications.info({
                    title: t('Authorization required'),
                    description: t('« {name} » needs you to sign in before it can serve tools.', { name }),
                });
            } else {
                notifications.show({
                    type: 'error',
                    title: t('Connection failed'),
                    description: st?.detail || t('« {name} » did not start a working session.', { name }),
                });
            }
        } catch (e) {
            notifications.show({
                type: 'error',
                title: t('Connection failed'),
                description: String(e?.message || e),
            });
        }
    }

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
                    <a class="mp-link" href="https://huggingface.co/${esc(s.id)}" target="_blank" rel="noopener">Ouvrir sur HF ${icon('arrowUpRight')}</a>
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
                            <span>${formatBytes(q.total_bytes)}${shards ? ` · ${q.files.length} fragments` : ''}${q.files.length > 1 && !shards ? ` · ${q.files.length} fichiers` : ''}</span>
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
                <h3 class="mp-section-title">Autres fichiers (${repo.other_files.length})</h3>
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
                    const statusCls = { downloading: 'dl-active', verifying: 'dl-verify', completed: 'dl-done', failed: 'dl-fail', cancelled: 'dl-cancel' }[d.status] || '';
                    return `<div class="mp-dl-row ${statusCls}" data-dl-id="${esc(d.id)}">
                        <div class="mp-dl-info">
                            <b>${esc(d.model_name)}</b>
                            <span class="mp-dl-meta">${esc(d.file_label)} · ${formatBytes(d.downloaded_bytes)} / ${formatBytes(d.total_bytes)} · ${formatSpeed(d.speed_bps)} · ${formatEta(d.eta_seconds)}</span>
                            ${d.error ? `<span class="mp-dl-error">${esc(errText(d.error))}</span>` : ''}
                            ${d.warning ? `<span class="mp-dl-warning">${icon('alert')} ${esc(d.warning)}</span>` : ''}
                        </div>
                        <div class="mp-dl-bar"><div style="width:${pct}%"></div></div>
                        <div class="mp-dl-actions">
                            ${d.status === 'downloading' ? `<button class="mp-btn mp-btn-ghost" data-action="dl-cancel" data-id="${esc(d.id)}">${t('Cancel')}</button>` : ''}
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

    // ---------- events binding ----------

    bindEvents(root) {
        // Listeners live on #marketplace-content which persists across
        // renders — bind exactly once or every render duplicates them.
        if (this._eventsBound) return;
        this._eventsBound = true;
        // Delegated image-error handler (capture phase — error events
        // don't bubble): broken catalog/CDN logos degrade to the
        // bundled artwork or gradient instead of a broken-image icon.
        root.addEventListener('error', (ev) => {
            const img = ev.target;
            if (img instanceof HTMLImageElement) this.swapExtArtFallback(img);
        }, true);
        root.addEventListener('click', async (e) => {
            const el = e.target.closest('[data-action]');
            if (!el) {
                if (e.target === root.querySelector('.mp-overlay')) this.closeDetail();
                return;
            }
            const action = el.dataset.action;
            const modelId = el.dataset.modelId;
            const findModel = () => {
                const all = [
                    ...(this.catalog || []),
                    ...(this.discover?.top_models || []),
                    ...(this.discover?.new_models || []),
                    ...(this.discover?.light_models || []),
                    ...(this.discover?.sections || []).map(s => s.model).filter(Boolean),
                    ...(this.categoryModels || []),
                    this.detail?.model,
                ].filter(Boolean);
                return all.find(m => m.id === modelId);
            };
            switch (action) {
                case 'nav': this.navigate(el.dataset.view); break;
                case 'open-category': this.openCategory(el.dataset.cat); break;
                case 'back-categories':
                    this.navBack(() => { this.view = 'categories'; this.categoryId = null; this.render(); this.loadCategories(); });
                    break;
                case 'detail': { const m = findModel(); if (m) this.openDetail(m); break; }
                case 'detail-close': this.closeDetail(); break;
                case 'detail-tab': if (this.detail) this.setDetailTab(el.dataset.tab); break;
                case 'overlay-close': if (e.target.classList.contains('mp-overlay')) this.closeDetail(); break;
                case 'fav': { const m = findModel(); if (m) this.toggleFavorite(m); break; }
                case 'fav-open': {
                    const f = this.favorites.find(x => x.id === el.dataset.id);
                    if (f) {
                        if (f.id.startsWith('hf:')) {
                            const repo = f.id.slice(3);
                            // Snapshot the favorites view first so
                            // "Retour" lands back here, not on HF home.
                            this.navPush();
                            this._skipNextNavPush = true;
                            this.view = 'huggingface'; this.hf.repo = null;
                            await this.render(); this.openHfRepo(repo);
                        } else {
                            const m = (this.catalog || []).find(x => x.id === f.id) || await marketplaceService.modelDetail(f.id).catch(() => null);
                            if (m) this.openDetail(m);
                        }
                    }
                    break;
                }
                case 'fav-remove':
                    this.favorites = this.favorites.filter(x => x.id !== el.dataset.id);
                    await marketplaceService.favoriteRemove(el.dataset.id).catch(() => {});
                    this.render(); break;
                case 'compare': { const m = findModel(); if (m) this.toggleCompare(m); break; }
                case 'compare-close': this.compareOpen = false; this.compareSet = []; this.render(); break;
                case 'quick-download': case 'dl-quant': {
                    const m = findModel();
                    const scope = el.closest('.mp-card, .mp-hero-card');
                    const sel = scope ? scope.querySelector('select.mp-quant-select') : null;
                    const quant = (sel && sel.value) || el.dataset.quant;
                    if (m) this.startDownload(m, quant);
                    break;
                }
                case 'hf-download': {
                    // Resolve server-side from the repo (fresh file list +
                    // revision); mmproj is included when the repo provides one.
                    const repo = this.hf.repo;
                    if (repo) {
                        const pseudo = {
                            id: 'hf:' + repo.summary.id,
                            source: 'huggingface',
                            repo_id: repo.summary.id,
                            name: repo.summary.name,
                            quantizations: repo.quantizations,
                        };
                        const includeMmproj = (repo.mmproj_files?.length || 0) > 0;
                        this.hf.repo = null;
                        this.startDownload(pseudo, el.dataset.quant, includeMmproj);
                    }
                    break;
                }
                case 'hf-open': this.openHfRepo(el.dataset.repo); break;
                case 'hf-back':
                    this.navBack(() => this.closeHfRepo());
                    break;
                case 'hf-filter': this.toggleHfFilter(el.dataset.filter); break;
                case 'hf-token': this.hf.showTokenForm = !this.hf.showTokenForm; this.render(); break;
                case 'hf-token-save': this.saveHfToken(); break;
                case 'hf-token-clear': this.clearHfToken(); break;
                case 'dl-cancel': this.cancelDownload(el.dataset.id); break;
                case 'sync-catalog':
                    el.disabled = true; el.textContent = t('Syncing…');
                    try { this.catalogStatus = await marketplaceService.syncCatalog(); this.catalog = null; await this.loadCatalog(); }
                    catch (err) {
                        notifications.error({ title: t('Sync failed'), description: String(err?.message || err) });
                        el.disabled = false;
                    }
                    break;
                case 'retry-discover': this.discover = null; this.discoverError = null; this.loadDiscover(); break;
                case 'lib-page': this.openLibraryPage(el.dataset.page); break;
                case 'lib-cat': this.openLibraryCategory(el.dataset.cat); break;
                case 'lib-back':
                    this.navBack(() => this.openLibraryPage('home'));
                    break;
                case 'gguf-browse': this.browseGguf(); break;
                case 'gguf-confirm': this.confirmImport(); break;
                case 'gguf-cancel': this.cancelImport(); break;
                case 'gguf-cancel-overlay':
                    if (e.target === el) this.cancelImport();
                    break;
                case 'plugin-remove': this.removePlugin(el.dataset.id); break;
                case 'plugin-enable': this.togglePlugin(el.dataset.id, el.dataset.enabled === '1'); break;
                case 'plugin-oauth': this.authorizePluginOAuth(el.dataset.id); break;
                case 'plugin-retry': this.plugins.connectors = null; this.loadPlugins(); break;
                case 'ext-connect': this.connectPlugin(el.dataset.id); break;
                case 'ext-kind': this.plugins.filter = el.dataset.kind; this.render(); break;
                case 'tool-import-file': this.pickPluginSource('tool'); break;
                case 'tool-import-folder': this.pickPluginSource('tool'); break;
                case 'pack-import-file': this.pickPluginSource('pack'); break;
                case 'pack-import-folder': this.pickPluginSource('pack'); break;
                case 'skill-import-file': this.pickPluginSource('skill'); break;
                case 'skill-import-folder': this.pickPluginSource('skill'); break;
                case 'plugin-install': this.installPluginPreview(el.dataset.kind, el.dataset.overwrite === '1'); break;
                case 'plugin-discard': this.discardPluginPreview(el.dataset.kind); break;
                case 'tool-enable': this.togglePluginTool(el.dataset.id, el.dataset.enabled === '1'); break;
                case 'tool-delete': this.deletePluginTool(el.dataset.id); break;
                case 'skill-enable': this.togglePluginSkill(el.dataset.id, el.dataset.enabled === '1'); break;
                case 'skill-delete': this.deletePluginSkill(el.dataset.id); break;
                case 'pack-delete': this.deletePluginPack(el.dataset.id); break;
                case 'catalog-install': this.installCatalogEntry(el.dataset.id); break;
                case 'catalog-reload': this.plugins.catalog = null; this.loadPluginCatalog(); break;
                case 'open-installed': {
                    const fn_ = el.dataset.file;
                    // Open detail for installed file: find matching catalog/hf model or show raw info
                    const match = (this.catalog || []).find(m => (m.installed_file === fn_) || m.quantizations?.some(q => q.files.some(f => f.filename === fn_)));
                    if (match) this.openDetail(match);
                    else notifications.info({ title: t('Local model'), description: fn_ });
                    break;
                }
            }
        });

        // Text inputs
        root.addEventListener('input', (e) => {
            if (e.target.id === 'mp-explore-search') {
                this._exploreQuery = e.target.value;
                // cheap re-render of explore view only (listeners live on
                // #marketplace-content and survive innerHTML swaps)
                const main = document.getElementById('mp-view-body');
                if (main && this.view === 'explore') {
                    this._withFocusPreserved(() => { main.innerHTML = this.exploreHTML(); });
                    this.resolveMediaImages(main);
                }
            } else if (e.target.id === 'mp-hf-search') {
                this.onHfQueryInput(e.target.value);
            } else if (e.target.id === 'mp-cat-search') {
                this.catState.q = e.target.value;
                clearTimeout(this._catDebounce);
                this._catDebounce = setTimeout(() => {
                    const main = document.getElementById('mp-view-body');
                    if (main && this.libraryPage === 'cat') {
                        this._withFocusPreserved(() => { main.innerHTML = `<div class="mp-view mp-lib">${this.categoryPageHTML()}</div>`; });
                        this.resolveMediaImages(main);
                    }
                }, 250);
            } else if (e.target.id === 'mp-ext-search') {
                this.plugins.query = e.target.value;
                const main = document.getElementById('mp-view-body');
                if (main && this.libraryPage === 'plugins') {
                    this._withFocusPreserved(() => { main.innerHTML = `<div class="mp-view mp-lib">${this.pluginsHTML()}</div>`; });
                    this.resolveMediaImages(main);
                }
            } else if (e.target.id === 'mp-import-name') {
                this.importState.customName = e.target.value;
            } else if (e.target.id === 'mp-import-target') {
                this.importState.targetModel = e.target.value;
                // Re-render so the confirm button enables once a model is picked.
                const card = document.querySelector('.mp-import-card');
                if (card) card.outerHTML = this.importPopupHTML();
            }
        });
        root.addEventListener('change', (e) => {
            if (e.target.id === 'mp-hf-sort') this.setHfSort(e.target.value);
            const f = e.target.dataset?.catFilter;
            if (f && this.libraryPage === 'cat') {
                this.catState[f] = e.target.value;
                this.render();
            }
        });
    }
}

export const marketplacePanel = new MarketplacePanel();
