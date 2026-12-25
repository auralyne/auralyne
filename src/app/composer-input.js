// AuralyneApp — Message input shim, send button, generation controls, conversation filter.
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
export class ComposerInputMethods {
    // ------------------------------------------------------------------
    // Composer input shim
    //
    // #message-input is a <div contenteditable> (replaced the textarea so
    // skill mentions can sit inline in the text flow). Everything else in
    // the app still uses the textarea API, so this installs compatible
    // .value / .selectionStart / .selectionEnd / .setSelectionRange on the
    // element. Mention islands (.skill-mention, contenteditable=false)
    // are excluded from the serialized value — they are UI, not prompt.
    // ------------------------------------------------------------------
    _installMessageInputShim() {
        const input = document.getElementById('message-input');
        if (!input || input.__ceShimInstalled) return;
        input.__ceShimInstalled = true;

        const BLOCK_TAGS = new Set([
            'DIV', 'P', 'LI', 'BLOCKQUOTE', 'PRE',
            'H1', 'H2', 'H3', 'H4', 'H5', 'H6',
            'UL', 'OL', 'TABLE', 'THEAD', 'TBODY', 'TR',
            'SECTION', 'ARTICLE', 'HEADER', 'FOOTER', 'HR',
        ]);
        const isMention = (n) =>
            !!n && n.nodeType === Node.ELEMENT_NODE
            && n.classList && n.classList.contains('skill-mention');

        // Serialized text of a node — mentions contribute nothing.
        const nodeText = (node) => {
            if (node.nodeType === Node.TEXT_NODE) return node.data;
            if (node.nodeType !== Node.ELEMENT_NODE || isMention(node)) return '';
            if (node.tagName === 'BR') return '\n';
            let s = '';
            node.childNodes.forEach(ch => { s += nodeText(ch); });
            if (BLOCK_TAGS.has(node.tagName)) s += '\n';
            return s;
        };
        const serialize = () => {
            let s = '';
            input.childNodes.forEach(ch => { s += nodeText(ch); });
            return s;
        };
        // Serialized length of a node (same rules as nodeText).
        const nodeLen = (node) => nodeText(node).length;

        // Serialized offset of a DOM position (node, offset).
        const offsetOfPosition = (node, offset) => {
            if (node === input) {
                let len = 0;
                const kids = input.childNodes;
                for (let i = 0; i < offset && i < kids.length; i++) {
                    len += nodeLen(kids[i]);
                }
                return len;
            }
            let len = 0;
            let found = false;
            const visit = (n) => {
                if (found) return;
                if (n === node) {
                    if (n.nodeType === Node.TEXT_NODE) {
                        len += Math.min(offset, n.data.length);
                    } else if (n.nodeType === Node.ELEMENT_NODE) {
                        for (let i = 0; i < offset && i < n.childNodes.length; i++) {
                            len += nodeLen(n.childNodes[i]);
                        }
                    }
                    found = true;
                    return;
                }
                if (n.nodeType === Node.TEXT_NODE) { len += n.data.length; return; }
                if (n.nodeType !== Node.ELEMENT_NODE || isMention(n)) return;
                if (n.tagName === 'BR') { len += 1; return; }
                for (const ch of n.childNodes) { visit(ch); if (found) return; }
                if (BLOCK_TAGS.has(n.tagName)) len += 1;
            };
            for (const ch of input.childNodes) { visit(ch); if (found) break; }
            return found ? len : serialize().length;
        };

        // Last editable text position — fallback caret target.
        const lastTextPosition = () => {
            const walker = document.createTreeWalker(input, NodeFilter.SHOW_TEXT);
            let last = null, n;
            while ((n = walker.nextNode())) {
                if (!n.parentElement || !n.parentElement.closest('.skill-mention')) last = n;
            }
            return last ? [last, last.data.length] : [input, input.childNodes.length];
        };

        // DOM position (node, offset) for a serialized offset.
        const positionAtOffset = (target) => {
            let remaining = Math.max(0, target);
            let result = null;
            const visit = (n) => {
                if (result) return;
                if (n.nodeType === Node.TEXT_NODE) {
                    const l = n.data.length;
                    if (remaining <= l) { result = [n, remaining]; return; }
                    remaining -= l;
                    return;
                }
                if (n.nodeType !== Node.ELEMENT_NODE || isMention(n)) return;
                if (n.tagName === 'BR') {
                    if (remaining === 0) {
                        const parent = n.parentNode;
                        result = [parent, [...parent.childNodes].indexOf(n)];
                    } else {
                        remaining -= 1;
                    }
                    return;
                }
                for (const ch of n.childNodes) { visit(ch); if (result) return; }
                if (BLOCK_TAGS.has(n.tagName)) {
                    if (remaining === 0) {
                        // Caret just before this block's trailing newline:
                        // put it at the end of the block's content.
                        const last = n.lastChild;
                        result = (last && last.nodeType === Node.TEXT_NODE)
                            ? [last, last.data.length]
                            : [n, n.childNodes.length];
                    } else {
                        remaining -= 1;
                    }
                }
            };
            for (const ch of input.childNodes) { visit(ch); if (result) break; }
            return result || lastTextPosition();
        };

        Object.defineProperty(input, 'value', {
            get: serialize,
            set(v) {
                // Keep skill mentions: they belong to the conversation,
                // not to the draft (same as the old chip row, which
                // survived value='' clears after a send).
                const mentions = [...input.childNodes].filter(isMention);
                input.textContent = '';
                const text = String(v ?? '');
                if (text) {
                    const frag = document.createDocumentFragment();
                    text.split('\n').forEach((line, i) => {
                        if (i > 0) frag.appendChild(document.createElement('br'));
                        frag.appendChild(document.createTextNode(line));
                    });
                    input.appendChild(frag);
                }
                const ref = input.firstChild;
                mentions.forEach(m => input.insertBefore(m, ref));
                syncEmptyClass();
                // Keep the caret usable: mentions are zero-width in the
                // serialized text, so the end of the value is the position
                // right after the last mention — never before it. Callers
                // that need a different caret override it right after.
                if (document.activeElement === input) {
                    const end = serialize().length;
                    input.setSelectionRange(end, end);
                }
            },
            configurable: true,
        });

        const selOffset = (which) => {
            const sel = window.getSelection();
            if (!sel || !sel.rangeCount) return serialize().length;
            const node = which === 'start' ? sel.anchorNode : sel.focusNode;
            const off = which === 'start' ? sel.anchorOffset : sel.focusOffset;
            if (!node || (node !== input && !input.contains(node))) return serialize().length;
            return offsetOfPosition(node, off);
        };
        Object.defineProperty(input, 'selectionStart', {
            get: () => Math.min(selOffset('start'), selOffset('end')),
            set(v) { input.setSelectionRange(v, v); },
            configurable: true,
        });
        Object.defineProperty(input, 'selectionEnd', {
            get: () => Math.max(selOffset('start'), selOffset('end')),
            set(v) { input.setSelectionRange(input.selectionStart, v); },
            configurable: true,
        });
        input.setSelectionRange = (start, end = start) => {
            input.focus();
            const sel = window.getSelection();
            const [sn, so] = positionAtOffset(start);
            const [en, eo] = positionAtOffset(end);
            try {
                sel.setBaseAndExtent(sn, so, en, eo);
            } catch (_) {
                const r = document.createRange();
                r.setStart(sn, so);
                r.setEnd(en, eo);
                sel.removeAllRanges();
                sel.addRange(r);
            }
        };

        // Placeholder state: contenteditable leaves stray <br>/<div>
        // behind when emptied, so :empty alone is unreliable — mirror
        // the serialized text emptiness into a class.
        const syncEmptyClass = () => {
            // Mentions count as visible content — no placeholder over them.
            const empty = serialize().trim() === ''
                && !input.querySelector('.skill-mention');
            input.classList.toggle('is-empty', empty);
        };
        input.addEventListener('input', syncEmptyClass);
        input.__syncEmptyClass = syncEmptyClass;
        syncEmptyClass();

        // Skill-mention sync: mentions are contenteditable=false islands —
        // if the user deletes one, deactivate the skill instead of leaving
        // an invisible active skill; if a mention is missing while its
        // skill is still active, restore it.
        input.addEventListener('input', () => {
            const present = new Set(
                [...input.querySelectorAll('.skill-mention')]
                    .map(m => m.dataset.skillId)
            );
            let changed = false;
            for (const s of [...(this.activeSkills || [])]) {
                if (!present.has(s.id)) {
                    changed = true;
                    this.deactivateSkill(s.id);
                }
            }
            if (!changed) {
                const missing = (this.activeSkills || [])
                    .filter(s => !present.has(s.id));
                if (missing.length) this.renderSkillChips();
            }
        });
    }

    autoResizeMessageInput() {
        const input = document.getElementById('message-input');
        if (!input) return;
        input.style.height = 'auto';
        const maxH = 120;
        const target = Math.min(input.scrollHeight, maxH);
        input.style.height = target + 'px';
        input.style.overflowY = input.scrollHeight > maxH ? 'auto' : 'hidden';
    }

    // ---- Per-conversation composer drafts (localStorage) ----
    _drafts() {
        try { return JSON.parse(localStorage.getItem('auralyne_drafts') || '{}'); }
        catch { return {}; }
    }

    _draftKey() {
        return String(this.currentConversationId ?? 'new');
    }

    _writeDrafts(drafts) {
        try { localStorage.setItem('auralyne_drafts', JSON.stringify(drafts)); }
        catch { /* storage full/blocked — drafts are best-effort */ }
    }

    _saveComposerDraft() {
        const input = document.getElementById('message-input');
        if (!input) return;
        const drafts = this._drafts();
        const text = input.value || '';
        if (text.trim()) drafts[this._draftKey()] = text;
        else delete drafts[this._draftKey()];
        this._writeDrafts(drafts);
    }

    _updateCharCount() {
        const el = document.getElementById('char-count');
        const input = document.getElementById('message-input');
        if (!el || !input) return;
        const len = (input.value || '').length;
        if (!len) {
            el.classList.add('hidden');
            el.textContent = '';
            return;
        }
        el.textContent = len >= 1000 ? (len / 1000).toFixed(1).replace(/\.0$/, '') + 'k' : String(len);
        el.title = t('{n} characters', { n: len.toLocaleString() });
        el.classList.remove('hidden');
    }

    _restoreComposerDraft() {
        const input = document.getElementById('message-input');
        if (!input) return;
        input.value = this._drafts()[this._draftKey()] || '';
        this.autoResizeMessageInput();
        this.updateSendButtonState();
        this.updateSkillMenu();
        this._updateCharCount();
    }

    _clearComposerDraft() {
        this._removeComposerDraftFor(this.currentConversationId);
        // A send from the welcome screen stores its draft under 'new' before
        // the conversation id exists — drop that key too.
        const drafts = this._drafts();
        delete drafts['new'];
        this._writeDrafts(drafts);
    }

    _removeComposerDraftFor(conversationId) {
        if (conversationId == null) return;
        const drafts = this._drafts();
        delete drafts[String(conversationId)];
        this._writeDrafts(drafts);
    }

    updateSendButtonState() {
        const sendBtn = document.getElementById('send-btn');
        if (!sendBtn) return;

        // Remove all states
        sendBtn.classList.remove('disabled', 'generating', 'switching', 'ready');
        sendBtn.removeAttribute('title');

        // Reset icon
        const sendIcon = sendBtn.querySelector('.send-icon');
        const stopIcon = sendBtn.querySelector('.stop-icon');
        if (sendIcon) sendIcon.classList.remove('hidden');
        if (stopIcon) stopIcon.classList.add('hidden');

        // An edited message awaiting resend turns the button back into a
        // send action: clicking it interrupts the running generation.
        const editResend = this.isGenerating && this._pendingMessageEdit;

        if (this.isGenerating && !editResend) {
            // Generating state - show stop button
            sendBtn.classList.add('generating');
            sendBtn.title = t('Stop generation');
            if (sendIcon) sendIcon.classList.add('hidden');
            if (stopIcon) stopIcon.classList.remove('hidden');
        } else if (this.isSwitchingModel || this.modelStatus === 'loading') {
            // Model is loading: sending stays possible, the message is queued
            // and dispatched automatically once the model is ready.
            sendBtn.classList.remove('disabled');
            sendBtn.classList.add('switching');
            sendBtn.title = t('Loading model - your message will be sent automatically');
        } else {
            // Normal state - check if input has content AND model is ready
            const input = document.getElementById('message-input');
            const hasContent = input && input.value.trim().length > 0;
            const modelReady = this.modelStatus === 'ready';

            if (!hasContent || !modelReady) {
                sendBtn.classList.add('disabled');
                sendBtn.title = modelReady ? t('Type a message') : t('Loading model...');
            } else {
                // Ready to send - with content and model ready
                sendBtn.classList.add('ready');
                sendBtn.title = t('Send');
            }
        }
    }

    stopGeneration() {
        console.log('[GENERATION] Stopping generation');
        // Tell the backend to cancel: generate_stream drops the HTTP connection
        // and llama-server stops decoding within ~1s (no process kill).
        // Target THIS generation's conversation: the backend keeps a
        // per-conversation cancel token, so a bare call would cancel
        // nothing (or the wrong chat).
        tauriClient.cancelGeneration(this.generationConversationId || this.currentConversationId).catch(err => {
            console.warn('[GENERATION] cancel_generation failed:', err);
        });
        if (this.abortController) {
            this.abortController.abort();
            this.abortController = null;
        }
        const viewingGen = this._isViewingGeneration();
        this.setGenerating(false);
        this._genEventQueue = null;
        this.generationConversationId = null;
        this.endStreamScroll();
        this.updateSendButtonState();
        if (viewingGen) {
            this.hideWorkingIndicator();
            this.finalizeToolTimeline('cancelled');
            this.finalizeTaskflow && this.finalizeTaskflow();
            this.markGenerationInterrupted();

            // Finalize whatever code blocks were streamed before the stop.
            const stopMessagesContent = document.getElementById('messages-content');
            const stopLastMessage = stopMessagesContent?.querySelector('.message.assistant:last-child');
            if (stopLastMessage) this.enhanceCodeBlocks(stopLastMessage);

            // Remove the loading indicator from the last assistant message
            const messagesContent = document.getElementById('messages-content');
            if (messagesContent) {
                const lastMessage = messagesContent.lastElementChild;
                if (lastMessage && lastMessage.classList.contains('message') && lastMessage.classList.contains('assistant')) {
                    const loadingIndicator = lastMessage.querySelector('.loading-indicator');
                    if (loadingIndicator) {
                        loadingIndicator.remove();
                    }
                }
            }
        } else {
            this.resetToolTimeline();
        }
    }

    markGenerationInterrupted() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage || lastMessage.querySelector('.generation-interrupted')) return;
        const note = document.createElement('div');
        note.className = 'generation-interrupted';
        note.textContent = t('Generation interrupted');
        lastMessage.appendChild(note);
    }

    initMessageControls() {
        console.log('Initializing message controls...');
        
        // Send button
        const sendBtn = document.getElementById('send-btn');
        if (sendBtn) {
            sendBtn.addEventListener('click', () => {
                // While an edited message is pending resend, the button acts
                // as "send" (interrupt + resend) instead of "stop".
                if (this.isGenerating && !this._pendingMessageEdit) {
                    this.stopGeneration();
                } else {
                    this.sendMessage();
                }
            });
        }
        
        // Settings modal
        const settingsClose = document.getElementById('settings-close');
        if (settingsClose) {
            settingsClose.addEventListener('click', () => this.closeSettingsModal());
        }

        // Reset installation button
        const resetBtn = document.getElementById('reset-installation-btn');
        if (resetBtn) {
            resetBtn.addEventListener('click', () => this.handleResetInstallation());
        }
        
        // Delete all conversations button
        const deleteAllBtn = document.getElementById('delete-all-conversations-btn');
        if (deleteAllBtn) {
            deleteAllBtn.addEventListener('click', () => this.deleteAllConversations());
        }
        
        // Workspace modal
        document.getElementById('ws-modal-cancel')?.addEventListener('click', () => this.closeWorkspaceModal());
        document.getElementById('ws-modal-save')?.addEventListener('click', () => this.saveWorkspaceModal());
        document.getElementById('ws-modal-archive')?.addEventListener('click', async () => {
            if (!this.editingWorkspaceId) return;
            const ws = this.workspaces.find(w => w.id === this.editingWorkspaceId);
            await this.archiveWorkspace(this.editingWorkspaceId, !ws?.archived_at);
            this.closeWorkspaceModal();
        });
        document.getElementById('ws-modal-delete')?.addEventListener('click', async () => {
            if (!this.editingWorkspaceId) return;
            const id = this.editingWorkspaceId;
            this.closeWorkspaceModal();
            await this.deleteWorkspace(id);
        });
        document.getElementById('ws-folder-browse')?.addEventListener('click', () => this.browseWorkspaceFolder());
        document.getElementById('ws-file-attach')?.addEventListener('click', () => this.attachWorkspaceFiles());
        document.getElementById('ws-export-json')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'json'));
        document.getElementById('ws-export-md')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'markdown'));
        document.getElementById('ws-export-pdf')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'pdf'));
        document.getElementById('ws-import')?.addEventListener('click', () => this.importWorkspaceFile());
        const wsModal = document.getElementById('workspace-modal');
        wsModal?.addEventListener('click', (e) => {
            if (e.target === wsModal) this.closeWorkspaceModal();
        });
        document.getElementById('ws-name')?.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') this.saveWorkspaceModal();
        });

        // Close modal on overlay click
        const settingsModal = document.getElementById('settings-modal');
        if (settingsModal) {
            settingsModal.addEventListener('click', (e) => {
                if (e.target === settingsModal) {
                    this.closeSettingsModal();
                }
            });
        }

        // Initialize current model display
        this.updateCurrentModelDisplay();
        
        // Message input
        const messageInput = document.getElementById('message-input');
        if (messageInput) {
            messageInput.addEventListener('keydown', (e) => {
                // The "/" skill menu captures navigation/selection keys
                // before they can trigger send or newline behavior.
                if (this.skillMenuKeydown(e)) return;
                if (e.key === 'Enter' && !e.shiftKey) {
                    e.preventDefault();
                    this.sendMessage();
                }
            });

            messageInput.addEventListener('input', () => {
                // Clearing the input cancels the pending edit-resend intent:
                // a later send must not silently interrupt a generation.
                if (!messageInput.value.trim()) {
                    this._pendingMessageEdit = false;
                }
                this._saveComposerDraft();
                this._updateCharCount();
                this.updateSendButtonState();
                this.updateSkillMenu();
            });

            messageInput.addEventListener('click', () => this.updateSkillMenu());
            messageInput.addEventListener('keyup', (e) => {
                if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) {
                    this.updateSkillMenu();
                }
            });
        }

        // Clicking anywhere outside the composer closes the "/" menu.
        document.addEventListener('mousedown', (e) => {
            const menu = document.getElementById('skill-menu');
            const input = document.getElementById('message-input');
            if (!menu || menu.classList.contains('hidden')) return;
            if (menu.contains(e.target) || input?.contains(e.target)) return;
            this.hideSkillMenu();
        });
        
        // Ctrl+K / Cmd+K focuses the conversation search (GitHub-style);
        // Ctrl+N / Cmd+N starts a new chat.
        document.addEventListener('keydown', (e) => {
            if (!(e.ctrlKey || e.metaKey)) return;
            const key = e.key.toLowerCase();
            if (key === 'k') {
                const si = document.getElementById('search-input');
                if (si) {
                    e.preventDefault();
                    si.focus();
                    si.select();
                }
            } else if (key === 'n') {
                e.preventDefault();
                this.newConversation && this.newConversation();
            } else if (key === 'f') {
                e.preventDefault();
                this.openChatFind && this.openChatFind();
            }
        });

        // Ctrl+Alt+ArrowUp/ArrowDown cycles conversations in sidebar order
        // (pinned first, then most recently updated). Wraps around.
        document.addEventListener('keydown', (e) => {
            if (!(e.ctrlKey && e.altKey) || e.metaKey || e.shiftKey) return;
            if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
            const list = this.conversations || [];
            if (list.length < 2) return;
            e.preventDefault();
            const idx = list.findIndex(c => c.id === this.currentConversationId);
            const dir = e.key === 'ArrowDown' ? 1 : -1;
            const next = idx === -1
                ? (dir === 1 ? 0 : list.length - 1)
                : (idx + dir + list.length) % list.length;
            this.selectConversation && this.selectConversation(list[next].id);
        });

        // Search input: instant title filter + debounced full-text search
        // over message content (backend FTS). Content matches are stored
        // as a Set of conversation ids and unioned with title matches.
        const searchInput = document.getElementById('search-input');
        const searchClear = document.getElementById('search-clear');
        const syncClearBtn = () => searchClear && searchClear.classList.toggle('hidden', !searchInput.value);
        if (searchInput) {
            searchInput.addEventListener('input', (e) => {
                const q = e.target.value;
                syncClearBtn();
                this.filterConversations(q);
                clearTimeout(this._searchDebounce);
                if (!q.trim()) {
                    this._contentMatchIds = null;
                    return;
                }
                this._searchDebounce = setTimeout(async () => {
                    try {
                        const hits = await conversationService.search(q);
                        this._contentMatchIds = new Set((hits || []).map(c => c.id));
                    } catch {
                        this._contentMatchIds = null;
                    }
                    this.filterConversations(q);
                }, 300);
            });
            // Enter opens the first visible result; Escape clears the field.
            searchInput.addEventListener('keydown', (e) => {
                if (e.key === 'Enter') {
                    e.preventDefault();
                    const first = document.querySelector('#history-list .history-item:not([style*="display: none"])');
                    const id = first && Number(first.dataset.conversationId);
                    if (id) this.selectConversation(id);
                } else if (e.key === 'Escape') {
                    searchInput.value = '';
                    syncClearBtn();
                    this._contentMatchIds = null;
                    this.filterConversations('');
                    searchInput.blur();
                }
            });
        }
        if (searchClear) {
            searchClear.title = t('Clear search');
            searchClear.addEventListener('click', () => {
                if (!searchInput) return;
                searchInput.value = '';
                syncClearBtn();
                this._contentMatchIds = null;
                this.filterConversations('');
                searchInput.focus();
            });
        }
        syncClearBtn();
    }
    
    filterConversations(query) {
        const conversationList = document.getElementById('history-list');
        if (!conversationList) return;
        
        const q = (query || '').toLowerCase();
        const contentIds = this._contentMatchIds;
        const items = conversationList.querySelectorAll('.history-item');
        items.forEach(item => {
            const title = item.querySelector('.conversation-title');
            const convId = Number(item.dataset.conversationId);
            const titleMatch = title && title.textContent.toLowerCase().includes(q);
            const contentMatch = contentIds && contentIds.has(convId);
            item.style.display = (titleMatch || contentMatch) ? 'flex' : 'none';
        });
    }

    updateCurrentModelDisplay() {
        const currentModelName = document.getElementById('current-model-name');
        if (!currentModelName) return;
        // A conversation may pin its own model (workspace default or manual
        // pick); sendMessage switches to it, so the bar must show the pin
        // immediately — not wait for the first message.
        const conv = this.conversations?.find(c => c.id === this.currentConversationId);
        const rawModel = conv?.model || this.currentModel;
        const displayModel = rawModel && rawModel !== 'None' ? rawModel : '';
        if (displayModel) {
            // Don't truncate - let CSS handle overflow
            currentModelName.textContent = formatModelDisplayName(displayModel);
        } else {
            currentModelName.textContent = t('No model');
        }
    }

    // Auto-fit confirmation: shown when a model does not fit the GPU at
    // the requested inference settings. Accepting lets Auralyne reduce
    // the context (down to 4096) and maximize GPU offload itself;
    // declining loads the model with llama.cpp defaults instead.
}
