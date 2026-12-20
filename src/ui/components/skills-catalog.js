// SkillsPanel — Remote catalog load and cards.
// Methods are mixed into SkillsPanel.prototype (see utils/mixins.js).

import * as _sh from './skillsShared.js';
const { esc, errText, fmtBytes, fmtDate, avatarHue } = _sh;

import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

export class SkillsCatalogMethods {
    async loadCatalog() {
        this.catalog.loading = true;
        this.catalog.error = null;
        try {
            const [entries, status] = await Promise.all([
                tauriClient.skillsCatalogList(),
                tauriClient.skillsCatalogStatus(),
            ]);
            this.catalog.entries = entries || [];
            this.catalog.status = status || null;
            // First run with no cache: pull the catalog once automatically.
            if (status?.source === 'empty' && !this.catalog._autoSynced) {
                this.catalog._autoSynced = true;
                await this.syncCatalog();
                return;
            }
            this.loadCatalogLogos();
        } catch (e) {
            this.catalog.error = e?.message || String(e);
        } finally {
            this.catalog.loading = false;
            if (this.isOpen && this.view === 'catalog') this.render();
        }
    }

    async syncCatalog() {
        this.catalog.syncing = true;
        this.render();
        try {
            const status = await tauriClient.skillsCatalogSync();
            this.catalog.status = status || null;
            const [entries] = await Promise.all([tauriClient.skillsCatalogList()]);
            this.catalog.entries = entries || [];
            this.catalog.logos = {};
            notifications.success({
                title: t('Catalog updated'),
                description: status?.version ? `v${status.version} — ${status.count} skill(s)` : '',
            });
            this.loadCatalogLogos();
        } catch (e) {
            notifications.error({ title: t('Catalog sync failed'), description: String(e?.message || e) });
        } finally {
            this.catalog.syncing = false;
            if (this.isOpen && this.view === 'catalog') this.render();
        }
    }

    async loadCatalogLogos() {
        const pending = this.catalog.entries
            .filter(e => e.logo && !this.catalog.logos[e.id])
            .map(e => e.id);
        const CONCURRENCY = 6;
        const queue = [...pending];
        const workers = Array.from({ length: Math.min(CONCURRENCY, queue.length) }, async () => {
            while (queue.length) {
                const id = queue.shift();
                const entry = this.catalog.entries.find(e => e.id === id);
                if (!entry) continue;
                try {
                    const url = await tauriClient.skillsCatalogMedia(entry.logo);
                    this.catalog.logos[id] = url;
                } catch { /* letter avatar fallback */ }
            }
        });
        await Promise.all(workers);
        if (this.isOpen && this.view === 'catalog') this.render();
    }

    async installCatalogSkill(id, isUpdate) {
        if (this.catalog.installing[id]) return;
        this.catalog.installing[id] = true;
        this.render();
        try {
            const ids = await tauriClient.skillsCatalogInstall(id, isUpdate);
            notifications.success({
                title: isUpdate ? t('Skill updated') : t('Skill installed'),
                description: (ids || []).join(', '),
            });
            await Promise.all([this.loadSkills(), this.loadCatalog()]);
        } catch (e) {
            notifications.error({ title: t('Install failed'), description: String(e?.message || e), duration: 8000 });
        } finally {
            delete this.catalog.installing[id];
            if (this.isOpen && this.view === 'catalog') this.render();
        }
    }

    filteredCatalog() {
        const q = this.catalog.search.trim().toLowerCase();
        if (!q) return this.catalog.entries;
        return this.catalog.entries.filter(e =>
            [e.id, e.name, e.description, e.author, e.category, ...(e.tags || [])]
                .join(' ').toLowerCase().includes(q));
    }

    renderCatalog(content) {
        const c = this.catalog;
        const st = c.status;
        const list = this.filteredCatalog();
        const statusLine = st?.source === 'remote'
            ? `v${esc(st.version || '?')} · ${st.count} skill(s) · ${t('synced')} ${fmtDate(st.last_sync)}`
            : st?.source === 'cache'
                ? `${t('Offline cache')} · v${esc(st.version || '?')} · ${fmtDate(st.last_sync)}`
                : t('No catalog synced yet.');

        content.innerHTML = `
            <button class="sk-back" id="sk-back">← ${t('All skills')}</button>
            <div class="sk-catalog">
                <div class="sk-catalog-head">
                    <div>
                        <h2>${t('Skill catalog')}</h2>
                        <p class="sk-import-hint">${statusLine}</p>
                    </div>
                    <div class="sk-toolbar-actions">
                        <div class="sk-search">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
                            <input type="text" id="sk-cat-search" placeholder="${t('Search…')}" value="${esc(c.search)}">
                        </div>
                        <button class="sk-btn" id="sk-cat-sync" ${c.syncing ? 'disabled' : ''}>
                            ${c.syncing ? '…' : '⟳ ' + t('Sync')}
                        </button>
                    </div>
                </div>
                ${c.error ? `<div class="sk-error">${esc(errText(c.error))}</div>` : ''}
                ${c.loading ? `<div class="sk-empty">${t('Loading catalog…')}</div>` : ''}
                ${!c.loading && list.length === 0 && !c.error ? `<div class="sk-empty">${t('No skill in the catalog.')}</div>` : ''}
                <div class="sk-grid">
                    ${list.map(e => this.catalogCard(e)).join('')}
                </div>
            </div>`;
    }

    catalogCard(e) {
        const logo = this.catalog.logos[e.id];
        const hue = avatarHue(e.id);
        const letter = (e.name || e.id).trim().charAt(0).toUpperCase() || '?';
        const installing = !!this.catalog.installing[e.id];
        const subs = (e.subskills || []).length ? `${e.subskills.length} sous-skill${e.subskills.length > 1 ? 's' : ''}` : '';
        let action;
        if (installing) {
            action = `<button class="sk-btn sk-btn-small" disabled>…</button>`;
        } else if (e.update_available) {
            action = `<button class="sk-btn sk-btn-small sk-btn-primary" data-cat-install="${esc(e.id)}" data-cat-update="1">${t('Update')}</button>`;
        } else if (e.installed) {
            action = `<span class="sk-badge sk-badge-main">${t('Installed')}</span>`;
        } else {
            action = `<button class="sk-btn sk-btn-small sk-btn-primary" data-cat-install="${esc(e.id)}" data-cat-update="0">${t('Download')}</button>`;
        }
        return `
        <div class="sk-card">
            <div class="sk-card-top">
                ${logo
                    ? `<img class="sk-avatar sk-avatar-img" src="${logo}" alt="">`
                    : `<div class="sk-avatar" style="--sk-hue:${hue}">${esc(letter)}</div>`}
                <div class="sk-card-id">
                    <div class="sk-card-name">${esc(e.name || e.id)}</div>
                    <div class="sk-card-slug">${esc(e.id)}</div>
                </div>
                <div class="sk-card-badges">
                    ${e.category ? `<span class="sk-badge">${esc(e.category)}</span>` : ''}
                    ${action}
                </div>
            </div>
            <p class="sk-card-desc">${esc(e.description || '—')}</p>
            <div class="sk-card-meta">
                ${e.author ? `<span>${esc(e.author)}</span>` : ''}
                ${e.version ? `<span>v${esc(e.version)}</span>` : ''}
                ${e.source?.size_bytes ? `<span>${fmtBytes(e.source.size_bytes)}</span>` : ''}
                ${subs ? `<span>${subs}</span>` : ''}
                ${e.installed_version ? `<span>${t('installed')}: v${esc(e.installed_version)}</span>` : ''}
            </div>
            ${e.tags?.length ? `<div class="sk-card-tags">${e.tags.slice(0, 5).map(t => `<span class="sk-tag">${esc(t)}</span>`).join('')}</div>` : ''}
        </div>`;
    }

    // ---------- events ----------

}
