// MarketplacePanel — Plugin preview and per-item actions.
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

export class MpPluginDetailMethods {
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
                        <p class="mp-plugin-note">${c.file_count || 0} ${t(c.file_count > 1 ? 'files' : 'file')} · ${(c.subskills || []).length} ${t((c.subskills || []).length > 1 ? 'sub-skills' : 'sub-skill')}</p>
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

    // ----- extension detail overlay -----

    openExtDetail(id) {
        this.extDetailId = id;
        this.renderOverlays();
    }

    closeExtDetail() {
        this.extDetailId = null;
        this.renderOverlays();
    }

    // Full extension panel: description, metadata, permissions, MCP
    // tools — and every management action (the catalog rows stay clean).
    extDetailHTML() {
        const id = this.extDetailId;
        if (!id) return '';
        const e = this.findExtEntry(id);
        if (!e) return '';
        const p = this.plugins;
        const inst = this.extInstFor(e);
        const installed = !!(e.installed || inst);
        const instObj = installed ? (inst || { enabled: true }) : null;
        const kindLabel = t({ tool: 'Tool', skill: 'Skill', pack: 'Pack', mcp: 'MCP', extension: 'Extension' }[e.kind] || e.kind);
        const ver = e.version ? `v${esc(e.version)}` : '';
        const st = e.kind === 'mcp' ? p.status?.[e.id] : null;
        const tools = st?.tools || [];
        const est = this.extTokenEstimate(e);
        const metaBits = [
            kindLabel,
            ver,
            e.author ? t('by {a}', { a: esc(e.author) }) : '',
            e.source_label ? esc(e.source_label) : '',
            est ? `≈ +${this.fmtTokens(est)} ${t('tokens')}/msg` : '',
        ].filter(Boolean).join(' · ');
        const permList = (e.permissions || []).length
            ? `<div class="mp-ext-detail-block"><h4>${t('Permissions')}</h4><p>${e.permissions.map(x => esc(x)).join(' · ')}</p></div>` : '';
        const toolsBlock = tools.length
            ? `<div class="mp-ext-detail-block"><h4>${t('Tools')} (${tools.length})</h4>
                <div class="mp-ext-detail-tools">${tools.map(tl => `<span class="mp-chip">${esc(tl?.name || tl)}</span>`).join('')}</div></div>` : '';
        const subBlock = (e.subskills || []).length
            ? `<div class="mp-ext-detail-block"><h4>${t('Includes')}</h4><p>${e.subskills.map(esc).join(' · ')}</p></div>` : '';
        const depsBlock = (e.depends_on || []).length
            ? `<div class="mp-ext-detail-block"><h4>${t('Requires')}</h4><p>${e.depends_on.map(esc).join(' · ')}</p></div>` : '';
        const updateBadge = e.update_available ? ` <span class="mp-chip mp-chip-quant">${t('Update available')}</span>` : '';
        return `<div class="mp-overlay" data-action="ext-detail-close">
            <div class="mp-detail mp-ext-detail" onclick="event.stopPropagation()">
                <div class="mp-detail-head">
                    <div class="mp-detail-title-wrap">
                        ${this.pluginArtHTML(e)}
                        <div>
                            <h2>${esc(e.name)}${updateBadge}</h2>
                            <span class="mp-card-publisher">${metaBits}</span>
                        </div>
                    </div>
                    <button class="mp-icon-btn" data-action="ext-detail-close">${icon('x')}</button>
                </div>
                ${this.extStatusTag(e, instObj) ? `<div class="mp-ext-detail-status">${this.extStatusTag(e, instObj)}</div>` : ''}
                <div class="mp-detail-body">
                    <div class="mp-ext-detail-block"><h4>${t('About')}</h4><p>${esc(e.description || '—')}</p></div>
                    ${permList}${toolsBlock}${subBlock}${depsBlock}
                    ${e.website ? `<div class="mp-ext-detail-block"><h4>${t('Links')}</h4><p><a class="mp-link" href="${esc(e.website)}" target="_blank" rel="noopener">${esc(e.website)} ${icon('arrowUpRight')}</a></p></div>` : ''}
                </div>
                <div class="mp-detail-foot mp-ext-detail-foot">
                    <div class="mp-ext-detail-foot-left">${this.extFootLeft(e, instObj)}</div>
                    <div class="mp-ext-detail-foot-right">${this.extFootRight(e, instObj)}</div>
                </div>
            </div>
        </div>`;
    }

}
