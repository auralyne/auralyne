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

export class MpPluginViewsMethods {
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
        const chips = [['all', 'All'], ['extension', 'Agents'], ['skill', 'Skills'], ['mcp', 'MCP connectors'], ['pack', 'Packs'], ['tool', 'Tools'], ['installed', 'Installed']]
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

}
