// AuralyneApp — Conversation loading, workspaces, workspace modal, menus.
// Methods are mixed into AuralyneApp.prototype (see mixins.js).

import { conversationService } from '../services/conversation/ConversationService.js';
import { workspaceService } from '../services/workspace/WorkspaceService.js';
import { messageService } from '../services/message/MessageService.js';
import { modelService } from '../services/model/ModelService.js';
import { providerService } from '../services/provider/ProviderService.js';
import { attachmentService } from '../services/attachment/AttachmentService.js';
import { settingsPanel } from '../ui/components/SettingsPanel.js';
import { marketplacePanel } from '../ui/components/MarketplacePanel.js';
import { skillsPanel } from '../ui/components/SkillsPanel.js';
import { onboardingPanel } from '../ui/components/OnboardingPanel.js';
import { initWindowChrome, syncThemeWithOs } from '../ui/windowChrome.js';
import { initUpdatePrompt } from '../ui/components/UpdatePrompt.js';
import { initWhatsNew } from '../ui/components/WhatsNew.js';
import { initI18n, applyStaticI18n, setLang, getLang, LANGS, LANG_NAMES, t } from '../i18n/index.js';
import { mountWildlife } from '../decor/PixelWildlife.js';
import tauriClient from '../backend/TauriClient.js';
import workspaceIcon from '../assets/workspace.png';
import { marked } from 'marked';
import hljs from 'highlight.js/lib/core';
import xml from 'highlight.js/lib/languages/xml';
import javascript from 'highlight.js/lib/languages/javascript';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import css from 'highlight.js/lib/languages/css';
import bash from 'highlight.js/lib/languages/bash';
import json from 'highlight.js/lib/languages/json';
import 'highlight.js/styles/github-dark.css';
import { renderMarkdown, fitTables } from '../utils/markdown.js';
import { notifications } from '../ui/components/notifications/index.js';
import { formatModelDisplayName } from '../utils/modelName.js';
export class ConversationsMethods {
    async loadConversations() {
        console.log('[BACKEND] loading conversations...');
        // Paint cached titles instantly so the sidebar is never empty while
        // the backend answers; the fresh list replaces them when it lands.
        if (!this.conversations || this.conversations.length === 0) {
            try {
                const cached = JSON.parse(localStorage.getItem('conversationsCache') || '[]');
                if (Array.isArray(cached) && cached.length > 0) {
                    this.conversations = cached;
                    this.renderConversationList();
                }
            } catch (e) { /* cache is best-effort */ }
        }
        // No cache either — show skeleton rows so the sidebar isn't a void.
        if ((!this.conversations || this.conversations.length === 0)
            && !this._conversationsLoaded) {
            this.renderConversationSkeletons();
        }
        try {
            const conversations = await conversationService.getAll();
            console.log('[BACKEND] conversations received:', conversations);
            console.log('[BACKEND] conversations count:', conversations.length);
            if (conversations.length > 0) {
                console.log('[BACKEND] first conversation id:', conversations[0].id);
                console.log('[BACKEND] first conversation title:', conversations[0].title);
            }
            this.conversations = conversations;
            this._conversationsLoaded = true;
            try {
                localStorage.setItem('conversationsCache', JSON.stringify(conversations));
            } catch (e) { /* quota — ignore */ }
            this.renderConversationList();
        } catch (error) {
            console.error('[BACKEND] ERROR: Failed to load conversations:', error);
            console.error('[BACKEND] Stack:', error.stack);
            // Surface the failure in the sidebar instead of an empty void.
            const historyList = document.getElementById('history-list');
            if (historyList && (!this.conversations || this.conversations.length === 0)) {
                historyList.innerHTML = `
                    <div class="sidebar-section-label">${t('Conversations')}</div>
                    <div class="conv-load-error">
                        <span>${t('Could not load conversations.')}</span>
                        <button type="button" class="conv-load-retry" id="conv-load-retry">${t('Retry')}</button>
                    </div>`;
                document.getElementById('conv-load-retry')
                    ?.addEventListener('click', () => this.loadConversations());
            }
        }
    }

    /** Shimmer placeholders shown while the first conversation load runs. */
    renderConversationSkeletons() {
        const historyList = document.getElementById('history-list');
        if (!historyList) return;
        historyList.innerHTML = `
            <div class="sidebar-section-label">${t('Conversations')}</div>
            ${[0, 1, 2, 3, 4].map(() => `
                <div class="aur-skel-row">
                    <div class="aur-skel aur-skel-dot"></div>
                    <div class="aur-skel-lines">
                        <div class="aur-skel aur-skel-line long"></div>
                        <div class="aur-skel aur-skel-line short"></div>
                    </div>
                </div>`).join('')}`;
    }

    async loadWorkspaces() {
        try {
            this.workspaces = await workspaceService.getAll(false);
            console.log('[WORKSPACE] loaded', this.workspaces.length, 'workspaces');
            this.renderConversationList();
        } catch (error) {
            console.error('[WORKSPACE] Failed to load workspaces:', error);
            this.workspaces = [];
        }
    }

    // ---------- Workspace UI ----------

    openWorkspaceModal(workspaceId) {
        const modal = document.getElementById('workspace-modal');
        if (!modal) return;
        this.editingWorkspaceId = workspaceId;
        const isEdit = !!workspaceId;
        document.getElementById('ws-modal-title').textContent = isEdit ? t('Workspace settings') : t('New Workspace');
        document.getElementById('ws-modal-save').textContent = isEdit ? t('Save') : t('Create');

        const ws = isEdit ? this.workspaces.find(w => w.id === workspaceId) : null;
        document.getElementById('ws-name').value = ws?.name || '';
        document.getElementById('ws-description').value = ws?.description || '';
        document.getElementById('ws-instructions').value = ws?.instructions || '';

        // Default model select, populated from the discovered local models.
        const modelSelect = document.getElementById('ws-default-model');
        if (modelSelect) {
            const models = this.availableModels || [];
            modelSelect.innerHTML =
                '<option value="">— Per-chat (no default) —</option>' +
                models.map(m => `<option value="${this.escapeHtml(m.name)}">${this.escapeHtml(formatModelDisplayName(m.name))}</option>`).join('');
            modelSelect.value = ws?.default_model || '';
        }

        // Folder linking, files and memory review are edit-only.
        const foldersField = document.getElementById('ws-folders-field');
        const filesField = document.getElementById('ws-files-field');
        const memoryField = document.getElementById('ws-memory-field');
        const dangerRow = document.getElementById('ws-modal-danger');
        const exportRow = document.getElementById('ws-transfer-export');
        if (exportRow) exportRow.style.display = isEdit ? '' : 'none';
        if (isEdit) {
            foldersField.style.display = '';
            filesField.style.display = '';
            memoryField.style.display = '';
            dangerRow.style.display = '';
            document.getElementById('ws-modal-archive').textContent =
                ws?.archived_at ? 'Unarchive' : 'Archive';
            this.renderWorkspaceFoldersField(workspaceId);
            this.renderWorkspaceFiles(workspaceId);
            this.renderWorkspaceMemory(workspaceId);
        } else {
            foldersField.style.display = 'none';
            filesField.style.display = 'none';
            memoryField.style.display = 'none';
            dangerRow.style.display = 'none';
        }

        modal.classList.remove('hidden');
    }

    closeWorkspaceModal() {
        document.getElementById('workspace-modal')?.classList.add('hidden');
        this.editingWorkspaceId = null;
    }

    // ---------- Export / Import ----------

    _exportDefaultName(title, ext) {
        const slug = (title || 'untitled')
            .toLowerCase()
            .replace(/[^a-z0-9àâäéèêëïîôùûüç\s-]/gi, '')
            .trim()
            .replace(/\s+/g, '-')
            .slice(0, 60) || 'untitled';
        return `auralyne-${slug}.${ext}`;
    }

    async exportConversationAs(conversationId, title, format) {
        try {
            const ext = format === 'json' ? 'json' : format === 'markdown' ? 'md' : 'html';
            const picked = await tauriClient.pickExportPath(this._exportDefaultName(title, ext));
            if (!picked) return;
            const out = await tauriClient.exportConversation(conversationId, format, picked);
            notifications.info({ title: t('Export complete'), message: out });
        } catch (e) {
            notifications.error({ title: t('Export failed'), message: String(e) });
        }
    }

    async importConversationFile() {
        try {
            const picked = await tauriClient.pickImportPath();
            if (!picked) return;
            const newId = await tauriClient.importConversation(picked);
            notifications.info({ title: t('Import complete'), message: t('Conversation imported') });
            await this.loadConversations();
            if (newId) this.selectConversation(newId);
        } catch (e) {
            notifications.error({ title: t('Import failed'), message: String(e) });
        }
    }

    async exportWorkspaceAs(workspaceId, format) {
        if (!workspaceId) return;
        try {
            const ws = this.workspaces.find(w => w.id === workspaceId);
            const ext = format === 'json' ? 'json' : format === 'markdown' ? 'md' : 'html';
            const picked = await tauriClient.pickExportPath(this._exportDefaultName(`workspace-${ws?.name || 'export'}`, ext));
            if (!picked) return;
            const out = await tauriClient.exportWorkspace(workspaceId, format, picked);
            notifications.info({ title: t('Export complete'), message: out });
        } catch (e) {
            notifications.error({ title: t('Export failed'), message: String(e) });
        }
    }

    async importWorkspaceFile() {
        try {
            const picked = await tauriClient.pickImportPath();
            if (!picked) return;
            await tauriClient.importWorkspace(picked);
            notifications.info({ title: t('Import complete'), message: t('Workspace imported') });
            await this.loadWorkspaces();
        } catch (e) {
            notifications.error({ title: t('Import failed'), message: String(e) });
        }
    }

    async renderWorkspaceFoldersField(workspaceId) {
        const container = document.getElementById('ws-folders-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const [linked, allProjects] = await Promise.all([
                workspaceService.getProjects(workspaceId),
                tauriClient.getAllProjects().catch(() => []),
            ]);
            const linkedIds = new Set((linked || []).map(p => p.id));
            const available = (allProjects || []).filter(p => !linkedIds.has(p.id));

            let html = '';
            for (const p of linked || []) {
                html += `
                    <div class="ws-folder-row">
                        <span class="ws-folder-name" title="${this.escapeHtml(p.root_path)}">${this.escapeHtml(p.name)} <em>(${p.file_count || 0} files)</em></span>
                        <button type="button" class="ws-folder-remove" data-project-id="${p.id}" title="${t('Unlink folder')}">&times;</button>
                    </div>`;
            }
            if (available.length > 0) {
                html += `<select id="ws-folder-add" class="ws-folder-add">
                    <option value="">+ Link a folder…</option>
                    ${available.map(p => `<option value="${p.id}">${this.escapeHtml(p.name)}</option>`).join('')}
                </select>`;
            } else if ((linked || []).length === 0) {
                html += '<div class="ws-folders-empty">No folder projects yet. Create one via the attach tray in a chat, then link it here.</div>';
            }
            container.innerHTML = html;

            container.querySelectorAll('.ws-folder-remove').forEach(btn => {
                btn.addEventListener('click', async () => {
                    try {
                        await workspaceService.unlinkProject(workspaceId, parseInt(btn.dataset.projectId, 10));
                        this.renderWorkspaceFoldersField(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] unlink folder failed:', e);
                    }
                });
            });
            const addSelect = container.querySelector('#ws-folder-add');
            if (addSelect) {
                addSelect.addEventListener('change', async () => {
                    const pid = parseInt(addSelect.value, 10);
                    if (!pid) return;
                    try {
                        await workspaceService.linkProject(workspaceId, pid);
                        this.renderWorkspaceFoldersField(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] link folder failed:', e);
                    }
                });
            }
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load folders.</div>';
        }
    }

    // Pick a folder with the native explorer, register it as a project if
    // needed, index it and link it to the workspace being edited.
    async browseWorkspaceFolder() {
        const wsId = this.editingWorkspaceId;
        if (!wsId) return;
        try {
            const folderPath = await tauriClient.openProjectDialog();
            if (!folderPath) return;

            // Reuse an existing project row when the folder is already known.
            const allProjects = await tauriClient.getAllProjects().catch(() => []);
            let project = (allProjects || []).find(p => p.root_path === folderPath);
            if (!project) {
                project = await tauriClient.createProject(folderPath, null);
            }
            await tauriClient.scanProject(project.id).catch(() => 0);
            await workspaceService.linkProject(wsId, project.id);
            this.renderWorkspaceFoldersField(wsId);
        } catch (e) {
            console.error('[WORKSPACE] browse folder failed:', e);
            notifications.error({ title: t('Workspace'), description: t('Failed to attach folder: {e}', { e }) });
        }
    }

    async attachWorkspaceFiles() {
        const wsId = this.editingWorkspaceId;
        if (!wsId) return;
        try {
            const files = await tauriClient.openFileDialog();
            if (!files || files.length === 0) return;
            for (const f of files) {
                await workspaceService.addFile(wsId, f.path);
            }
            this.renderWorkspaceFiles(wsId);
        } catch (e) {
            console.error('[WORKSPACE] attach file failed:', e);
            notifications.error({ title: t('Workspace'), description: t('Failed to attach file: {e}', { e }) });
        }
    }

    async renderWorkspaceFiles(workspaceId) {
        const container = document.getElementById('ws-files-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const files = await workspaceService.getFiles(workspaceId);
            if (!files || files.length === 0) {
                container.innerHTML = `<div class="ws-folders-empty">${t('No files yet. Attached files can be read by the AI in every chat of this workspace.')}</div>`;
                return;
            }
            container.innerHTML = files.map(f => `
                <div class="ws-folder-row" data-file-id="${this.escapeHtml(f.id)}">
                    <span class="ws-folder-name" title="${this.escapeHtml(f.file_path)}">${this.escapeHtml(f.original_name)} <em>(${this.escapeHtml(f.extension || 'file')}, ${this.formatFileSize ? this.formatFileSize(f.size_bytes) : f.size_bytes + ' B'})</em></span>
                    <button type="button" class="ws-folder-remove ws-file-remove" title="${t('Remove file')}">&times;</button>
                </div>`).join('');
            container.querySelectorAll('.ws-file-remove').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const fid = btn.closest('.ws-folder-row').dataset.fileId;
                    try {
                        await workspaceService.deleteFile(fid);
                        this.renderWorkspaceFiles(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] delete file failed:', e);
                    }
                });
            });
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load files.</div>';
        }
    }

    async renderWorkspaceMemory(workspaceId) {
        const container = document.getElementById('ws-memory-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const [proposals, memories] = await Promise.all([
                workspaceService.getMemoryProposals(workspaceId, true).catch(() => []),
                workspaceService.getMemory(workspaceId, false).catch(() => []),
            ]);

            let html = '';
            for (const p of proposals || []) {
                html += `
                    <div class="ws-memory-row ws-memory-proposal" data-proposal-id="${p.id}">
                        <div class="ws-memory-content">
                            <span class="ws-memory-badge">${this.escapeHtml(p.category || 'note')}</span>
                            ${this.escapeHtml(p.content)}
                            ${p.memory_key ? `<em class="ws-memory-key">${this.escapeHtml(p.memory_key)}</em>` : ''}
                        </div>
                        <div class="ws-memory-actions">
                            <button type="button" class="ws-memory-approve" title="${t('Approve')}">✓</button>
                            <button type="button" class="ws-memory-reject" title="${t('Reject')}">✕</button>
                        </div>
                    </div>`;
            }
            for (const m of memories || []) {
                if (m.status === 'obsolete') continue;
                const isProposed = m.status === 'proposed';
                html += `
                    <div class="ws-memory-row ${isProposed ? 'ws-memory-proposal' : ''}" data-memory-id="${m.id}">
                        <div class="ws-memory-content">
                            <span class="ws-memory-badge ws-memory-badge-${this.escapeHtml(m.status)}">${this.escapeHtml(m.status)}</span>
                            ${this.escapeHtml(m.content)}
                            ${m.memory_key ? `<em class="ws-memory-key">${this.escapeHtml(m.memory_key)}</em>` : ''}
                        </div>
                        <div class="ws-memory-actions">
                            ${isProposed ? `
                            <button type="button" class="ws-memory-approve" title="${t('Approve')}">✓</button>
                            <button type="button" class="ws-memory-reject" title="${t('Reject')}">✕</button>` : ''}
                            <button type="button" class="ws-memory-delete" title="${t('Delete memory')}">🗑</button>
                        </div>
                    </div>`;
            }
            container.innerHTML = html || `<div class="ws-folders-empty">${t('No memory yet. The AI can propose facts from workspace chats; you approve them here.')}</div>`;

            container.querySelectorAll('.ws-memory-proposal').forEach(row => {
                const pid = parseInt(row.dataset.proposalId, 10);
                row.querySelector('.ws-memory-approve').addEventListener('click', async () => {
                    try {
                        await workspaceService.resolveMemoryProposal(pid, true);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] approve proposal failed:', e); }
                });
                row.querySelector('.ws-memory-reject').addEventListener('click', async () => {
                    try {
                        await workspaceService.resolveMemoryProposal(pid, false);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] reject proposal failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-row[data-memory-id] .ws-memory-approve').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.setMemoryStatus(mid, 'confirmed');
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] approve memory failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-row[data-memory-id] .ws-memory-reject').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.deleteMemory(mid);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] reject memory failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-delete').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.deleteMemory(mid);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] delete memory failed:', e); }
                });
            });
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load memory.</div>';
        }
    }

    async saveWorkspaceModal() {
        const name = document.getElementById('ws-name').value.trim();
        if (!name) {
            notifications.error({ title: t('Workspace'), description: t('Name is required') });
            return;
        }
        const defaultModel = document.getElementById('ws-default-model')?.value || '';
        const fields = {
            name,
            description: document.getElementById('ws-description').value.trim(),
            instructions: document.getElementById('ws-instructions').value.trim(),
        };
        try {
            if (this.editingWorkspaceId) {
                fields.default_model = defaultModel;
                await workspaceService.update(this.editingWorkspaceId, fields);
            } else {
                const ws = await workspaceService.create(fields);
                // create_workspace has no default_model param: apply it via update.
                if (defaultModel) {
                    await workspaceService.update(ws.id, { default_model: defaultModel });
                }
                this.expandedWorkspaces.add(ws.id);
                // A new workspace always starts with a chat inside it.
                const modelForChat = defaultModel || '';
                const chatId = await workspaceService.createChat(ws.id, 'New Chat', modelForChat);
                this.closeWorkspaceModal();
                await Promise.all([this.loadWorkspaces(), this.loadConversations()]);
                await this.selectConversation(chatId);
                return;
            }
            this.closeWorkspaceModal();
            await this.loadWorkspaces();
        } catch (error) {
            console.error('[WORKSPACE] save failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to save: {error}', { error }) });
        }
    }

    async newWorkspaceChat(workspaceId) {
        try {
            const ws = this.workspaces.find(w => w.id === workspaceId);
            const modelForConversation = ws?.default_model || '';
            const conversationId = await workspaceService.createChat(
                workspaceId, 'New Chat', modelForConversation
            );
            this.expandedWorkspaces.add(workspaceId);
            await Promise.all([this.loadConversations(), this.loadWorkspaces()]);
            await this.selectConversation(conversationId);
        } catch (error) {
            console.error('[WORKSPACE] create chat failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to create chat: {error}', { error }) });
        }
    }

    async archiveWorkspace(workspaceId, archived) {
        try {
            await workspaceService.archive(workspaceId, archived);
            await this.loadWorkspaces();
        } catch (error) {
            console.error('[WORKSPACE] archive failed:', error);
        }
    }

    ensureConfirmModal() {
        if (this._confirmModalReady) return;
        this._confirmModalReady = true;
        const modal = document.getElementById('confirm-modal');
        const finish = (result) => {
            if (!modal || modal.classList.contains('hidden')) return;
            modal.classList.add('hidden');
            const resolve = this._confirmResolve;
            this._confirmResolve = null;
            resolve?.(result);
        };
        document.getElementById('confirm-modal-ok')?.addEventListener('click', () => finish(true));
        document.getElementById('confirm-modal-cancel')?.addEventListener('click', () => finish(false));
        modal?.addEventListener('click', (e) => { if (e.target === modal) finish(false); });
        document.addEventListener('keydown', (e) => {
            if (e.key === 'Escape') finish(false);
        });
    }

    showConfirmDialog({ title = t('Are you sure?'), message = '', confirmLabel = t('Confirm'), danger = true } = {}) {
        this.ensureConfirmModal();
        const modal = document.getElementById('confirm-modal');
        if (!modal) return Promise.resolve(false);
        document.getElementById('confirm-modal-title').textContent = title;
        document.getElementById('confirm-modal-text').textContent = message;
        const okBtn = document.getElementById('confirm-modal-ok');
        okBtn.textContent = confirmLabel;
        okBtn.classList.toggle('ws-btn-danger', danger);
        okBtn.classList.toggle('ws-btn-primary', !danger);
        modal.classList.remove('hidden');
        return new Promise((resolve) => { this._confirmResolve = resolve; });
    }

    async deleteWorkspace(workspaceId) {
        const ws = this.workspaces.find(w => w.id === workspaceId);
        const chatCount = (this.conversations || []).filter(c => c.workspace_id === workspaceId).length;
        const ok = await this.showConfirmDialog({
            title: t('Delete workspace?'),
            message: `Are you sure you want to delete the workspace "${ws?.name || ''}"?\n\nAll ${chatCount} chat(s) in this workspace and their messages will be permanently deleted. This cannot be undone.`,
            confirmLabel: t('Delete'),
        });
        if (!ok) return;
        try {
            await workspaceService.delete(workspaceId);
            await Promise.all([this.loadWorkspaces(), this.loadConversations()]);
        } catch (error) {
            console.error('[WORKSPACE] delete failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to delete: {error}', { error }) });
        }
    }

    async moveConversationToWorkspace(conversationId, workspaceId) {
        const conv = this.conversations.find(c => c.id === conversationId);
        const prevWorkspaceId = conv ? conv.workspace_id : null;
        // Optimistic: move the chat in the sidebar immediately, persist in
        // parallel and roll back if the backend call fails.
        if (conv) {
            conv.workspace_id = workspaceId || null;
            this.renderConversationList();
        }
        try {
            // workspaceId null detaches the chat from its workspace.
            await workspaceService.moveConversation(conversationId, workspaceId);
            this.loadConversations()
                .then(() => this.renderConversationList())
                .catch(() => {});
            this.loadWorkspaces()
                .then(() => this.renderConversationList())
                .catch(() => {});
        } catch (error) {
            console.error('[WORKSPACE] move conversation failed:', error);
            if (conv) {
                conv.workspace_id = prevWorkspaceId;
                this.renderConversationList();
            }
        }
    }

    // Inline rename: swaps the sidebar title for an input. Only the title
    // field changes — messages, tool calls and project links are untouched.
    async renameConversation(conversation) {
        const item = document.querySelector(`.history-item[data-conversation-id="${conversation.id}"]`);
        const titleEl = item?.querySelector('.conversation-title');
        if (!titleEl) return;

        const input = document.createElement('input');
        input.type = 'text';
        input.className = 'conv-rename-input';
        input.value = conversation.title || '';
        titleEl.replaceWith(input);
        input.focus();
        input.select();

        let done = false;
        const finish = async (save) => {
            if (done) return;
            done = true;
            const newTitle = input.value.trim();
            if (save && newTitle && newTitle !== conversation.title) {
                try {
                    await conversationService.updateTitle(conversation.id, newTitle);
                    conversation.title = newTitle;
                } catch (e) {
                    console.error('[CONV] rename failed:', e);
                }
            }
            this.renderConversationList();
        };
        input.addEventListener('click', (e) => e.stopPropagation());
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') finish(true);
            else if (e.key === 'Escape') finish(false);
        });
        input.addEventListener('blur', () => finish(true));
    }

    // Persist the per-conversation model preference. When the chat is the
    // one on screen, the model is loaded immediately; otherwise it is
    // switched lazily on the next send.
    async setConversationModel(conversation, model) {
        try {
            await conversationService.updateModel(conversation.id, model);
            conversation.model = model;
            this.renderConversationList();
            if (conversation.id === this.currentConversationId && model && model !== this.currentModel) {
                await this.selectModel(model, model, 'auralyne');
            }
        } catch (e) {
            console.error('[CONV] set model failed:', e);
            notifications.error({ title: t('Model'), description: t('Failed to set conversation model: {e}', { e }) });
        }
    }

    async setConversationTools(conversation, enabled) {
        try {
            await conversationService.setToolsEnabled(conversation.id, enabled);
            conversation.tools_enabled = enabled;
            this.renderConversationList();
            if (conversation.id === this.currentConversationId) {
                notifications.info({
                    title: t('Tools'),
                    message: enabled ? t('Tools enabled for this chat') : t('Tools disabled for this chat'),
                });
            }
        } catch (e) {
            console.error('[CONV] set tools failed:', e);
            notifications.error({ title: t('Tools'), description: t('Failed to update tools setting: {e}', { e }) });
        }
    }

    // Picking a model in the global picker is an explicit "use this model"
    // action: drop the open chat's pin so it follows the loaded model
    // instead of switching back to the pinned one on the next send.
    async clearCurrentConversationModelPin() {
        const conv = this.conversations?.find(c => c.id === this.currentConversationId);
        if (conv?.model) {
            await this.setConversationModel(conv, '');
        }
    }

    async openConversationMenu(conversation, anchor, pos = null) {
        this.closeConversationMenu();
        const menu = document.createElement('div');
        menu.className = 'conv-menu';
        if (pos) {
            menu.style.top = `${pos.y}px`;
            menu.style.left = `${pos.x}px`;
        } else {
            const rect = anchor.getBoundingClientRect();
            menu.style.top = `${rect.bottom + 4}px`;
            menu.style.left = `${Math.max(8, rect.right - 200)}px`;
        }

        const subs = new Set();
        let activeSub = null;
        let subHideTimer = null;

        const closeSub = () => {
            clearTimeout(subHideTimer);
            if (activeSub) {
                activeSub.remove();
                activeSub = null;
            }
        };
        menu._closeSubs = () => { subs.forEach(s => s.remove()); subs.clear(); };

        const scheduleSubClose = (item, sub) => {
            clearTimeout(subHideTimer);
            subHideTimer = setTimeout(() => {
                if (activeSub === sub && !item.matches(':hover') && !sub.matches(':hover')) {
                    sub.remove();
                    subs.delete(sub);
                    if (activeSub === sub) activeSub = null;
                }
            }, 160);
        };

        const placeSub = (item, sub) => {
            const mRect = menu.getBoundingClientRect();
            const iRect = item.getBoundingClientRect();
            const subH = sub.offsetHeight;
            const subW = sub.offsetWidth;
            let top = iRect.top;
            if (top + subH > window.innerHeight - 8) top = window.innerHeight - subH - 8;
            if (top < 8) top = 8;
            let left = mRect.right - 4;
            if (left + subW > window.innerWidth - 8) left = mRect.left - subW + 4;
            if (left < 8) left = 8;
            sub.style.top = `${top}px`;
            sub.style.left = `${left}px`;
        };

        const addItem = (label, fn, disabled = false, danger = false, checked = false) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'conv-menu-item';
            if (danger) btn.classList.add('conv-menu-item-danger');
            btn.innerHTML = checked
                ? `<span class="conv-menu-check">✓</span><span class="conv-menu-label">${this.escapeHtml(label)}</span>`
                : `<span class="conv-menu-label">${this.escapeHtml(label)}</span>`;
            btn.disabled = disabled;
            btn.addEventListener('click', async (e) => {
                e.stopPropagation();
                this.closeConversationMenu();
                await fn();
            });
            menu.appendChild(btn);
            return btn;
        };

        const addSubItem = (sub, label, fn, checked = false) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'conv-menu-item';
            btn.innerHTML = `<span class="conv-menu-check">${checked ? '✓' : ''}</span><span class="conv-menu-label">${this.escapeHtml(label)}</span>`;
            btn.addEventListener('click', async (e) => {
                e.stopPropagation();
                this.closeConversationMenu();
                await fn();
            });
            sub.appendChild(btn);
            return btn;
        };

        const addSubmenu = (label, value, buildItems) => {
            const item = document.createElement('button');
            item.type = 'button';
            item.className = 'conv-menu-item conv-menu-has-sub';
            item.innerHTML = `<span class="conv-menu-label">${this.escapeHtml(label)}</span>${value ? `<span class="conv-menu-sub-value">${this.escapeHtml(value)}</span>` : ''}<span class="conv-menu-arrow">▸</span>`;
            const open = async () => {
                if (activeSub && activeSub._owner === item) return;
                closeSub();
                const sub = document.createElement('div');
                sub.className = 'conv-menu conv-menu-sub';
                sub._owner = item;
                try { await buildItems(sub); } catch (e) { console.error('[CONV] submenu build failed:', e); }
                document.body.appendChild(sub);
                subs.add(sub);
                activeSub = sub;
                item.classList.add('conv-menu-open');
                placeSub(item, sub);
                sub.addEventListener('mouseenter', () => clearTimeout(subHideTimer));
                sub.addEventListener('mouseleave', () => scheduleSubClose(item, sub));
            };
            item.addEventListener('mouseenter', open);
            item.addEventListener('click', (e) => { e.stopPropagation(); open(); });
            item.addEventListener('mouseleave', () => { if (activeSub) scheduleSubClose(item, activeSub); });
            menu.appendChild(item);
            return item;
        };

        addItem(conversation.pinned ? t('Unpin chat') : t('Pin chat'), async () => {
            const pinned = !conversation.pinned;
            await conversationService.setPinned(conversation.id, pinned);
            conversation.pinned = pinned;
            this.renderConversationList();
        }, false, false, conversation.pinned);

        addItem(t('Stats'), async () => {
            try {
                const s = await conversationService.stats(conversation.id);
                const fmt = n => n >= 1000 ? (n / 1000).toFixed(1).replace(/\.0$/, '') + 'k' : String(n);
                notifications.info({
                    title: conversation.title || t('Untitled'),
                    message: t('{msgs} messages · {runs} generations · {pt} prompt tokens · {gt} generated tokens', {
                        msgs: s.messages, runs: s.runs, pt: fmt(s.prompt_tokens), gt: fmt(s.generated_tokens)
                    })
                });
            } catch (e) {
                notifications.error({ title: t('Stats'), message: String(e) });
            }
        });

        addItem(conversation.tools_enabled ? t('Disable tools for this chat') : t('Enable tools for this chat'), async () => {
            await this.setConversationTools(conversation, !conversation.tools_enabled);
        }, false, false, conversation.tools_enabled);

        addItem(t('Duplicate chat'), async () => {
            const copyTitle = `${conversation.title || t('Untitled')} (${t('copy')})`;
            const newId = await conversationService.duplicate(conversation.id, copyTitle);
            await this.loadConversations();
            if (newId) this.selectConversation(newId);
        });

        addItem(t('Rename'), () => this.renameConversation(conversation));

        addSubmenu(t('Export'), '', async (sub) => {
            addSubItem(sub, 'JSON (.json)', () => this.exportConversationAs(conversation.id, conversation.title, 'json'));
            addSubItem(sub, 'Markdown (.md)', () => this.exportConversationAs(conversation.id, conversation.title, 'markdown'));
            addSubItem(sub, 'PDF / HTML (.html)', () => this.exportConversationAs(conversation.id, conversation.title, 'pdf'));
        });
        addItem(t('Import conversation…'), () => this.importConversationFile());

        // Per-conversation model: '' means "use whatever is loaded".
        const convModel = conversation.model || '';
        addSubmenu(t('Default model'), convModel || t('Default'), async (sub) => {
            addSubItem(sub, t('Default (loaded model)'), () => this.setConversationModel(conversation, ''), convModel === '');
            let models = this.availableModels || [];
            if (models.length === 0) {
                try { models = await modelService.discover() || []; } catch (e) { /* keep empty */ }
            }
            if (models.length === 0) {
                const empty = document.createElement('div');
                empty.className = 'conv-menu-empty';
                empty.textContent = t('No local model found');
                sub.appendChild(empty);
            }
            for (const m of models) {
                const name = m.name || '';
                if (!name) continue;
                addSubItem(sub, name, () => this.setConversationModel(conversation, name), convModel === name);
            }
        });

        const wsList = (this.workspaces || []).filter(w => !w.archived_at);
        const currentWs = wsList.find(w => w.id === conversation.workspace_id);
        addSubmenu(t('Workspace'), currentWs ? currentWs.name : (conversation.workspace_id ? t('In workspace') : t('None')), async (sub) => {
            if (wsList.length === 0 && !conversation.workspace_id) {
                const empty = document.createElement('div');
                empty.className = 'conv-menu-empty';
                empty.textContent = t('No workspace available');
                sub.appendChild(empty);
                return;
            }
            for (const ws of wsList) {
                addSubItem(sub, ws.name, () => this.moveConversationToWorkspace(conversation.id, ws.id), conversation.workspace_id === ws.id);
            }
            if (conversation.workspace_id) {
                addSubItem(sub, t('Remove from workspace'), () => this.moveConversationToWorkspace(conversation.id, null));
            }
        });

        const sep = document.createElement('div');
        sep.className = 'conv-menu-sep';
        menu.appendChild(sep);

        addItem(t('Delete'), () => this.deleteConversation(conversation.id), false, true);

        document.body.appendChild(menu);
        this._convMenu = menu;

        const onDocClick = (e) => {
            if (!menu.contains(e.target)) this.closeConversationMenu();
        };
        const onKey = (e) => { if (e.key === 'Escape') this.closeConversationMenu(); };
        setTimeout(() => {
            document.addEventListener('click', onDocClick);
            document.addEventListener('keydown', onKey);
        }, 0);
        menu._cleanup = () => {
            document.removeEventListener('click', onDocClick);
            document.removeEventListener('keydown', onKey);
        };
    }

    closeConversationMenu() {
        if (this._convMenu) {
            this._convMenu._cleanup?.();
            this._convMenu._closeSubs?.();
            this._convMenu.remove();
            this._convMenu = null;
        }
    }

}
