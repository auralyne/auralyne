// AuralyneApp — Conversation list rendering, create/select/delete conversations.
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
export class ConvListMethods {
    renderConversationList() {
        console.log('[DEBUG] renderConversationList called');
        const historyList = document.getElementById('history-list');
        if (!historyList) {
            console.error('[DEBUG] history-list element not found');
            return;
        }

        historyList.innerHTML = '';

        const renderChatItem = (conversation) => {
            console.log('[DEBUG] Rendering conversation:', conversation);
            const item = document.createElement('div');
            item.className = 'history-item';
            item.dataset.conversationId = conversation.id;

            const isActive = conversation.id === this.currentConversationId;
            if (isActive) {
                item.classList.add('active');
            }
            if (conversation.workspace_id) {
                item.classList.add('in-workspace');
            }
            if (conversation.pinned) {
                item.classList.add('pinned');
            }

            const projectCount = conversation.project_count || 0;
            const fileCount = conversation.file_count || 0;
            const toolsEnabled = !!conversation.tools_enabled;
            const hasCounts = toolsEnabled || projectCount > 0 || fileCount > 0;

            item.innerHTML = `
                <div class="conversation-info">
                    <div class="conversation-title">${conversation.pinned ? `<svg class="conv-pin" viewBox="0 0 24 24" fill="currentColor" width="10" height="10" aria-hidden="true"><path d="M16 3a1 1 0 0 1 .7 1.7L15 6.4V9l2 2v1H7v-1l2-2V6.4l-1.7-1.7A1 1 0 0 1 8 3h8Zm-2 11v4a1 1 0 0 1-2 0v-4h2Z"/></svg>` : ''}${this.escapeHtml(conversation.title || 'Untitled')}</div>
                    ${hasCounts ? `
                    <div class="conversation-meta">
                        ${toolsEnabled ? `<span class="conv-meta-item" title="${t('Tools enabled for this chat')}"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/></svg></span>` : ''}
                        ${projectCount > 0 ? `<span class="conv-meta-item" title="${t('{n} project(s) attached', { n: projectCount })}"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>${projectCount}</span>` : ''}
                        ${fileCount > 0 ? `<span class="conv-meta-item" title="${t('{n} file(s) attached', { n: fileCount })}"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>${fileCount}</span>` : ''}
                    </div>` : ''}
                </div>
                <button type="button" class="conv-menu-btn" title="${t('Chat options')}" aria-label="${t('Chat options')}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="5" r="2"/><circle cx="12" cy="12" r="2"/><circle cx="12" cy="19" r="2"/></svg>
                </button>
            `;

            item.addEventListener('click', (e) => {
                if (e.target.closest('.conv-menu-btn')) return;
                console.log('[DEBUG] Clicked on conversation:', conversation.id);
                this.selectConversation(conversation.id);
            });
            item.addEventListener('contextmenu', (e) => {
                e.preventDefault();
                this.openConversationMenu(conversation, item, { x: e.clientX, y: e.clientY });
            });
            item.querySelector('.conv-menu-btn').addEventListener('click', (e) => {
                e.stopPropagation();
                this.openConversationMenu(conversation, e.currentTarget);
            });

            return item;
        };

        // Workspaces first: each is a collapsible group containing its chats.
        const convsByWorkspace = new Map();
        const looseConversations = [];
        for (const conv of this.conversations || []) {
            if (conv.workspace_id) {
                if (!convsByWorkspace.has(conv.workspace_id)) {
                    convsByWorkspace.set(conv.workspace_id, []);
                }
                convsByWorkspace.get(conv.workspace_id).push(conv);
            } else {
                looseConversations.push(conv);
            }
        }

        if (this.workspaces.length > 0) {
            const wsLabel = document.createElement('div');
            wsLabel.className = 'sidebar-section-label';
            wsLabel.textContent = t('Workspace');
            historyList.appendChild(wsLabel);
        }

        for (const ws of this.workspaces) {
            const group = document.createElement('div');
            group.className = 'workspace-group';

            const chats = convsByWorkspace.get(ws.id) || [];
            const expanded = this.expandedWorkspaces.has(ws.id) || chats.some(c => c.id === this.currentConversationId);
            if (expanded) this.expandedWorkspaces.add(ws.id);

            const header = document.createElement('div');
            header.className = 'workspace-header';
            header.innerHTML = `
                <img class="workspace-icon" src="${workspaceIcon}" alt="" width="22" height="22">
                <span class="workspace-name">${this.escapeHtml(ws.name)}</span>
                <button type="button" class="workspace-action ws-new-chat" title="${t('New chat in {name}', { name: this.escapeHtml(ws.name) })}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
                </button>
                <button type="button" class="workspace-action ws-edit" title="${t('Workspace settings')}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
                </button>
            `;
            header.addEventListener('click', (e) => {
                if (e.target.closest('.workspace-action')) return;
                if (this.expandedWorkspaces.has(ws.id)) {
                    this.expandedWorkspaces.delete(ws.id);
                } else {
                    this.expandedWorkspaces.add(ws.id);
                }
                this.renderConversationList();
            });
            header.querySelector('.ws-new-chat').addEventListener('click', (e) => {
                e.stopPropagation();
                this.newWorkspaceChat(ws.id);
            });
            header.querySelector('.ws-edit').addEventListener('click', (e) => {
                e.stopPropagation();
                this.openWorkspaceModal(ws.id);
            });
            group.appendChild(header);

            if (expanded) {
                const body = document.createElement('div');
                body.className = 'workspace-chats';
                for (const conv of chats) {
                    body.appendChild(renderChatItem(conv));
                }
                group.appendChild(body);
            }
            historyList.appendChild(group);
        }

        if (looseConversations.length > 0) {
            const chatLabel = document.createElement('div');
            chatLabel.className = 'sidebar-section-label';
            chatLabel.textContent = t('Chat');
            historyList.appendChild(chatLabel);
        }

        for (const conversation of looseConversations) {
            historyList.appendChild(renderChatItem(conversation));
        }

        console.log('[DEBUG] renderConversationList completed');
    }

    // Dedupe concurrent calls (double-click on New Chat, attachment dropped
    // while a creation is already running): everyone awaits the same
    // in-flight creation instead of inserting duplicate conversations.
    async newConversation() {
        if (this._newConversationInflight) {
            console.log('[NEW CHAT] creation already in flight, awaiting it');
            await this._newConversationInflight;
            return;
        }
        this._newConversationInflight = this._createNewConversation();
        try {
            await this._newConversationInflight;
        } finally {
            this._newConversationInflight = null;
        }
    }

    async _createNewConversation() {
        console.log('[FLOW] ENTER newConversation');
        
        console.log('[STATE] newConversation() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE newConversation');
        
        console.log('[NEW CHAT] START');
        console.log('[NEW CHAT] currentConversationId BEFORE:', this.currentConversationId);
        console.trace('[DEBUG] CREATE CONVERSATION CALLED');

        const prevConvId = this.currentConversationId;
        this._saveComposerDraft?.();

        try {
            console.log('[NEW CHAT] currentModel =', this.currentModel);

            // Documents pasted on the welcome screen were saved unassigned —
            // capture their ids before the tray is cleared below.
            const unassignedPastes = this.pendingPasteIds();

            // '' = no pin: the chat follows whatever model is loaded, and a
            // later global model pick is not overridden on the next send.
            const modelForConversation = '';
            console.log('[NEW CHAT] creating conversation with model:', modelForConversation);

            // Optimistic UI: reset to the empty-chat state right away so the
            // click feels instant; the DB insert completes in parallel.
            this.messages = [];
            this.attachedFiles = [];
            this.attachedFolders = [];
            this.pasteDocs = [];
            this.activeSkills = [];
            this.renderSkillChips();
            this.renderAttachedFiles();
            this.renderPasteChips();

            const bottomSpacer = document.getElementById('bottom-spacer');
            if (bottomSpacer) {
                bottomSpacer.style.height = '0px';
            }

            this.anchorMode = false;
            this.lastUserMessageElement = null;
            this.endStreamScroll();
            this.streamMarker = null;
            this.streamMarkerParent = null;
            this.pendingModelQueue = [];
            this.removeModelLoadingNote();

            this.resetToolTimeline();
            this.renderMessages();
            this.updateWelcomeScreen();
            this.updateWelcomeGreeting();

            // ConversationService.create() returns a numeric ID, not an object
            const conversationId = await conversationService.create('New Chat', modelForConversation);
            console.log('[NEW CHAT] createdId =', conversationId);
            console.log('[STATE MUTATION] currentConversationId:');
            console.log('  OLD:', prevConvId);
            console.log('  NEW:', conversationId);
            console.log('  caller: newConversation()');
            this.currentConversationId = conversationId;
            this._restoreComposerDraft?.();
            this.restoreCtxUsage?.();

            // Claim the pending pastes for the new conversation, then refresh
            // the sidebar and purge leftover empty chats — all in background.
            if (unassignedPastes.length > 0) {
                tauriClient.assignPastes(conversationId, unassignedPastes)
                    .catch(e => console.warn('[PasteVault] assign_pastes failed:', e))
                    .finally(() => this.loadPasteDocs());
            } else {
                this.loadPasteDocs();
            }
            this.loadConversations()
                .then(() => this.purgeEmptyChats(conversationId))
                .then(() => this.renderConversationList())
                .catch(e => console.warn('[NEW CHAT] background refresh failed:', e));

            this.debugChatLayout('AFTER newConversation');
            console.log('[NEW CHAT] END');
        } catch (error) {
            console.error('Failed to create conversation:', error);
            // Restore the previous chat if creation failed.
            if (prevConvId) {
                this.currentConversationId = null;
                await this.selectConversation(prevConvId);
            }
        } finally {
            this.creatingConversation = false;
        }
        
        console.log('[FLOW] EXIT newConversation');
    }

    // Delete every conversation that has no messages and no attached files,
    // except `exceptId`. Used to keep the sidebar free of blank "New Chat"
    // leftovers. Silent: no confirmation, since empty chats hold no data.
    // The list is refreshed first: message_count is computed server-side and
    // the cached copy may predate the user's last message.
    async purgeEmptyChats(exceptId) {
        await this.loadConversations();
        // Never delete a conversation that still owns work: the visible
        // chat, an in-flight generation, or a message queued behind a
        // model switch/switch — the queued send would hit a deleted row
        // and fail with a FOREIGN KEY error.
        const protectedIds = new Set([exceptId, this.currentConversationId, this.generationConversationId]);
        for (const q of this.pendingModelQueue || []) {
            if (q.convId) protectedIds.add(q.convId);
        }
        const emptyChats = this.conversations.filter(c =>
            c.id !== exceptId
            && !protectedIds.has(c.id)
            && (c.message_count ?? 0) === 0
            && (c.file_count ?? 0) === 0
        );
        if (emptyChats.length === 0) return;
        const removed = new Set();
        for (const c of emptyChats) {
            try {
                await conversationService.delete(c.id);
                this._removeComposerDraftFor?.(c.id);
                removed.add(c.id);
            } catch (e) {
                console.warn('[NEW CHAT] failed to delete empty chat', c.id, e);
            }
        }
        if (removed.size > 0) {
            this.conversations = this.conversations.filter(c => !removed.has(c.id));
            this.renderConversationList();
        }
    }

    // Delete chats whose last activity is older than the retention window
    // configured in Settings → Chats. The conversation currently on screen
    // is never deleted. Runs at startup and whenever settings are saved.
    async purgeExpiredChats() {
        try {
            const s = await tauriClient.getUserSettings();
            const days = parseInt(s?.chat_retention_days, 10);
            if (!Number.isFinite(days) || days <= 0) return;
            // Defer while work is in flight: the purge only spares the
            // visible chat, but a generation or a queued model-switch
            // message can target another conversation — deleting it
            // mid-send surfaces as a FOREIGN KEY failure.
            if (this.isGenerating || (this.pendingModelQueue || []).length > 0) return;
            const deleted = await tauriClient.purgeOldConversations(days, this.currentConversationId);
            if (deleted > 0) {
                console.log(`[RETENTION] purged ${deleted} chat(s) older than ${days} days`);
                await this.loadConversations();
                if (this.currentConversationId && !this.conversations.some(c => c.id === this.currentConversationId)) {
                    this.currentConversationId = null;
                    this.messages = [];
                    this.renderMessages();
                    this.updateWelcomeScreen();
                }
                this.renderConversationList();
            }
        } catch (e) {
            console.warn('[RETENTION] purge failed:', e);
        }
    }

    async selectConversation(conversationId) {
        console.log('[FLOW] ENTER selectConversation');
        this.closeOverlayPanels();

        console.log('[STATE] selectConversation() called');
        console.log('[STATE] conversationId:', conversationId);
        console.log('[STATE] currentConversationId before:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);

        if (conversationId === this.currentConversationId) {
            console.log('[SELECT CONVERSATION] already selected, skipping reload');
            return;
        }

        this.debugChatLayout('BEFORE selectConversation');

        console.log('[STATE MUTATION] currentConversationId:');
        console.log('  OLD:', this.currentConversationId);
        console.log('  NEW:', conversationId);
        console.log('  caller: selectConversation()');
        this._saveComposerDraft?.();
        this.currentConversationId = conversationId;

        // Reset episode tracking for new conversation
        this.resetToolTimeline();
        this.endStreamScroll();
        this.streamMarker = null;
        this.streamMarkerParent = null;
        this.pendingModelQueue = [];
        this.removeModelLoadingNote();

        // Clear per-conversation state so the reopened chat behaves exactly
        // like a fresh one: messages are rebuilt by renderMessages(), and the
        // attach tray is refilled with this conversation's linked projects.
        this.messages = [];
        this.attachedFiles = [];
        this.attachedFolders = [];
        this.renderAttachedFiles();

        console.log('[SELECT CONVERSATION] calling renderMessages()');
        await this.renderMessages();
        this._restoreComposerDraft?.();
        this.restoreCtxUsage?.();

        // If this conversation owns the running generation, replay the
        // buffered stream so the user sees it continue where it left off.
        this._replayGenerationQueue(conversationId);
        this.restoreAskUserCards();
        this.restoreApprovalCards();
        this.renderComposerPanel();

        console.log('[SELECT CONVERSATION] calling renderConversationList()');
        this.renderConversationList();
        this.updateCurrentModelDisplay();

        console.log('[SELECT CONVERSATION] calling updateWelcomeScreen()');
        this.updateWelcomeScreen();

        // Restore the projects linked to this conversation, then open the
        // view at the last user message instead of the bottom of the history.
        this.restoreConversationAttachments(conversationId);
        this.loadPasteDocs();
        this.loadActiveSkills();
        this.scrollToLastUserMessage();

        this.debugChatLayout('AFTER selectConversation');

        console.log('[FLOW] EXIT selectConversation');
    }

    // Repopulate the attach tray with the projects linked to the reopened
    // conversation (persisted in conversation_projects server-side), plus the
    // file attachments stored in the attachments table.
    async restoreConversationAttachments(conversationId) {
        try {
            const projects = await tauriClient.getConversationProjects(conversationId);
            if (this.currentConversationId !== conversationId) return; // user switched again
            if (Array.isArray(projects)) {
                this.attachedFolders = projects.map(p => ({
                    id: p.id,
                    name: p.name,
                    path: p.root_path,
                    type: 'folder',
                    fileCount: p.file_count || 0,
                }));
            }
        } catch (e) {
            console.warn('[SELECT CONVERSATION] Failed to load linked projects:', e);
        }

        try {
            const files = await attachmentService.list(conversationId);
            if (this.currentConversationId !== conversationId) return;
            if (Array.isArray(files)) {
                this.attachedFiles = files.map(a => ({
                    id: a.id,
                    name: a.original_name,
                    path: a.file_path,
                    size: a.size_bytes,
                    extension: a.extension || '',
                    type: 'file',
                }));
            }
        } catch (e) {
            console.warn('[SELECT CONVERSATION] Failed to load file attachments:', e);
        }
        this.renderAttachedFiles();
    }

    // Open a loaded conversation at the last user message (same anchor
    // position as during generation) instead of the bottom of the history.
    scrollToLastUserMessage() {
        const container = document.getElementById('messages-container');
        const messagesContent = document.getElementById('messages-content');
        if (!container || !messagesContent) return;

        const userMsgs = messagesContent.querySelectorAll('.message.user');
        const lastUser = userMsgs.length > 0 ? userMsgs[userMsgs.length - 1] : null;

        // Wait one frame so the per-message scroll-to-bottom rAFs queued by
        // addMessageToUI have run; this scroll then wins.
        requestAnimationFrame(() => {
            if (!lastUser || !lastUser.isConnected) {
                this._programmaticScrollTarget = container.scrollHeight - container.clientHeight;
                container.scrollTop = container.scrollHeight;
                return;
            }
            this.lastUserMessageElement = lastUser;
            const cRect = container.getBoundingClientRect();
            const mRect = lastUser.getBoundingClientRect();
            const target = container.scrollTop + (mRect.top - cRect.top) - 13;
            const maxScroll = container.scrollHeight - container.clientHeight;
            const clamped = Math.max(0, Math.min(target, maxScroll));
            this._programmaticScrollTarget = clamped;
            container.scrollTop = clamped;
        });
    }

    async deleteConversation(conversationId) {
        const ok = await this.showConfirmDialog({
            title: t('Delete conversation?'),
            message: t('Are you sure you want to delete this conversation? This cannot be undone.'),
            confirmLabel: t('Delete'),
        });
        if (ok) {
            try {
                await conversationService.delete(conversationId);
                this._removeComposerDraftFor?.(conversationId);
                this.conversations = this.conversations.filter(c => c.id !== conversationId);
                if (this.currentConversationId === conversationId) {
                    console.log('[STATE MUTATION] currentConversationId:');
                    console.log('  OLD:', this.currentConversationId);
                    console.log('  NEW:', null);
                    console.log('  caller: deleteConversation()');
                    this.currentConversationId = null;
                    this.messages = [];
                    this.attachedFiles = [];
                    this.attachedFolders = [];
                    this.renderAttachedFiles();
                    this.renderMessages();
                    this.restoreCtxUsage?.();
                    this.updateWelcomeScreen();
                    this.updateWelcomeGreeting();
                }
                this.renderConversationList();
            } catch (error) {
                console.error('Failed to delete conversation:', error);
            }
        }
    }

    async deleteAllConversations() {
        const ok = await this.showConfirmDialog({
            title: t('Delete all conversations?'),
            message: t('Are you sure you want to delete ALL conversations? This cannot be undone.'),
            confirmLabel: t('Delete all'),
        });
        if (!ok) {
            return;
        }
        
        try {
            const conversations = await conversationService.getAll();
            for (const conversation of conversations) {
                await conversationService.delete(conversation.id);
                this._removeComposerDraftFor?.(conversation.id);
            }
            this.conversations = [];
            console.log('[STATE MUTATION] currentConversationId:');
            console.log('  OLD:', this.currentConversationId);
            console.log('  NEW:', null);
            console.log('  caller: deleteAllConversations()');
            this.currentConversationId = null;
            this.renderConversationList();
            this.renderMessages();
            this.updateWelcomeScreen();
            this.updateWelcomeGreeting();
            console.log('All conversations deleted');
        } catch (error) {
            console.error('Failed to delete all conversations:', error);
        }
    }

    // True while the user is looking at the conversation the generation
    // belongs to. When false, stream events are buffered instead of touching
    // the DOM of whatever chat happens to be open.
    _isViewingGeneration() {
        return !!(this.generationConversationId && this.currentConversationId === this.generationConversationId);
    }

}
