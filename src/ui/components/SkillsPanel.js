import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

import * as _sh from './skillsShared.js';
const { esc, errText, KIND_LABELS, KIND_ORDER, fmtBytes, fmtDate, avatarHue, SKILL_MD_TEMPLATE } = _sh;

// Feature modules: method classes mixed into SkillsPanel.prototype.
import { SkillsViewsMethods } from './skills-views.js';
import { SkillsCatalogMethods } from './skills-catalog.js';
import { SkillsEventsMethods } from './skills-events.js';
import { applyMixins } from '../../utils/mixins.js';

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

}

applyMixins(SkillsPanel, [
    SkillsViewsMethods,
    SkillsCatalogMethods,
    SkillsEventsMethods,
]);


export const skillsPanel = new SkillsPanel();
