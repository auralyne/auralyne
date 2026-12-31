// MarketplacePanel — Media/art helpers for cards and plugins.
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

export class MpMediaMethods {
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
    // offline): bundled PLUGIN_ART asset first, then a themed Lucide
    // category icon — no more invented gradient squares.
    pluginArtFallbackHTML(entry) {
        const id = entry.id || '';
        const img = this.constructor.PLUGIN_ART[id];
        if (img) return `<div class="mp-ext-ic mp-ext-ic-logo"><img src="${img}" alt="" loading="lazy" draggable="false" data-art-fallback="1"></div>`;
        return `<div class="mp-ext-ic">${icon(this.extIconName(entry), 'mp-ext-ic-ico')}</div>`;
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
        const box = img.closest('.mp-ext-ic');
        if (!entry || !box) { img.style.display = 'none'; return; }
        box.outerHTML = this.pluginArtFallbackHTML(entry);
    }

    pluginArtHTML(entry) {
        const id = entry.id || '';
        // Official Auralyne entries carry the "auralyne" logo marker —
        // resolved to the bundled app logo for every kind.
        if (entry.logo === 'auralyne') {
            return `<div class="mp-ext-ic mp-ext-ic-logo"><img src="/auralyne-logo.png" alt="" loading="lazy" draggable="false"></div>`;
        }
        // Only real MCP integrations keep brand artwork — skills catalog
        // "logos" are generated letter avatars, so every non-MCP entry
        // gets a Lucide category icon instead.
        if (entry.kind !== 'mcp') {
            return `<div class="mp-ext-ic">${icon(this.extIconName(entry), 'mp-ext-ic-ico')}</div>`;
        }
        // Catalog-provided artwork (official MCP channel) wins over the
        // bundled icon set and the deterministic gradient fallback.
        if (entry.logo) {
            const safe = String(entry.logo).replace(/"/g, '&quot;');
            if (entry.logo.startsWith('http')) {
                return `<div class="mp-ext-ic mp-ext-ic-logo"><img src="${safe}" alt="" loading="lazy" draggable="false"></div>`;
            }
            // Skills-catalog media lives in the skills release — resolved
            // through skills_catalog_media, not the models catalog media.
            if (entry._skillsCatalog) {
                return `<div class="mp-ext-ic mp-ext-ic-logo"><img class="mp-skills-media" data-skills-media="${safe}" alt="" loading="lazy" draggable="false"></div>`;
            }
            return `<div class="mp-ext-ic mp-ext-ic-logo"><img data-media="${safe}" alt="" loading="lazy" draggable="false"></div>`;
        }
        return this.pluginArtFallbackHTML(entry);
    }

    // Rough context cost of an extension's tools (~140 tokens/schema).
    // Catalog entries carry an `est_tokens` estimate; running connectors
    // report their real tool count via mcp_connectors_status.
}
