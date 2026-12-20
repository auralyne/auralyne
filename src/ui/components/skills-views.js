// SkillsPanel — List, detail, modals and import views.
// Methods are mixed into SkillsPanel.prototype (see utils/mixins.js).

import * as _sh from './skillsShared.js';
const { esc, errText, KIND_LABELS, KIND_ORDER, fmtBytes, fmtDate, avatarHue } = _sh;

import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

export class SkillsViewsMethods {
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
            <p class="sk-card-desc">${esc(s.description || t('No description.'))}</p>
            <div class="sk-card-meta">
                ${s.author ? `<span>${esc(s.author)}</span>` : ''}
                ${s.version ? `<span>v${esc(s.version)}</span>` : ''}
                <span>${s.file_count} ${t(s.file_count > 1 ? 'files' : 'file')}</span>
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
                    <pre class="sk-modal-body">${this.fileViewer.loading ? t('Loading…') : esc(this.fileViewer.content || '')}</pre>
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
                    <div class="sk-candidate-name">${esc(c.name || c.id || t('(unnamed)'))}</div>
                    <div class="sk-candidate-id">${esc(c.id || '—')}${exists ? ` · <em>${t('already exists')}</em>` : ''}</div>
                </div>
                <span class="sk-badge ${ok ? 'sk-badge-main' : 'sk-badge-core'}">${ok ? t('Valid') : t('Error')}</span>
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

}
