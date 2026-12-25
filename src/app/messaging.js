// AuralyneApp — Message send/dispatch, stats, message actions.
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
export class MessagingMethods {
    generateTitleFromMessage(content) {
        const words = content.split(/\s+/).filter(word => word.length > 0);
        const maxTitleLength = 30; // Maximum characters for title
        let title = '';
        let currentLength = 0;
        
        for (const word of words) {
            const potentialTitle = title ? `${title} ${word}` : word;
            if (potentialTitle.length <= maxTitleLength) {
                title = potentialTitle;
                currentLength = potentialTitle.length;
            } else {
                break;
            }
        }
        
        // If no words fit, use first 30 characters
        if (!title && content.length > 0) {
            title = content.substring(0, maxTitleLength);
        }
        
        return title || 'New Chat';
    }

    async sendMessage() {
        console.log('[FLOW] ENTER sendMessage');
        
        console.log('[STATE] sendMessage() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE sendMessage');
        
        console.log('[DEBUG] === sendMessage START ===');
        const messageInput = document.getElementById('message-input');
        const content = messageInput.value.trim();
        const hasPendingPastes = this.pendingPasteIds().length > 0;

        if (!content && !hasPendingPastes) {
            console.log('[FLOW] EXIT sendMessage (EMPTY CONTENT)');
            return;
        }

        // No model selected/loaded: stop here with a clear prompt instead
        // of letting the inference call fail with a cryptic backend error.
        // The typed text stays in the input for the next attempt.
        const pinnedModel = this.conversations?.find(c => c.id === this.currentConversationId)?.model;
        const effectiveModel = pinnedModel || this.currentModel;
        if (!effectiveModel || effectiveModel === 'None') {
            notifications.warning({
                key: 'no-model-selected',
                title: t('No model selected'),
                description: t('Choose a model before sending a message.'),
            });
            console.log('[FLOW] EXIT sendMessage (NO MODEL)');
            return;
        }

        if (this.isGenerating) {
            // Edit-and-resend flow: the user loaded a previous message into
            // the input via the "Edit" hover action. Sending now cuts the
            // running inference and dispatches the corrected message.
            if (!this._pendingMessageEdit) {
                console.log('[FLOW] EXIT sendMessage (ALREADY GENERATING)');
                return;
            }
            console.log('[EDIT-RESEND] Interrupting generation to resend edited message');
            this.stopGeneration();
            // Wait for the cancelled generation's backend call to fully
            // return before dispatching the new message: its finally-block
            // cleanup must not clobber the new generation's state, and the
            // shared cancel flag must not be reset while the old stream is
            // still tearing down. Bounded so a stuck tool call can't hang
            // the resend forever.
            if (this._activeGenPromise) {
                await Promise.race([
                    this._activeGenPromise.catch(() => {}),
                    new Promise(r => setTimeout(r, 20000)),
                ]);
            }
        }
        
        console.log('[SEND] currentConversationId:', this.currentConversationId);
        console.log('[SEND] messages.length:', this.messages.length);
        
        console.log('[DEBUG] sendMessage currentConversationId BEFORE check:', this.currentConversationId);
        
        // Only create new conversation if currentConversationId is null
        // NOT if messages.length === 0 (empty conversation is still valid)
        if (!this.currentConversationId) {
            console.log('[SEND] newConversation() WILL BE CALLED (currentConversationId === null)');
            await this.newConversation();
            console.log('[DEBUG] sendMessage currentConversationId AFTER newConversation:', this.currentConversationId);
        } else {
            console.log('[SEND] newConversation() WILL NOT BE CALLED (currentConversationId !== null)');
        }
        
        console.log('[DEBUG] sendMessage currentConversationId FINAL:', this.currentConversationId);
        console.log('[DEBUG] sendMessage currentModel:', this.currentModel);
        console.log('[SEND] conversation ID used for send:', this.currentConversationId);
        
        console.log('[TRANSITION] sendMessage BEFORE addMessageToUI');
        console.log('  currentConversationId:', this.currentConversationId);
        console.log('  messages.length:', this.messages.length);
        
        try {
            // Collect attachment file paths and pending Paste Vault documents
            const attachmentPaths = this.attachedFiles.map(f => f.path);
            const pasteIds = this.pendingPasteIds();

            // Add user message to UI (a paste-only message shows a placeholder)
            this.addMessageToUI('user', content || '📄 ' + t('Pasted document'));
            // Pixel wildlife scatters out of the chat column on every send.
            window.dispatchEvent(new CustomEvent('auralyne:message-sent'));
            messageInput.value = '';
            this._clearComposerDraft?.();
            this._updateCharCount?.();
            this.autoResizeMessageInput();

            // Clear attachments after sending
            this.clearAttachments();

            // The edit-resend intent is consumed by this send.
            this._pendingMessageEdit = false;
            
            console.log('[TRANSITION] after user message state mutation');
            console.log('  currentConversationId:', this.currentConversationId);
            console.log('  messages.length:', this.messages.length);

            // Switch from welcome screen to conversation view immediately,
            // even when the message ends up queued behind model loading.
            const welcomeScreen = document.getElementById('welcome-screen');
            if (welcomeScreen && welcomeScreen.classList.contains('active') && this.messages.length === 1) {
                welcomeScreen.classList.add('fading-out');
                // Wait for fade out animation to complete before updating state
                await new Promise(resolve => setTimeout(resolve, 300));
            }

            this.updateWelcomeScreen();

            // Re-anchor the user message now that the conversation layout is
            // visible: the rAF inside addMessageToUI fired while the layout was
            // still hidden (welcome fade), producing a wrong scroll position.
            if (this.lastUserMessageElement) {
                const mc = document.getElementById('messages-container');
                const bs = document.getElementById('bottom-spacer');
                if (mc && bs) {
                    requestAnimationFrame(() => {
                        this.anchorToUserMessage(mc, this.lastUserMessageElement, bs);
                    });
                }
            }

            // Only a real model switch must hold the message: the backend
            // lazy-starts llama-server on the first send, so a merely
            // "loading" status (server simply off) must NOT queue — that
            // would deadlock: the queue only drains when /health reports
            // ready, which requires the server the queued message was
            // supposed to start.
            if (this.isSwitchingModel) {
                this.pendingModelQueue.push({ content, attachmentPaths, pasteIds, convId: this.currentConversationId });
                this.showModelLoadingNote();
                this.updateSendButtonState();
                console.log('[QUEUE] Model switch in progress (' + this.modelStatus + '), message queued');
                return;
            }

            // Per-conversation model: if this chat pins a model different
            // from the loaded one, switch first — selectModel blocks until
            // llama-server is ready, then the message goes through normally.
            const convForModel = this.conversations.find(c => c.id === this.currentConversationId);
            const pinnedModel = convForModel?.model || '';
            if (pinnedModel && pinnedModel !== this.currentModel) {
                console.log('[MODEL] Conversation pins', pinnedModel, '- switching loaded model');
                await this.selectModel(pinnedModel, pinnedModel, 'auralyne');
            }

            await this._trackGen(this.dispatchMessage(content, attachmentPaths, null, pasteIds));
            // Documents are now referenced by the conversation — refresh chips
            // so pending badges turn into read-status badges.
            this.loadPasteDocs();

        } catch (error) {
            console.error('Failed to send message:', error);
            this.setGenerating(false);
            this._genEventQueue = null;
            this.generationConversationId = null;
            this.endStreamScroll();
            this.updateSendButtonState();
            this.showWorkingIndicator('error');
            notifications.error({
                title: t('Message failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        }
        
        console.log('[DEBUG] === sendMessage END ===');
        console.log('[FLOW] EXIT sendMessage');
    }

    showModelLoadingNote() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent || document.getElementById('model-loading-note')) return;

        const note = document.createElement('div');
        note.id = 'model-loading-note';
        note.className = 'model-loading-note';
        // API engines have no local model to load - the wait is the backend
        // flipping engines (and stopping llama-server), so say that instead.
        const text = this.modelSwitchKind === 'api'
            ? 'Switching to the API model. Your message will be sent automatically.'
            : 'The model is currently loading. Your message will be sent automatically.';
        note.innerHTML = '<span class="model-loading-spinner"></span> ' + text;
        messagesContent.appendChild(note);
        // No scroll here: the user-message anchor already positioned the view,
        // and jumping to scrollHeight would land on the bottom spacer.
    }

    removeModelLoadingNote() {
        const note = document.getElementById('model-loading-note');
        if (note) note.remove();
    }

    async flushModelQueue() {
        if (this.isGenerating || this.isSwitchingModel || this.modelStatus !== 'ready') return;
        if (this.pendingModelQueue.length === 0) return;

        this.removeModelLoadingNote();
        const next = this.pendingModelQueue.shift();
        await this._trackGen(this.dispatchMessage(next.content, next.attachmentPaths, next.convId, next.pasteIds));

        // Chain the next queued message, if any
        this.flushModelQueue();
    }

    // Tracks the in-flight generation promise so an edit-and-resend can wait
    // for the cancelled generation to fully unwind before dispatching the
    // corrected message.
    _trackGen(promise) {
        this._activeGenPromise = promise;
        const clear = () => {
            if (this._activeGenPromise === promise) this._activeGenPromise = null;
        };
        promise.then(clear, clear);
        return promise;
    }

    async dispatchMessage(content, attachmentPaths, convIdOverride = null, pasteIds = null) {
        // Snapshot everything the generation owns: the user may switch to
        // another chat while we await, so currentConversationId/model/mode
        // can change mid-flight. The generation keeps writing to ITS
        // conversation; stream events are buffered while detached.
        const genConvId = convIdOverride || this.currentConversationId;
        const genModel = this.currentModel;
        const genMode = this.currentMode;
        const genThinking = this.thinkingMode;
        const genFolders = [...this.attachedFolders];
        this.generationConversationId = genConvId;
        this._genEventQueue = [];
        const genSeq = ++this._genSeq;
        const viewingAtStart = this.currentConversationId === genConvId;

        try {
            // Create placeholder for assistant message — only when the
            // generation's conversation is the one on screen. Otherwise the
            // stream events are buffered and replayed on select.
            if (viewingAtStart) {
                this.addMessageToUI('assistant', '');
                this.resetToolTimeline();
            }

            this.setGenerating(true);
            this.autoScrollEnabled = true; // Reset auto-scroll when starting generation
            this.streamScrollEnabled = true;
            this._streamUpRecovery = false;
            this.updateSendButtonState();
            if (viewingAtStart) {
                this.showWorkingIndicator('waiting');
            }

            // Initialize generation statistics
            this.generationTokens = 0;
            this.generationStartTime = Date.now();
            this.generationEndTime = null;
            this.pendingGenerationStats = null; // Store stats received before DOM is ready

            // Use validated thinking mode state, not the toggle HTML element
            // The toggle should reflect the validated state via updateThinkingModeForModel()
            const thinkingMode = genThinking;

            console.log('[Frontend] Sending message with thinking_mode:', thinkingMode);
            console.log('[Frontend] Current model:', genModel);

            // Persist every pinned project into this conversation's links so
            // the attach tray is restored on reopen and project tools keep
            // working. Idempotent: re-linking an already linked project is a
            // no-op (INSERT OR IGNORE).
            if (genFolders.length > 0 && genConvId) {
                for (const folder of genFolders) {
                    try {
                        await tauriClient.setActiveProject(folder.id, genConvId);
                    } catch (e) {
                        console.warn('[PROJECT] Failed to link project to conversation:', e);
                    }
                }
            }

            // Send message to backend (streaming will be handled via events)
            const response = await messageService.send(
                genConvId,
                content,
                genModel,
                2000,
                0.7,
                0.9,
                thinkingMode,
                attachmentPaths.length > 0 ? attachmentPaths : null,
                genMode,
                pasteIds && pasteIds.length > 0 ? pasteIds : null
            );

            console.log('[Frontend] Message sent successfully');
            const stillCurrent = this._genSeq === genSeq;
            if (stillCurrent) {
                this.setGenerating(false);
                this.endStreamScroll();
            }
            // Refresh paste chips: sent documents become "referenced" but
            // must stay visible in the bar like files and projects.
            this.loadPasteDocs();
            const viewingGen = this.currentConversationId === genConvId;
            if (stillCurrent && viewingGen) {
                this.hideWorkingIndicator();
                // Show generation statistics for the last assistant message
                this.showGenerationStats();
            }
            if (stillCurrent) {
                this.generationEndTime = Date.now();
                this.updateSendButtonState();
            }

            // Ping the user when a generation finishes while the window is
            // unfocused — long runs otherwise complete silently.
            if (stillCurrent && document.hidden) {
                const convTitle = this.conversations.find(c => c.id === genConvId)?.title;
                notifications.info({
                    title: t('Response ready'),
                    message: convTitle || t('Untitled'),
                    duration: 8000,
                });
            }

            // Update conversation title if it's first message — always on the
            // generation's conversation, even if the user is viewing another.
            // The title is generated by the model itself (short summary), not
            // truncated user text. Only one attempt per conversation.
            const conversation = this.conversations.find(c => c.id === genConvId);
            if (conversation && conversation.title === 'New Chat') {
                this._titleAttempted = this._titleAttempted || new Set();
                if (!this._titleAttempted.has(genConvId)) {
                    this._titleAttempted.add(genConvId);
                    let newTitle = null;
                    try {
                        newTitle = (await conversationService.generateTitle(genConvId) || '')
                            .replace(/[\r\n"'`]+/g, ' ').replace(/\s+/g, ' ').trim();
                        if (newTitle.length > 60) newTitle = newTitle.substring(0, 60).trim();
                        if (!newTitle || /^new chat$/i.test(newTitle)) newTitle = null;
                    } catch (titleErr) {
                        console.warn('[TITLE] AI title generation failed:', titleErr);
                    }
                    if (newTitle) {
                        console.log('Updating conversation title to "' + newTitle + '"');
                        await conversationService.updateTitle(genConvId, newTitle);
                        conversation.title = newTitle;
                        this.renderConversationList();
                    }
                }
            }

        } catch (error) {
            console.error('Failed to send message:', error);
            if (this._genSeq === genSeq) {
                this.setGenerating(false);
                this.endStreamScroll();
                this.updateSendButtonState();
                if (this.currentConversationId === genConvId) {
                    this.showWorkingIndicator('error');
                }
            }
            notifications.error({
                title: t('Message failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        } finally {
            // Any tool line still "running" here was cut short by an error or
            // a late/missing completion event. Only touch the DOM of the
            // conversation being viewed; the generation's own state is reset.
            // A superseded generation (stopped then resent) must not clear
            // the state of the generation that replaced it.
            if (this._genSeq === genSeq) {
                if (this.currentConversationId === genConvId) {
                    this.finalizeToolTimeline('interrupted');
                    this.finalizeTaskflow && this.finalizeTaskflow();
                } else {
                    this.resetToolTimeline();
                }
                this._genEventQueue = null;
                this.generationConversationId = null;
                // Dispatch the next queued message, if any
                this.flushModelQueue();
            }
        }
    }

    showGenerationStats() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        // Final pass on code blocks: syntax highlighting + header/copy chrome
        // (streaming only wraps, highlighting runs once here).
        this.enhanceCodeBlocks(lastMessage);

        // Use pending stats if available, otherwise show placeholder
        const stats = this.pendingGenerationStats;

        // Add action bar with stats after generation completes
        this.attachMessageActions(lastMessage, stats);
    }

    // Collapse very long user messages to ~7 lines with a "See all"
    // toggle. Expansion grows the bubble naturally (pushes content below,
    // works during generation); collapsing restores the clamp so no empty
    // gap is left behind.
    setupUserMessageCollapse(messageEl) {
        const contentEl = messageEl.querySelector('.message-content');
        if (!contentEl || messageEl.dataset.collapseSetup) return;
        messageEl.dataset.collapseSetup = '1';

        // Measure after layout: clamp to 7 rendered lines.
        requestAnimationFrame(() => {
            const lineHeight = parseFloat(getComputedStyle(contentEl).lineHeight) || 24;
            const clampPx = Math.ceil(lineHeight * 7);
            contentEl.style.maxHeight = clampPx + 'px';
            contentEl.style.overflow = 'hidden';
            contentEl.style.position = 'relative';

            if (contentEl.scrollHeight <= clampPx + 12) {
                // Short enough: release the clamp entirely.
                contentEl.style.maxHeight = '';
                contentEl.style.overflow = '';
                contentEl.style.position = '';
                return;
            }

            messageEl.classList.add('user-message-collapsible');

            // Fade gradient at the bottom of the clamped area.
            const fade = document.createElement('div');
            fade.className = 'user-message-fade';
            contentEl.appendChild(fade);

            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'user-message-toggle';
            btn.textContent = t('See all');
            messageEl.appendChild(btn);

            let expanded = false;
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                expanded = !expanded;
                if (expanded) {
                    contentEl.style.maxHeight = 'none';
                    fade.style.display = 'none';
                    btn.textContent = t('Show less');
                    messageEl.classList.add('user-message-expanded');
                } else {
                    contentEl.style.maxHeight = clampPx + 'px';
                    fade.style.display = '';
                    btn.textContent = t('See all');
                    messageEl.classList.remove('user-message-expanded');
                }
            });
        });
    }

    // Delete a single persisted message, then rebuild the view from the DB
    // so tool timelines, stats and ordering stay consistent.
    async _deleteChatMessage(messageEl) {
        const mid = messageEl.dataset.messageId ? Number(messageEl.dataset.messageId) : null;
        if (!mid) {
            notifications.info({ title: t('Delete message'), message: t('Message not saved yet') });
            return;
        }
        const ok = await this.showConfirmDialog({
            title: t('Delete message'),
            message: t('Delete this message? This cannot be undone.'),
            confirmLabel: t('Delete'),
        });
        if (!ok) return;
        try {
            await messageService.delete(mid);
            await this.renderMessages();
            this.renderConversationList?.();
        } catch (e) {
            notifications.error({ title: t('Delete message'), message: String(e) });
        }
    }

    // "Delete from here": remove this user message and everything after it,
    // then rebuild so the conversation ends at the previous exchange.
    async _truncateChatFrom(messageEl) {
        const mid = messageEl.dataset.messageId ? Number(messageEl.dataset.messageId) : null;
        if (!mid) {
            notifications.info({ title: t('Delete from here'), message: t('Message not saved yet') });
            return;
        }
        const ok = await this.showConfirmDialog({
            title: t('Delete from here'),
            message: t('Delete this message and everything after it? This cannot be undone.'),
            confirmLabel: t('Delete'),
        });
        if (!ok) return;
        try {
            await messageService.deleteFrom(mid);
            await this.renderMessages();
            this.renderConversationList?.();
        } catch (e) {
            notifications.error({ title: t('Delete from here'), message: String(e) });
        }
    }

    // Hover actions under a user message: copy the raw text or load it back
    // into the input bar for an edit-and-resend. The generation keeps running
    // while the user edits; pressing send interrupts it and dispatches the
    // corrected message (see sendMessage / _pendingMessageEdit).
    attachUserMessageActions(messageEl, rawContent) {
        if (!rawContent || messageEl.querySelector('.user-message-actions')) return;

        const bar = document.createElement('div');
        bar.className = 'message-actions user-message-actions';
        bar.innerHTML = `
            <button type="button" class="action-btn user-copy-btn" title="${t('Copy message')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
                </svg>
                <span>${t('Copy')}</span>
            </button>
            <button type="button" class="action-btn user-edit-btn" title="${t('Edit and resend')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"></path>
                </svg>
                <span>${t('Edit')}</span>
            </button>
            <button type="button" class="action-btn user-delete-btn" title="${t('Delete message')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>
                </svg>
                <span>${t('Delete')}</span>
            </button>
            <button type="button" class="action-btn user-truncate-btn" title="${t('Delete from here')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 13h10l1-13"/>
                </svg>
                <span>${t('Cut')}</span>
            </button>
        `;
        messageEl.appendChild(bar);

        const copyBtn = bar.querySelector('.user-copy-btn');
        copyBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            navigator.clipboard.writeText(rawContent).then(() => {
                copyBtn.classList.add('copied');
                setTimeout(() => copyBtn.classList.remove('copied'), 1200);
            }).catch(err => console.warn('[USER MSG] Copy failed:', err));
        });

        const editBtn = bar.querySelector('.user-edit-btn');
        editBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            const input = document.getElementById('message-input');
            if (!input) return;
            input.value = rawContent;
            this.autoResizeMessageInput();
            this._updateCharCount?.();
            input.focus();
            const len = input.value.length;
            input.setSelectionRange(len, len);
            // Marks the next send as an edit-resend: it will interrupt the
            // running generation instead of being dropped.
            this._pendingMessageEdit = true;
            this.updateSendButtonState();
        });

        const deleteBtn = bar.querySelector('.user-delete-btn');
        deleteBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            this._deleteChatMessage(messageEl);
        });

        const truncateBtn = bar.querySelector('.user-truncate-btn');
        truncateBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            this._truncateChatFrom(messageEl);
        });
    }

    // Action bar under an assistant message: copy + regenerate + optional
    // generation stats. Shared by the live path (showGenerationStats) and the
    // reload path (renderMessages restores it on the last answer).
    attachMessageActions(messageEl, stats = null, { showStats = true } = {}) {
        if (!messageEl || messageEl.querySelector('.message-actions')) return;

        const tokensText = stats ? `${stats.generated_tokens} tokens` : '-- tokens';
        const hasSpeed = stats && typeof stats.tokens_per_second === 'number' && stats.tokens_per_second > 0;
        const speedText = hasSpeed ? `${stats.tokens_per_second.toFixed(1)} tok/s` : null;
        const rawMd = messageEl.dataset.rawMarkdown || messageEl.dataset.streamedMd || '';
        const isAssistant = messageEl.classList.contains('assistant');
        const rating = Number(messageEl.dataset.rating || 0);

        const actionsDiv = document.createElement('div');
        actionsDiv.className = 'message-actions';
        actionsDiv.innerHTML = `
            <button class="action-btn copy-btn" title="${t('Copy')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
                </svg>
            </button>
            ${rawMd.trim() ? `<button class="action-btn copy-md-btn" title="${t('Copy as Markdown')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M4 7V5h16v2"/><path d="M12 5v14"/><path d="m8 19 4 2 4-2"/>
                </svg>
            </button>` : ''}
            ${isAssistant ? `
            <button class="action-btn rate-up${rating === 1 ? ' rated' : ''}" data-rating="1" title="${t('Good response')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M7 10v12"/><path d="M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z"/>
                </svg>
            </button>
            <button class="action-btn rate-down${rating === -1 ? ' rated' : ''}" data-rating="-1" title="${t('Bad response')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M17 14V2"/><path d="M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88Z"/>
                </svg>
            </button>` : ''}
            <button class="action-btn regenerate-btn" title="${t('Regenerate')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="23 4 23 10 17 10"></polyline>
                    <polyline points="1 20 1 14 7 14"></polyline>
                    <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path>
                </svg>
            </button>
            <button class="action-btn msg-delete-btn" title="${t('Delete message')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>
                </svg>
            </button>
            ${showStats ? `<div class="message-stats">
                <span class="stat-item tokens-count">${tokensText}</span>
                ${speedText ? `<span class="stat-item tokens-speed">${speedText}</span>` : ''}
            </div>` : ''}
        `;
        messageEl.appendChild(actionsDiv);

        const deleteBtn = actionsDiv.querySelector('.msg-delete-btn');
        if (deleteBtn) {
            deleteBtn.addEventListener('click', () => this._deleteChatMessage(messageEl));
        }

        const regenerateBtn = actionsDiv.querySelector('.regenerate-btn');
        if (regenerateBtn) {
            regenerateBtn.addEventListener('click', () => this.regenerateLastResponse());
        }

        const copyBtn = actionsDiv.querySelector('.copy-btn');
        if (copyBtn) {
            copyBtn.addEventListener('click', () => this.copyMessageContent(messageEl, copyBtn));
        }

        const copyMdBtn = actionsDiv.querySelector('.copy-md-btn');
        if (copyMdBtn && rawMd.trim()) {
            copyMdBtn.addEventListener('click', () => {
                navigator.clipboard.writeText(rawMd).then(() => {
                    copyMdBtn.classList.add('copied');
                    setTimeout(() => copyMdBtn.classList.remove('copied'), 1200);
                }).catch(err => console.warn('[COPY MD] Failed:', err));
            });
        }

        if (isAssistant) {
            const rateBtns = actionsDiv.querySelectorAll('.rate-up, .rate-down');
            const paintRating = (value) => {
                rateBtns.forEach(b => {
                    const v = Number(b.dataset.rating);
                    b.classList.toggle('rated', value === v);
                    b.classList.toggle('rated-up', value === 1 && v === 1);
                    b.classList.toggle('rated-down', value === -1 && v === -1);
                });
            };
            rateBtns.forEach(btn => {
                btn.addEventListener('click', async () => {
                    const want = Number(btn.dataset.rating);
                    const current = Number(messageEl.dataset.rating || 0);
                    const next = current === want ? 0 : want;
                    const prev = current;
                    messageEl.dataset.rating = next;
                    paintRating(next);
                    try {
                        // Live bubbles may not know their DB id yet — the
                        // backend falls back to the latest assistant row.
                        const mid = messageEl.dataset.messageId ? Number(messageEl.dataset.messageId) : null;
                        await messageService.rate(this.currentConversationId, mid, next);
                    } catch (e) {
                        messageEl.dataset.rating = prev;
                        paintRating(prev);
                        console.warn('[RATING] Failed to save rating:', e);
                    }
                });
            });
        }
    }

}
