// MarketplacePanel — Plugin card pieces and catalog merge.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { esc, icon } = _sh;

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

export class MpPluginCardsMethods {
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

    // Installed record for an entry (null when absent / not applicable).
    extInstFor(e) {
        const p = this.plugins;
        return e.kind === 'mcp' ? (p.connectors || []).find(c => c.id === e.id)
            : e.kind === 'skill' ? (p.skills || []).find(s => s.id === e.id)
            : e.kind === 'tool' ? (p.tools || []).find(t => t.id === e.id)
            : e.kind === 'pack' ? (p.packs || []).find(x => x.id === e.id)
            : null;
    }

    extIsInstalled(e) {
        return !!(e.installed || this.extInstFor(e));
    }

    // Lucide-style icon name for an extension: catalog category/tags
    // keywords first (skills ship `category` + `tags`), then the curated
    // PLUGIN_ICONS map, then a per-kind default.
    extIconName(e) {
        const hay = [e.category, ...(e.tags || []), e.id, e.name, e.description]
            .filter(Boolean).join(' ').toLowerCase();
        const RULES = [
            [/accessib|a11y/, 'accessibility'],
            [/secur|audit|pentest|vulnerab|privacy/, 'shield'],
            [/communic|message|chat|social|mail|discord|slack|teams/, 'messages'],
            [/\bfront|frontend/, 'panels'],
            [/\bui\b|\bux\b|design|visual|brand|canvas|canva|figma/, 'palette'],
            [/writ|editor|document|blog|copy|content/, 'penLine'],
            [/research|deep|academic|paper|search/, 'search'],
            [/cod|develop|program|software|debug|script|github|backend/, 'code'],
            [/database|sql|postgres|sqlite/, 'database'],
            [/\bdata\b|analy|statistic|chart|metric/, 'chart'],
            [/automat|workflow|pipeline|orchestrat/, 'workflow'],
            [/blender|3d|modeling/, 'layers'],
            [/electronic|hardware|arduino|embedded|iot|robot/, 'zap'],
            [/image|vision|photo/, 'image'],
            [/audio|music|sound/, 'audio'],
            [/video|youtube|film/, 'video'],
            [/(?:^|[\s\-_])files?(?:[\s\-_]|$)|filesystem|manage/, 'folder'],
            [/reason|logic|math|think/, 'nodes'],
            [/deploy|devops|docker|cloud|server|linux|infra/, 'settings'],
            [/creative|idea|brainstorm|invent/, 'lightbulb'],
            [/\bai\b|llm|agent|model|brain|integrat/, 'brain'],
        ];
        for (const [re, name] of RULES) if (re.test(hay)) return name;
        const curated = this.constructor.PLUGIN_ICONS[(e.id || '').toLowerCase()];
        if (curated) return curated;
        return { tool: 'wrench', pack: 'package', mcp: 'extension', skill: 'book', extension: 'bot' }[e.kind] || 'package';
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
            if (e.supported === false) {
                return `<div class="mp-ext-actions">
                    <button class="mp-btn mp-btn-primary" disabled title="${t('This extension is not available on your platform')}">${t('Install')}</button>
                </div>`;
            }
            return `<button class="mp-btn mp-btn-primary" data-action="catalog-install" data-id="${esc(e.id)}" ${p.busy ? 'disabled' : ''}>${t('Install')}</button>`;
        }
        const kind = e.kind;
        if (kind === 'mcp') {
            const st = p.status?.[e.id];
            const cfg = inst.config || e.connector?.config || {};
            const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
                || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
            // Remote connectors get the browser OAuth flow; stdio
            // autoauth servers authenticate
            // themselves — the button enables them and tells the user
            // the browser will open on first tool use.
            // needs_auth wins over 'running': remote connectors can list
            // tools anonymously, so a live session does NOT mean the
            // user authorized — they still need the Connect/OAuth button.
            // Disabled connectors (auto-installed but never enabled) also
            // get Connect: the flow enables them before authorizing —
            // otherwise the card is a dead end with only Uninstall.
            const showConnect = inst.enabled === false
                || (!hasExplicitAuth && (st?.needs_auth || st?.state !== 'running'));
            return `<div class="mp-ext-actions">
                ${showConnect ? `<button class="mp-btn mp-btn-primary" data-action="ext-connect" data-id="${esc(e.id)}">${t('Connect')}</button>` : ''}
                <button class="mp-btn mp-btn-ghost mp-ext-uninstall" data-action="plugin-remove" data-id="${esc(e.id)}">${t('Uninstall')}</button>
            </div>`;
        }
        if (kind === 'extension') {
            // Native extension (e.g. Auralyne Auralyne Flow): sessions launch
            // from the Auralyne Flow button in the composer input bar — the
            // card only manages install/uninstall here.
            return `<div class="mp-ext-actions">
                <span class="mp-ext-tokens" title="${t('Launch Auralyne Flow from the button in the message input')}">${t('Launch from the input bar')}</span>
                <button class="mp-btn mp-btn-ghost mp-ext-uninstall" data-action="ext-delete" data-id="${esc(e.id)}">${t('Uninstall')}</button>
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

    // Discreet right-side action for a catalog row: at most one button —
    // everything else (switch, uninstall, config) lives in the detail
    // panel opened by clicking the row.
    extRowAction(e, instObj) {
        const p = this.plugins;
        const installed = !!(e.installed || instObj);
        if (!installed) {
            if (e.supported === false) {
                return `<button class="mp-btn mp-btn-primary mp-ext-card-btn" disabled title="${t('This extension is not available on your platform')}">${t('Install')}</button>`;
            }
            return `<button class="mp-btn mp-btn-primary mp-ext-card-btn" data-action="catalog-install" data-id="${esc(e.id)}" ${p.busy ? 'disabled' : ''}>${t('Install')}</button>`;
        }
        if (e.kind === 'mcp' && instObj) {
            const st = p.status?.[e.id];
            const cfg = instObj.config || e.connector?.config || {};
            const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
                || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
            const showConnect = instObj.enabled === false
                || (!hasExplicitAuth && (st?.needs_auth || st?.state !== 'running'));
            if (showConnect) {
                return `<button class="mp-btn mp-btn-primary mp-ext-card-btn" data-action="ext-connect" data-id="${esc(e.id)}">${t('Connect')}</button>`;
            }
        }
        return `<span class="mp-ext-chev" aria-hidden="true">${icon('arrowRight', 'mp-ext-chev-ico')}</span>`;
    }

    pluginCardHTML(e) {
        const kindLabel = t({ tool: 'Tool', skill: 'Skill', pack: 'Pack', mcp: 'MCP', extension: 'Extension' }[e.kind] || e.kind);
        const inst = this.extInstFor(e);
        const installed = !!(e.installed || inst);
        const instObj = installed ? (inst || { enabled: true }) : null;
        const est = this.extTokenEstimate(e);
        const statusHtml = this.extStatusTag(e, instObj);
        const meta = [
            e.version ? `v${e.version}` : '',
            e.supported === false ? t('Windows only') : '',
            est && !installed ? `≈ +${this.fmtTokens(est)} ${t('tokens')}` : '',
        ].filter(Boolean).join(' · ');
        return `<div class="mp-ext-card" data-ext-id="${esc(e.id)}" data-action="ext-detail" data-id="${esc(e.id)}" role="button" tabindex="0">
            <div class="mp-ext-card-top">
                ${this.pluginArtHTML(e)}
                <div class="mp-ext-card-main">
                    <div class="mp-ext-card-name-row">
                        <b class="mp-ext-card-name">${esc(e.name)}</b>
                        <span class="mp-ext-kind k-${esc(e.kind)}">${kindLabel}</span>
                    </div>
                    <p class="mp-ext-card-desc">${esc(e.description || '')}</p>
                    ${e.kind === 'extension' && (e.permissions || []).length
                        ? `<p class="mp-ext-card-desc mp-ext-perms">${t('Permissions')}: ${e.permissions.map(p => esc(p)).join(' · ')}</p>`
                        : ''}
                </div>
            </div>
            <div class="mp-ext-card-foot">
                <span class="mp-ext-card-meta">${statusHtml}${statusHtml && meta ? '<span class="mp-ext-card-meta-sep">·</span>' : ''}${esc(meta)}</span>
                <div class="mp-ext-card-action">${this.extRowAction(e, instObj)}</div>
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
        // Ids shipped as sub-skills inside another entry's bundle — they
        // are managed through the parent card, never listed on their own.
        const subIds = new Set();
        for (const s of p.skillsCatalog || []) for (const sub of s.subskills || []) subIds.add(sub);
        const skills = (p.skillsCatalog || [])
            .filter(s => s.id && !seen.has(s.id) && !subIds.has(s.id) && !s.id.includes('/'))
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
                category: s.category || '',
                tags: s.tags || [],
                subskills: s.subskills || [],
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
            // Builtin core skills and sub-skills are implementation
            // details of their parent skill — they are not extensions
            // and stay out of the catalog listing.
            if (s.kind === 'core' || s.kind === 'sub') continue;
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

}
