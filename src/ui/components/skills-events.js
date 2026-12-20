// SkillsPanel — Content events and import actions.
// Methods are mixed into SkillsPanel.prototype (see utils/mixins.js).

import * as _sh from './skillsShared.js';
const { SKILL_MD_TEMPLATE } = _sh;

import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

export class SkillsEventsMethods {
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
