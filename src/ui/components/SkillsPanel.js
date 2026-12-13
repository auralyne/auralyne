// SkillsPanel — skills management platform.
// Full-page overlay (same pattern as MarketplacePanel): stats, searchable
// grid, filters, skill detail, import wizard (ZIP / folder / SKILL.md),
// SKILL.md editor and resource file manager.
// All domain logic lives in Rust (skills module); this file is presentation
// + orchestration only.

import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const errText = (e) => {
    const d = describeError(e);
    return d.hint ? `${d.description} — ${d.hint}` : d.description;
};

const KIND_LABELS = { core: 'Core', main: 'Main', sub: 'Sub-skill' };
const KIND_ORDER = { core: 0, main: 1, sub: 2 };

function fmtBytes(bytes) {
    if (!bytes) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.min(sizes.length - 1, Math.floor(Math.log(bytes) / Math.log(k)));
    return `${(bytes / Math.pow(k, i)).toFixed(i ? 1 : 0)} ${sizes[i]}`;
}

function fmtDate(iso) {
    if (!iso) return '—';
    const d = new Date(iso);
    return isNaN(d) ? '—' : d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

// Deterministic pastel hue per skill id for the letter avatar.
function avatarHue(id) {
    let h = 0;
    for (const c of String(id)) h = (h * 31 + c.charCodeAt(0)) % 360;
    return h;
}

const SKILL_MD_TEMPLATE = `---
name: my-skill
description: What this skill does — shown to the AI for discovery.
version: 1.0.0
author: You
tags: [tag1, tag2]
---

# My Skill

Write the instructions the AI should follow when this skill is active.
Use clear sections: objectives, methodology, best practices, examples.
`;

export class SkillsPanel {
    constructor() {
        this.isOpen = false;
        this.skills = [];
        this.loading = false;
        this.error = null;

        // List state
        this.view = 'list';           // 'list' | 'detail' | 'import' | 'catalog'
        this.detail = null;           // SkillDetail
        this.detailLoading = false;
        this.search = '';
        this.kindFilter = 'all';      // all | core | main | sub | custom
        this.sort = 'name';           // name | updated | size
        this.fileViewer = null;       // { path, content, loading }
        this.fileEditor = null;       // { path, content } for new file
        this.mdEditor = null;         // { id, content, isNew }
        this._searchDebounce = null;

        // Import state
        this.import = {
            sessions: [],              // [{ token, candidates, source }]
            loading: false,
            installing: false,
            overwrite: false,
        };

        // Remote catalog state (skills-* GitHub releases — index +
        // descriptors cached locally, bundles downloaded on click only)
        this.catalog = {
            entries: [],
            status: null,
            loading: false,
            syncing: false,
            error: null,
            installing: {},            // id -> true while installing
            logos: {},                 // id -> data: URL
            search: '',
        };
    }

    // ---------- lifecycle ----------

    async init() {
        this.loadSkills().catch(() => {});
        // Native file drop (Tauri): dropped .zip/.md files or folders are
        // routed to the matching preview while the panel is open.
        if (window.__TAURI__?.event) {
            window.__TAURI__.event.listen('tauri://file-drop', (e) => {
                if (!this.isOpen) return;
                const p = e.payload;
                const paths = Array.isArray(p) ? p : (p?.paths || []);
                if (paths.length) this.previewPaths(paths);
            }).catch(() => {});
            // Background channel sync finished → refresh installed
            // skills and the remote catalog so the UI never shows
            // stale state after a silent startup sync.
            window.__TAURI__.event.listen('auralyne-content-sync', (e) => {
                if (e.payload?.channel !== 'skills') return;
                this.loadSkills().catch(() => {});
                this.loadCatalog().catch(() => {});
            }).catch(() => {});
        }
    }

    async open() {
        this.isOpen = true;
        const chatContainer = document.querySelector('.chat-container');
        if (chatContainer) chatContainer.classList.add('hidden');
        document.getElementById('app')?.classList.add('overlay-open');
        const page = document.getElementById('skills-page');
        if (page) {
            mountAppBackground(page);
            page.classList.remove('hidden');
        }
        await this.loadSkills();
        this.render();
    }

    close() {
        this.isOpen = false;
        const chatContainer = document.querySelector('.chat-container');
        const sidebar = document.querySelector('.sidebar');
        if (chatContainer) chatContainer.classList.remove('hidden');
        if (sidebar) sidebar.classList.remove('hidden');
        document.getElementById('app')?.classList.remove('overlay-open');
        document.getElementById('skills-page')?.classList.add('hidden');
        this.view = 'list';
        this.detail = null;
        this.import.sessions = [];
        this.mdEditor = null;
        this.fileViewer = null;
        this.fileEditor = null;
    }

    // ---------- data ----------

    async loadSkills() {
        this.loading = true;
        this.error = null;
        try {
            this.skills = await tauriClient.skillsList() || [];
        } catch (e) {
            this.error = e?.message || String(e);
            this.skills = [];
        } finally {
            this.loading = false;
            if (this.isOpen) this.render();
        }
    }

    async openDetail(id) {
        this.detailLoading = true;
        this.view = 'detail';
        this.render();
        try {
            this.detail = await tauriClient.skillsDetail(id);
        } catch (e) {
            notifications.error({ title: t('Skill not found'), description: String(e?.message || e) });
            this.view = 'list';
            this.detail = null;
        } finally {
            this.detailLoading = false;
            if (this.isOpen) this.render();
        }
    }

    backToList() {
        this.view = 'list';
        this.detail = null;
        this.fileViewer = null;
        this.fileEditor = null;
        this.mdEditor = null;
        this.render();
    }

    // ---------- filtering / sorting ----------

    filteredSkills() {
        const q = this.search.trim().toLowerCase();
        let list = this.skills.filter(s => {
            if (this.kindFilter === 'custom') {
                if (!s.custom) return false;
            } else if (this.kindFilter !== 'all' && s.kind !== this.kindFilter) {
                return false;
            }
            if (!q) return true;
            return [s.id, s.name, s.description, s.author, ...(s.tags || [])]
                .join(' ').toLowerCase().includes(q);
        });
        const by = {
            name: (a, b) => a.name.localeCompare(b.name),
            updated: (a, b) => String(b.updated_at).localeCompare(String(a.updated_at)),
            size: (a, b) => b.size_bytes - a.size_bytes,
        }[this.sort] || ((a, b) => a.name.localeCompare(b.name));
        return list.sort(by);
    }

    stats() {
        const s = this.skills;
        return {
            total: s.length,
            core: s.filter(x => x.kind === 'core').length,
            optional: s.filter(x => x.kind !== 'core').length,
            custom: s.filter(x => x.custom).length,
        };
    }

    // ---------- rendering ----------

    render() {
        const content = document.getElementById('skills-content');
        if (!content) return;
        if (this.view === 'detail') this.renderDetail(content);
        else if (this.view === 'import') this.renderImport(content);
        else if (this.view === 'catalog') this.renderCatalog(content);
        else this.renderList(content);
        this.bindContentEvents(content);
    }

    renderList(content) {
        const st = this.stats();
        const list = this.filteredSkills();
        const kinds = [...new Set(this.skills.map(s => s.kind))]
            .sort((a, b) => (KIND_ORDER[a] ?? 9) - (KIND_ORDER[b] ?? 9));

        content.innerHTML = `
            <div class="sk-stats">
                <div class="sk-stat"><strong>${st.total}</strong><span>${t('Skills')}</span></div>
                <div class="sk-stat"><strong>${st.core}</strong><span>${t('Core')}</span></div>
                <div class="sk-stat"><strong>${st.optional}</strong><span>${t('Optional')}</span></div>
                <div class="sk-stat"><strong>${st.custom}</strong><span>${t('Custom')}</span></div>
            </div>
            <div class="sk-toolbar">
                <div class="sk-search">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
                    <input type="text" id="sk-search" placeholder="${t('Search a skill…')}" value="${esc(this.search)}">
                </div>
                <select id="sk-kind" class="sk-select">
                    <option value="all" ${this.kindFilter === 'all' ? 'selected' : ''}>${t('All types')}</option>
                    ${kinds.map(k => `<option value="${k}" ${this.kindFilter === k ? 'selected' : ''}>${t(KIND_LABELS[k] || k)}</option>`).join('')}
                    <option value="custom" ${this.kindFilter === 'custom' ? 'selected' : ''}>${t('Custom')}</option>
                </select>
                <select id="sk-sort" class="sk-select">
                    <option value="name" ${this.sort === 'name' ? 'selected' : ''}>Nom</option>
                    <option value="updated" ${this.sort === 'updated' ? 'selected' : ''}>${t('Recently updated')}</option>
                    <option value="size" ${this.sort === 'size' ? 'selected' : ''}>${t('Size')}</option>
                </select>
                <div class="sk-toolbar-actions">
                    <button class="sk-btn" id="sk-catalog-btn">${t('Catalog')}</button>
                    <button class="sk-btn sk-btn-primary" id="sk-import-btn">${t('Import')}</button>
                    <button class="sk-btn" id="sk-new-btn">${t('New skill')}</button>
                    <button class="sk-btn sk-btn-icon" id="sk-rescan-btn" title="${t('Rescan')}">⟳</button>
                </div>
            </div>
            ${this.error ? `<div class="sk-error">${esc(errText(this.error))}</div>` : ''}
            ${this.loading ? `
                <div class="sk-grid">
                    ${[0, 1, 2, 3, 4, 5].map(() => `
                        <div class="aur-skel-card" style="height:170px">
                            <div style="display:flex;gap:10px;padding:14px 14px 0">
                                <div class="aur-skel aur-skel-avatar"></div>
                                <div style="flex:1;padding-top:4px">
                                    <div class="aur-skel aur-skel-line" style="width:55%"></div>
                                    <div class="aur-skel aur-skel-line short" style="width:35%;margin-top:6px"></div>
                                </div>
                            </div>
                            <div style="padding:12px 14px">
                                <div class="aur-skel aur-skel-line long"></div>
                                <div class="aur-skel aur-skel-line medium"></div>
                                <div class="aur-skel aur-skel-line short"></div>
                            </div>
                        </div>`).join('')}
                </div>` : ''}
            ${!this.loading && list.length === 0 ? `
                <div class="sk-empty">
                    <div class="sk-empty-icon">✦</div>
                    <p>${this.skills.length === 0 ? t('No skill installed.') : t('No skill matches the filters.')}</p>
                    ${this.skills.length === 0 ? `<button class="sk-btn sk-btn-primary" id="sk-empty-import">${t('Import a skill')}</button>` : ''}
                </div>` : ''}
            <div class="sk-grid">
                ${list.map(s => this.skillCard(s)).join('')}
            </div>`;
    }

    skillCard(s) {
        const hue = avatarHue(s.id);
        const letter = (s.name || s.id).trim().charAt(0).toUpperCase() || '?';
        const sub = s.subskills?.length ? `${s.subskills.length} sous-skill${s.subskills.length > 1 ? 's' : ''}` : '';
        return `
        <div class="sk-card ${s.enabled ? '' : 'sk-card-disabled'}" data-id="${esc(s.id)}">
            <div class="sk-card-top">
                <div class="sk-avatar" style="--sk-hue:${hue}">${esc(letter)}</div>
                <div class="sk-card-id">
                    <div class="sk-card-name">${esc(s.name || s.id)}</div>
                    <div class="sk-card-slug">${esc(s.id)}</div>
                </div>
                <div class="sk-card-badges">
                    <span class="sk-badge sk-badge-${s.kind}">${t(KIND_LABELS[s.kind] || s.kind)}</span>
                    ${s.custom ? `<span class="sk-badge sk-badge-custom">${t('Custom')}</span>` : ''}
                </div>
            </div>
            <p class="sk-card-desc">${esc(s.description || 'Aucune description.')}</p>
            <div class="sk-card-meta">
                ${s.author ? `<span>${esc(s.author)}</span>` : ''}
                ${s.version ? `<span>v${esc(s.version)}</span>` : ''}
                <span>${s.file_count} fichier${s.file_count > 1 ? 's' : ''}</span>
                <span>${fmtBytes(s.size_bytes)}</span>
                ${sub ? `<span>${sub}</span>` : ''}
            </div>
            ${s.tags?.length ? `<div class="sk-card-tags">${s.tags.slice(0, 5).map(t => `<span class="sk-tag">${esc(t)}</span>`).join('')}</div>` : ''}
            <div class="sk-card-foot">
                <label class="sk-switch" title="${s.enabled ? t('Disable') : t('Enable')}">
                    <input type="checkbox" data-enable="${esc(s.id)}" ${s.enabled ? 'checked' : ''}>
                    <span class="sk-switch-slider"></span>
                </label>
                <button class="sk-btn sk-btn-small" data-open="${esc(s.id)}">${t('Details')}</button>
            </div>
        </div>`;
    }

    renderDetail(content) {
        if (this.detailLoading || !this.detail) {
            content.innerHTML = `
                <button class="sk-back" id="sk-back">← ${t('Skills')}</button>
                ${this.detailLoading ? `
                    <div class="aur-skel-card" style="height:220px;margin-top:16px">
                        <div style="padding:20px">
                            <div class="aur-skel aur-skel-line" style="width:40%;height:18px"></div>
                            <div class="aur-skel aur-skel-line long" style="margin-top:18px"></div>
                            <div class="aur-skel aur-skel-line long"></div>
                            <div class="aur-skel aur-skel-line medium"></div>
                            <div class="aur-skel aur-skel-line short"></div>
                        </div>
                    </div>` : `<div class="sk-empty">${t('Skill not found.')}</div>`}`;
            return;
        }
        const d = this.detail;
        const s = d.summary || d;
        const subs = (s.subskills || []).map(id => this.skills.find(x => x.id === id)).filter(Boolean);
        const files = d.files || [];

        content.innerHTML = `
            <button class="sk-back" id="sk-back">← ${t('All skills')}</button>
            <div class="sk-detail">
                <div class="sk-detail-head">
                    <div class="sk-avatar sk-avatar-lg" style="--sk-hue:${avatarHue(s.id)}">${esc((s.name || s.id).trim().charAt(0).toUpperCase())}</div>
                    <div class="sk-detail-title">
                        <h2>${esc(s.name || s.id)}</h2>
                        <div class="sk-detail-slug">${esc(s.id)}</div>
                        <div class="sk-detail-badges">
                            <span class="sk-badge sk-badge-${s.kind}">${t(KIND_LABELS[s.kind] || s.kind)}</span>
                            ${s.custom ? `<span class="sk-badge sk-badge-custom">${t('Custom')}</span>` : ''}
                            ${s.parent_id ? `<span class="sk-badge">↳ ${esc(s.parent_id)}</span>` : ''}
                        </div>
                    </div>
                    <label class="sk-switch sk-switch-lg" title="${s.enabled ? t('Disable') : t('Enable')}">
                        <input type="checkbox" id="sk-detail-enable" ${s.enabled ? 'checked' : ''}>
                        <span class="sk-switch-slider"></span>
                    </label>
                </div>

                <div class="sk-detail-actions">
                    <button class="sk-btn sk-btn-primary" id="sk-edit-md">${t('Edit SKILL.md')}</button>
                    <button class="sk-btn" id="sk-export">${t('Export (.zip)')}</button>
                    <button class="sk-btn" id="sk-reveal">${t('Open folder')}</button>
                    ${s.kind !== 'core' ? `<button class="sk-btn sk-btn-danger" id="sk-delete">${t('Delete')}</button>` : ''}
                </div>

                <div class="sk-detail-grid">
                    <section class="sk-panel">
                        <h3>${t('Description')}</h3>
                        <p>${esc(s.description || '—')}</p>
                        <h3>${t('Instructions')}</h3>
                        <pre class="sk-body">${esc((d.body || '').slice(0, 4000))}${(d.body || '').length > 4000 ? '\n…' : ''}</pre>
                    </section>
                    <section class="sk-panel">
                        <h3>${t('Information')}</h3>
                        <dl class="sk-meta-list">
                            <div><dt>${t('Author')}</dt><dd>${esc(s.author || '—')}</dd></div>
                            <div><dt>${t('Version')}</dt><dd>${esc(s.version || '—')}</dd></div>
                            <div><dt>${t('Type')}</dt><dd>${t(KIND_LABELS[s.kind] || s.kind)}</dd></div>
                            <div><dt>${t('Files')}</dt><dd>${s.file_count}</dd></div>
                            <div><dt>${t('Size')}</dt><dd>${fmtBytes(s.size_bytes)}</dd></div>
                            <div><dt>${t('Updated')}</dt><dd>${fmtDate(s.updated_at)}</dd></div>
                            ${s.tags?.length ? `<div><dt>${t('Tags')}</dt><dd>${s.tags.map(t => `<span class="sk-tag">${esc(t)}</span>`).join(' ')}</dd></div>` : ''}
                        </dl>
                        ${subs.length ? `
                            <h3>${t('Sub-skills')}</h3>
                            <div class="sk-subskills">
                                ${subs.map(sub => `
                                    <button class="sk-subskill" data-open="${esc(sub.id)}">
                                        <span class="sk-subskill-name">${esc(sub.name || sub.id)}</span>
                                        <span class="sk-subskill-desc">${esc((sub.description || '').slice(0, 80))}</span>
                                    </button>`).join('')}
                            </div>` : ''}
                    </section>
                </div>

                <section class="sk-panel">
                    <div class="sk-panel-head">
                        <h3>${t('Files')} <span class="sk-count">${files.length}</span></h3>
                        <button class="sk-btn sk-btn-small" id="sk-add-file">+ ${t('Add a file')}</button>
                    </div>
                    <div class="sk-files">
                        ${files.map(f => `
                            <div class="sk-file" data-file="${esc(f)}">
                                <span class="sk-file-icon">${f.toLowerCase().endsWith('.md') ? '📄' : '📎'}</span>
                                <span class="sk-file-name">${esc(f)}</span>
                                <button class="sk-file-view" data-view="${esc(f)}">${t('View')}</button>
                                ${f.toLowerCase() !== 'skill.md' ? `<button class="sk-file-del" data-del="${esc(f)}" title="${t('Delete')}">×</button>` : ''}
                            </div>`).join('')}
                    </div>
                </section>
            </div>
            ${this.renderModals()}`;
    }

    renderModals() {
        let html = '';
        // File viewer modal
        if (this.fileViewer) {
            html += `
            <div class="sk-modal-overlay" data-backdrop="fileviewer">
                <div class="sk-modal">
                    <div class="sk-modal-head">
                        <span class="sk-modal-title">${esc(this.fileViewer.path)}</span>
                        <button class="sk-modal-x" data-close="fileviewer">×</button>
                    </div>
                    <pre class="sk-modal-body">${this.fileViewer.loading ? 'Chargement…' : esc(this.fileViewer.content || '')}</pre>
                </div>
            </div>`;
        }
        // New file editor modal
        if (this.fileEditor) {
            html += `
            <div class="sk-modal-overlay" data-backdrop="fileeditor">
                <div class="sk-modal sk-modal-wide">
                    <div class="sk-modal-head">
                        <span class="sk-modal-title">${t('New file')}</span>
                        <button class="sk-modal-x" data-close="fileeditor">×</button>
                    </div>
                    <div class="sk-modal-body sk-modal-form">
                        <input type="text" id="sk-newfile-path" placeholder="references/guide.md" value="${esc(this.fileEditor.path || '')}">
                        <textarea id="sk-newfile-content" rows="12" placeholder="${t('File content…')}">${esc(this.fileEditor.content || '')}</textarea>
                        <div class="sk-modal-actions">
                            <button class="sk-btn" data-close="fileeditor">${t('Cancel')}</button>
                            <button class="sk-btn sk-btn-primary" id="sk-save-file">${t('Save')}</button>
                        </div>
                    </div>
                </div>
            </div>`;
        }
        // SKILL.md editor modal
        if (this.mdEditor) {
            html += `
            <div class="sk-modal-overlay" data-backdrop="mdeditor">
                <div class="sk-modal sk-modal-wide">
                    <div class="sk-modal-head">
                        <span class="sk-modal-title">${this.mdEditor.isNew ? 'Nouveau skill' : 'SKILL.md — ' + esc(this.mdEditor.id)}</span>
                        <button class="sk-modal-x" data-close="mdeditor">×</button>
                    </div>
                    <div class="sk-modal-body sk-modal-form">
                        ${this.mdEditor.isNew ? `
                            <input type="text" id="sk-new-id" placeholder="${t('skill-id (or parent/sub-skill)')}" value="${esc(this.mdEditor.id || '')}">` : ''}
                        <textarea id="sk-md-content" rows="18" spellcheck="false">${esc(this.mdEditor.content || '')}</textarea>
                        <div class="sk-modal-actions">
                            <button class="sk-btn" data-close="mdeditor">${t('Cancel')}</button>
                            <button class="sk-btn sk-btn-primary" id="sk-save-md">${this.mdEditor.isNew ? t('Create') : t('Save')}</button>
                        </div>
                    </div>
                </div>
            </div>`;
        }
        return html;
    }

    renderImport(content) {
        const sessions = this.import.sessions;
        const allCandidates = sessions.flatMap(s => s.candidates.map(c => ({ ...c, session: s })));
        const hasErrors = allCandidates.some(c => (c.errors || []).length > 0);

        content.innerHTML = `
            <button class="sk-back" id="sk-back">← ${t('All skills')}</button>
            <div class="sk-import">
                <h2>${t('Import skills')}</h2>
                <p class="sk-import-hint">${t('Accepted: .zip archives, SKILL.md files, or a folder containing SKILL.md files.')}</p>
                <div class="sk-import-sources">
                    <button class="sk-btn sk-btn-primary" id="sk-pick-files">${t('Files (.zip / .md)')}</button>
                    <button class="sk-btn" id="sk-pick-folder">${t('Folder')}</button>
                    <span class="sk-import-or">${t('or drag & drop here')}</span>
                </div>
                ${this.import.loading ? `<div class="sk-empty">${t('Analyzing…')}</div>` : ''}
                ${allCandidates.length === 0 && !this.import.loading ? `<div class="sk-empty">${t('No skill to import yet.')}</div>` : ''}
                ${allCandidates.map(c => this.candidateCard(c)).join('')}
                ${allCandidates.length > 0 ? `
                    <label class="sk-overwrite">
                        <input type="checkbox" id="sk-overwrite" ${this.import.overwrite ? 'checked' : ''}>
                        Remplacer les skills existants en conflit
                    </label>
                    <div class="sk-modal-actions sk-import-actions">
                        <button class="sk-btn" id="sk-import-cancel">${t('Cancel')}</button>
                        <button class="sk-btn sk-btn-primary" id="sk-import-install" ${hasErrors || this.import.installing ? 'disabled' : ''}>
                            ${this.import.installing ? 'Installation…' : `Installer ${allCandidates.filter(c => !(c.errors || []).length).length} skill(s)`}
                        </button>
                    </div>` : ''}
            </div>`;
    }

    candidateCard(c) {
        const ok = (c.errors || []).length === 0;
        const exists = this.skills.some(s => s.id === c.id);
        return `
        <div class="sk-candidate ${ok ? '' : 'sk-candidate-error'}">
            <div class="sk-candidate-head">
                <div>
                    <div class="sk-candidate-name">${esc(c.name || c.id || '(sans nom)')}</div>
                    <div class="sk-candidate-id">${esc(c.id || '—')}${exists ? ` · <em>${t('already exists')}</em>` : ''}</div>
                </div>
                <span class="sk-badge ${ok ? 'sk-badge-main' : 'sk-badge-core'}">${ok ? 'Valide' : 'Erreur'}</span>
            </div>
            ${c.description ? `<p class="sk-candidate-desc">${esc(c.description)}</p>` : ''}
            <div class="sk-candidate-meta">
                ${c.author ? `<span>${esc(c.author)}</span>` : ''}
                ${c.version ? `<span>v${esc(c.version)}</span>` : ''}
                <span>${c.files?.length || 0} fichiers</span>
                <span>${fmtBytes(c.size_bytes)}</span>
                ${(c.subskills || []).length ? `<span>${c.subskills.length} sous-skills : ${c.subskills.map(esc).join(', ')}</span>` : ''}
            </div>
            ${(c.tags || []).length ? `<div class="sk-card-tags">${c.tags.map(t => `<span class="sk-tag">${esc(t)}</span>`).join('')}</div>` : ''}
            ${(c.errors || []).length ? `<ul class="sk-issues sk-issues-error">${c.errors.map(e => `<li>${esc(e)}</li>`).join('')}</ul>` : ''}
            ${(c.warnings || []).length ? `<ul class="sk-issues sk-issues-warn">${c.warnings.map(w => `<li>${esc(w)}</li>`).join('')}</ul>` : ''}
            <details class="sk-candidate-files">
                <summary>Arborescence (${(c.files || []).length})</summary>
                <ul>${(c.files || []).slice(0, 200).map(f => `<li>${esc(f)}</li>`).join('')}</ul>
            </details>
        </div>`;
    }

    // ---------- remote catalog ----------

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

    bindContentEvents(root) {
        const on = (sel, fn) => root.querySelectorAll(sel).forEach(el => el.addEventListener('click', fn));

        const closeModal = (which) => {
            if (which === 'fileviewer') this.fileViewer = null;
            else if (which === 'fileeditor') this.fileEditor = null;
            else if (which === 'mdeditor') this.mdEditor = null;
            this.render();
        };

        // Backdrop click closes; clicks inside the modal do not.
        on('[data-backdrop]', (e) => {
            const bd = e.target.closest('[data-backdrop]');
            if (bd && e.target === bd) closeModal(bd.dataset.backdrop);
        });
        on('[data-close]', (e) => {
            const el = e.target.closest('[data-close]');
            if (el) closeModal(el.dataset.close);
        });
        on('#sk-back', () => this.backToList());

        const search = root.querySelector('#sk-search');
        if (search) {
            search.addEventListener('input', () => {
                clearTimeout(this._searchDebounce);
                this._searchDebounce = setTimeout(() => {
                    this.search = search.value;
                    this.render();
                    const el = document.getElementById('sk-search');
                    if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); }
                }, 200);
            });
        }
        const kind = root.querySelector('#sk-kind');
        if (kind) kind.addEventListener('change', () => { this.kindFilter = kind.value; this.render(); });
        const sort = root.querySelector('#sk-sort');
        if (sort) sort.addEventListener('change', () => { this.sort = sort.value; this.render(); });

        on('#sk-import-btn, #sk-empty-import', () => { this.view = 'import'; this.render(); });
        on('#sk-catalog-btn', () => {
            this.view = 'catalog';
            this.render();
            // Always reload on entry — install states may have changed
            // since the last visit (background sync, other installs).
            if (!this.catalog.loading) this.loadCatalog();
        });
        on('#sk-new-btn', () => { this.mdEditor = { id: '', content: SKILL_MD_TEMPLATE, isNew: true }; this.render(); });
        on('#sk-rescan-btn', async (e) => {
            e.target.textContent = '…';
            try { await tauriClient.skillsRescan(); } catch {}
            await this.loadSkills();
        });

        // Skill cards
        on('[data-open]', (e) => {
            const btn = e.target.closest('[data-open]');
            if (btn) this.openDetail(btn.dataset.open);
        });
        root.querySelectorAll('[data-enable]').forEach(el => {
            el.addEventListener('change', async (e) => {
                const id = e.target.dataset.enable;
                try {
                    await tauriClient.skillsSetEnabled(id, e.target.checked);
                    const s = this.skills.find(x => x.id === id);
                    if (s) s.enabled = e.target.checked;
                    notifications.success({ title: e.target.checked ? t('Skill enabled') : t('Skill disabled'), description: id });
                } catch (err) {
                    e.target.checked = !e.target.checked;
                    notifications.error({ title: t('Error'), description: String(err?.message || err) });
                }
            });
        });

        // Detail actions
        const detail = this.detail?.summary || this.detail;
        if (detail) {
            const enable = root.querySelector('#sk-detail-enable');
            if (enable) enable.addEventListener('change', async (e) => {
                try {
                    await tauriClient.skillsSetEnabled(detail.id, e.target.checked);
                    detail.enabled = e.target.checked;
                    const s = this.skills.find(x => x.id === detail.id);
                    if (s) s.enabled = e.target.checked;
                } catch (err) {
                    e.target.checked = !e.target.checked;
                    notifications.error({ title: t('Error'), description: String(err?.message || err) });
                }
            });
            on('#sk-edit-md', () => {
                this.mdEditor = { id: detail.id, content: this.detail.content || '', isNew: false };
                this.render();
            });
            on('#sk-export', async () => {
                try {
                    const p = await tauriClient.skillsExport(detail.id);
                    notifications.success({ title: t('Exported'), description: p, duration: 6000 });
                } catch (err) {
                    notifications.error({ title: t('Export failed'), description: String(err?.message || err) });
                }
            });
            on('#sk-reveal', async () => {
                try { await tauriClient.skillsReveal(detail.id); }
                catch (err) { notifications.error({ title: t('Error'), description: String(err?.message || err) }); }
            });
            on('#sk-delete', async () => {
                const ok = window.confirm(t('Delete skill “{name}”?\nIt will be moved to the internal trash.', { name: detail.name || detail.id }));
                if (!ok) return;
                try {
                    await tauriClient.skillsDelete(detail.id);
                    notifications.success({ title: t('Skill deleted'), description: detail.id });
                    await this.loadSkills();
                    this.backToList();
                } catch (err) {
                    notifications.error({ title: t('Delete failed'), description: String(err?.message || err) });
                }
            });
            // Files
            on('[data-view]', async (e) => {
                const btn = e.target.closest('[data-view]');
                if (!btn) return;
                const path = btn.dataset.view;
                this.fileViewer = { path, content: '', loading: true };
                this.render();
                try {
                    const content = await tauriClient.skillsReadFile(detail.id, path);
                    this.fileViewer = { path, content, loading: false };
                } catch (err) {
                    this.fileViewer = { path, content: `Erreur: ${err?.message || err}`, loading: false };
                }
                if (this.isOpen) this.render();
            });
            on('[data-del]', async (e) => {
                const btn = e.target.closest('[data-del]');
                if (!btn) return;
                const path = btn.dataset.del;
                if (!window.confirm(t('Delete “{path}”?', { path }))) return;
                try {
                    await tauriClient.skillsDeleteFile(detail.id, path);
                    notifications.success({ title: t('File deleted'), description: path });
                    this.detail = await tauriClient.skillsDetail(detail.id);
                    this.render();
                } catch (err) {
                    notifications.error({ title: t('Error'), description: String(err?.message || err) });
                }
            });
            on('#sk-add-file', () => {
                this.fileEditor = { path: '', content: '' };
                this.render();
            });
            on('#sk-save-file', async () => {
                const path = document.getElementById('sk-newfile-path')?.value.trim();
                const content = document.getElementById('sk-newfile-content')?.value || '';
                if (!path) { notifications.warning({ title: t('Path required') }); return; }
                try {
                    await tauriClient.skillsWriteFile(detail.id, path, content);
                    notifications.success({ title: t('File saved'), description: path });
                    this.fileEditor = null;
                    this.detail = await tauriClient.skillsDetail(detail.id);
                    await this.loadSkills();
                    this.render();
                } catch (err) {
                    notifications.error({ title: t('Error'), description: String(err?.message || err) });
                }
            });
        }

        // SKILL.md editor save
        on('#sk-save-md', async () => {
            const editor = this.mdEditor;
            if (!editor) return;
            const content = document.getElementById('sk-md-content')?.value || '';
            try {
                if (editor.isNew) {
                    const id = document.getElementById('sk-new-id')?.value.trim();
                    if (!id) { notifications.warning({ title: t('ID required') }); return; }
                    await tauriClient.skillsCreate(id, content);
                    notifications.success({ title: t('Skill created'), description: id });
                } else {
                    await tauriClient.skillsUpdate(editor.id, content);
                    notifications.success({ title: t('SKILL.md saved'), description: editor.id });
                }
                this.mdEditor = null;
                await this.loadSkills();
                if (this.view === 'detail' && this.detail) {
                    this.detail = await tauriClient.skillsDetail(this.detail.summary?.id || this.detail.id);
                }
                this.render();
            } catch (err) {
                notifications.error({ title: t('Save failed'), description: String(err?.message || err) });
            }
        });

        // Import view
        if (this.view === 'import') {
            on('#sk-pick-files', () => this.pickImportFiles());
            on('#sk-pick-folder', () => this.pickImportFolder());
            on('#sk-import-cancel', () => this.cancelImport());
            on('#sk-import-install', () => this.installImport());
            const ow = root.querySelector('#sk-overwrite');
            if (ow) ow.addEventListener('change', () => { this.import.overwrite = ow.checked; });
        }

        // Catalog view
        if (this.view === 'catalog') {
            const catSearch = root.querySelector('#sk-cat-search');
            if (catSearch) {
                catSearch.addEventListener('input', () => {
                    this.catalog.search = catSearch.value;
                    this.render();
                    const el = document.getElementById('sk-cat-search');
                    if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); }
                });
            }
            on('#sk-cat-sync', () => this.syncCatalog());
            on('[data-cat-install]', (e) => {
                const btn = e.target.closest('[data-cat-install]');
                if (!btn || btn.disabled) return;
                this.installCatalogSkill(btn.dataset.catInstall, btn.dataset.catUpdate === '1');
            });
        }
    }

    // ---------- import ----------

    async pickImportFiles() {
        try {
            const paths = await tauriClient.skillsPickFiles();
            if (!paths?.length) return;
            await this.previewPaths(paths);
        } catch (err) {
            notifications.error({ title: t('Import failed'), description: String(err?.message || err) });
        }
    }

    async pickImportFolder() {
        try {
            const path = await tauriClient.skillsPickFolder();
            if (!path) return;
            await this.previewPaths([path]);
        } catch (err) {
            notifications.error({ title: t('Import failed'), description: String(err?.message || err) });
        }
    }

    async previewPaths(paths) {
        this.import.loading = true;
        this.render();
        try {
            for (const p of paths) {
                const lower = p.toLowerCase();
                let preview;
                if (lower.endsWith('.zip')) preview = await tauriClient.skillsImportPreviewZip(p);
                else if (lower.endsWith('.md')) preview = await tauriClient.skillsImportPreviewMd(p);
                else preview = await tauriClient.skillsImportPreviewFolder(p);
                if (preview?.candidates?.length) {
                    this.import.sessions.push({ token: preview.token, candidates: preview.candidates, source: p });
                } else {
                    notifications.warning({ title: t('No skill found'), description: p });
                }
            }
        } catch (err) {
            notifications.error({ title: t('Analysis failed'), description: String(err?.message || err) });
        } finally {
            this.import.loading = false;
            this.render();
        }
    }

    async installImport() {
        const sessions = this.import.sessions.filter(s => s.candidates.some(c => !(c.errors || []).length));
        if (!sessions.length) return;
        this.import.installing = true;
        this.render();
        const installed = [];
        const failed = [];
        for (const s of sessions) {
            try {
                const ids = await tauriClient.skillsInstall(s.token, this.import.overwrite);
                installed.push(...(ids || []));
            } catch (e) {
                failed.push(`${s.source}: ${e?.message || e}`);
            }
        }
        this.import.installing = false;
        if (installed.length) {
            notifications.success({ title: t('{n} skill(s) installed', { n: installed.length }), description: installed.join(', ') });
        }
        failed.forEach(f => notifications.error({ title: t('Partial install'), description: f, duration: 8000 }));
        this.import.sessions = [];
        await this.loadSkills();
        this.view = 'list';
        this.render();
    }

    async cancelImport() {
        const sessions = this.import.sessions;
        this.import.sessions = [];
        this.render();
        for (const s of sessions) {
            try { await tauriClient.skillsDiscard(s.token); } catch {}
        }
        if (this.view === 'import') this.view = 'list';
        this.render();
    }
}

export const skillsPanel = new SkillsPanel();
