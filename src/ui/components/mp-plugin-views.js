// MarketplacePanel — Plugin browse view and loaders.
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

// First-party entries pinned at the top of the Extensions grid for
// users who never downloaded anything.
const OFFICIAL_IDS = ['auralyne-freefall', 'rea'];

export class MpPluginViewsMethods {
    pluginBrowseHTML() {
        const p = this.plugins;
        const q = (p.query || '').toLowerCase();
        const f = p.filter || 'all';
        const cat = p.skillCat || '';
        const catalog = this.mergedCatalog();
        const installedOnly = this.installedOnlyEntries();
        const kindPool = f === 'installed'
            ? installedOnly
            : [...catalog, ...installedOnly].filter(e => f === 'all' || e.kind === f);
        // Skill category chips — only meaningful when the current kind
        // selection actually contains categorized skills.
        const cats = [...new Set(kindPool.filter(e => e.kind === 'skill' && e.category).map(e => e.category))].sort();
        const catChips = cats.length > 1
            ? [['', t('All')], ...cats.map(c => [c, c])]
                .map(([id, label]) => `<button class="mp-ext-chip ${cat === id ? 'on' : ''}" data-action="ext-cat" data-cat="${esc(id)}">${esc(label)}</button>`).join('')
            : '';
        let entries = cat
            ? kindPool.filter(e => e.kind !== 'skill' || this.skillCatMatch(e, cat))
            : kindPool;
        if (q) entries = entries.filter(e =>
            (e.name || '').toLowerCase().includes(q) || (e.description || '').toLowerCase().includes(q) || (e.id || '').toLowerCase().includes(q));
        // Catalog + skills release still in flight: show card-shaped
        // skeletons in the real grid instead of the empty state, which
        // used to flash under the loader and read as broken content.
        const catalogPending = p.catalog === null || p.skillsCatalog === null;
        const chips = [['all', 'All'], ['extension', 'Agents'], ['skill', 'Skills'], ['mcp', 'MCP connectors'], ['pack', 'Packs'], ['tool', 'Tools'], ['installed', 'Installed']]
            .map(([id, label]) => `<button class="mp-ext-chip ${f === id ? 'on' : ''}" data-action="ext-kind" data-kind="${id}">${t(label)}</button>`).join('');
        const previews = ['tool', 'skill', 'pack'].map(k => this.pluginPreviewHTML(k)).join('');
        // Default view groups entries into sections (Installed first, then
        // per kind); search/filter results stay a single flat list.
        let listHTML;
        if (catalogPending && !entries.length) {
            listHTML = `<div class="mp-ext-skel-list">${'<div class="mp-ext-skel-card"></div>'.repeat(4)}</div>`;
        } else if (!entries.length) {
            listHTML = `<div class="mp-empty">${q ? t('No results for “{q}”', { q: esc(p.query) }) : t('No extension in this category.')}</div>`;
        } else if (!q && f === 'all') {
            // Catalog hierarchy: live connectors first, then available
            // integrations, installed skills, and the discovery pool.
            // Brand-new users (nothing ever downloaded/installed) get
            // the two official packs pinned in their own section.
            const official = this.isNewUser()
                ? entries.filter(e => OFFICIAL_IDS.includes(e.id))
                : [];
            const rest = official.length
                ? entries.filter(e => !OFFICIAL_IDS.includes(e.id))
                : entries;
            const isConnector = e => e.kind === 'mcp' || e.kind === 'extension';
            const installed = e => this.extIsInstalled(e);
            const groups = [
                { label: 'Connected integrations', items: rest.filter(e => installed(e) && isConnector(e)) },
                { label: 'Available integrations', items: rest.filter(e => !installed(e) && e.kind !== 'skill') },
                { label: null, items: rest.filter(e => installed(e) && !isConnector(e)) },
                { label: 'Discover more', items: rest.filter(e => !installed(e) && e.kind === 'skill') },
            ];
            const sections = groups
                .filter(g => g.items.length)
                .map(g => ({
                    label: g.label || (g.items.every(e => e.kind === 'skill') ? 'Installed Skills' : 'Installed'),
                    items: g.items,
                }));
            const officialSec = official.length ? `<section class="mp-ext-sec">
                <h3 class="mp-ext-sec-title">${esc(t('Official'))}<span class="mp-ext-sec-count">${official.length}</span></h3>
                <div class="mp-ext-list">${official.map(e => this.pluginCardHTML(e)).join('')}</div>
            </section>` : '';
            listHTML = officialSec + sections.map(s => `<section class="mp-ext-sec">
                <h3 class="mp-ext-sec-title">${esc(t(s.label))}<span class="mp-ext-sec-count">${s.items.length}</span></h3>
                <div class="mp-ext-list">${s.items.map(e => this.pluginCardHTML(e)).join('')}</div>
            </section>`).join('');
        } else {
            listHTML = `<div class="mp-ext-list">${entries.map(e => this.pluginCardHTML(e)).join('')}</div>`;
        }
        return `<div class="mp-plugins mp-ext">
            <div class="mp-ext-head">
                <div class="mp-ext-head-text">
                    <h2 class="mp-ext-title">${t('Extensions')}</h2>
                    <p class="mp-ext-sub">${t('Skills, MCP connectors, tools and packs — everything installs and is managed here. Disabled connectors consume no tokens.')}</p>
                </div>
                <button class="mp-icon-btn" data-action="catalog-reload" title="${t('Refresh')}">${icon('refresh')}</button>
            </div>
            <div class="mp-ext-toolbar">
                <div class="mp-ext-search">${icon('search')}<input id="mp-ext-search" type="text" placeholder="${t('Search an extension…')}" value="${esc(p.query || '')}"></div>
                <div class="mp-ext-chips">${chips}<span class="mp-ext-adds">
                    <button class="mp-btn mp-btn-ghost mp-ext-add" data-action="tool-import-file">+ ${t('Tool')}</button>
                    <button class="mp-btn mp-btn-ghost mp-ext-add" data-action="skill-import-file">+ ${t('Skill')}</button>
                    <button class="mp-btn mp-btn-ghost mp-ext-add" data-action="pack-import-file">+ ${t('Pack')}</button>
                </span></div>
                ${catChips ? `<div class="mp-ext-chips mp-ext-cats">${catChips}</div>` : ''}
            </div>
            ${previews}
            ${p.error ? `<div class="mp-error">${esc(errText(p.error))} <button class="mp-btn" data-action="plugin-retry">${t('Retry')}</button></div>` : ''}
            ${listHTML}
            <p class="mp-plugin-note" style="margin-top:14px">${t('The catalog reads')} <code>data/plugins/catalog.json</code>. ${t('A disabled MCP connector exposes no tools to the model — its tokens are no longer injected into the context.')}</p>
        </div>`;
    }

    // Category chips match a skill's `category` field first, then its
    // tags — catalog data uses both interchangeably.
    skillCatMatch(e, cat) {
        const c = (cat || '').toLowerCase();
        return (e.category || '').toLowerCase() === c
            || (e.tags || []).some(t => String(t).toLowerCase() === c);
    }

    pluginsHTML() {
        // Single management surface: everything lives on the extensions
        // grid — no per-kind drill-down panels.
        return this.pluginBrowseHTML();
    }

    // "Nothing ever downloaded": no local models and no user-installed
    // packs/extensions. Auto-provisioned MCP connectors and builtin
    // skills don't count — they aren't user downloads.
    isNewUser() {
        if ((this.installedModels || []).length > 0) return false;
        return ![...this.mergedCatalog(), ...this.installedOnlyEntries()]
            .some(e => (e.kind === 'extension' || e.kind === 'pack') && this.extIsInstalled(e));
    }

    // Re-render only the extensions view body — a full render() rebuilds
    // the whole marketplace DOM and flashes the page on every chip click.
    patchPluginsView() {
        const main = document.getElementById('mp-view-body');
        if (!main || this.libraryPage !== 'plugins') return;
        this._withFocusPreserved(() => {
            main.innerHTML = `<div class="mp-view mp-lib">${this.pluginsHTML()}</div>`;
        });
        this.resolveMediaImages(main);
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

}
