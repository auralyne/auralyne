// MarketplacePanel — Panel event bindings.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { icon } = _sh;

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

export class MpEventsMethods {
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
        // Catalog rows are role=button — Enter/Space opens the detail.
        root.addEventListener('keydown', (e) => {
            if ((e.key === 'Enter' || e.key === ' ') && e.target.classList?.contains('mp-ext-card')) {
                e.preventDefault();
                e.target.click();
            }
        });
        root.addEventListener('click', async (e) => {
            // External links (Source, website…) must open in the real
            // system browser — target=_blank would spawn an in-app
            // webview window instead.
            const extLink = e.target.closest('a[target="_blank"]');
            if (extLink && extLink.href) {
                e.preventDefault();
                tauriClient.openExternalUrl(extLink.href).catch(() => {});
                return;
            }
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
                case 'compare-close':
                    // Same data-action on backdrop and X button — only
                    // close on the button or a direct backdrop click,
                    // never on empty clicks inside the panel.
                    if (!el.classList.contains('mp-overlay') || e.target === el) {
                        this.compareOpen = false; this.compareSet = []; this.renderOverlays();
                    }
                    break;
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
                case 'dl-pause': this.setDownloadPaused(el.dataset.id, true); break;
                case 'dl-resume': this.setDownloadPaused(el.dataset.id, false); break;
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
                case 'gguf-pick-draft': this.pickCompanion('draftFile'); break;
                case 'gguf-pick-mmproj': this.pickCompanion('mmprojFile'); break;
                case 'gguf-confirm': this.confirmImport(); break;
                case 'gguf-cancel': this.cancelImport(); break;
                case 'model-license': this.showModelLicense(el.dataset.model, el.dataset.repo); break;
                case 'model-stats': this.showModelStats(el.dataset.model); break;
                case 'model-settings': this.openModelSettings(el.dataset.model); break;
                case 'info-close':
                    if (!el.classList.contains('mp-overlay') || e.target === el) {
                        this.infoOverlay = null; this.renderOverlays();
                    }
                    break;
                case 'gguf-cancel-overlay':
                    if (e.target === el) this.cancelImport();
                    break;
                case 'plugin-remove': this.removePlugin(el.dataset.id); break;
                case 'plugin-enable': this.togglePlugin(el.dataset.id, el.dataset.enabled === '1'); break;
                case 'plugin-oauth': this.authorizePluginOAuth(el.dataset.id); break;
                case 'plugin-retry': this.plugins.connectors = null; this.loadPlugins(); break;
                case 'ext-connect': this.connectPlugin(el.dataset.id); break;
                case 'ext-detail': this.openExtDetail(el.dataset.id); break;
                case 'ext-detail-close':
                    if (!el.classList.contains('mp-overlay') || e.target === el) this.closeExtDetail();
                    break;
                case 'ext-kind': this.plugins.filter = el.dataset.kind; this.plugins.skillCat = ''; this.render(); break;
                case 'ext-cat': this.plugins.skillCat = el.dataset.cat || ''; this.render(); break;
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
                case 'ext-delete': this.deleteExtension(el.dataset.id); break;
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
