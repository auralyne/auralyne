// AuralyneApp — Regenerate, message rendering helpers.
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
export class MessagesUiMethods {
    async regenerateLastResponse() {
        if (this.isGenerating || !this.currentConversationId) return;

        console.log('[REGENERATE] Regenerating last response for conversation:', this.currentConversationId);

        // Additive regenerate: the previous exchange stays in the UI and in
        // the DB. We re-render the user prompt (like resending it) and the
        // backend appends a new user+assistant pair; the model context
        // hides the previous answer via a horizon cutoff.
        const lastUser = [...this.messages].reverse().find(m => m.role === 'user');
        if (!lastUser) {
            notifications.info({
                title: t('Nothing to regenerate'),
                description: t('No user message found in this conversation.'),
            });
            return;
        }
        this.addMessageToUI('user', lastUser.content || '');

        // Fresh streaming placeholder + generation state (mirrors dispatchMessage,
        // minus the user message which is replayed server-side).
        const genConvId = this.currentConversationId;
        this.generationConversationId = genConvId;
        this._genEventQueue = [];
        const genSeq = ++this._genSeq;
        this.addMessageToUI('assistant', '');
        this.resetToolTimeline();
        this.setGenerating(true);
        this.autoScrollEnabled = true;
        this.streamScrollEnabled = true;
        this._streamUpRecovery = false;
        this.updateSendButtonState();
        this.showWorkingIndicator('waiting');
        this.generationTokens = 0;
        this.generationStartTime = Date.now();
        this.generationEndTime = null;
        this.pendingGenerationStats = null;

        const thinkingMode = this.thinkingMode;
        try {
            await this._trackGen(messageService.regenerate(genConvId, thinkingMode, this.currentMode));
            const stillCurrent = this._genSeq === genSeq;
            if (stillCurrent) {
                this.setGenerating(false);
                this.endStreamScroll();
            }
            if (stillCurrent && this.currentConversationId === genConvId) {
                this.hideWorkingIndicator();
                this.showGenerationStats();
            }
            if (stillCurrent) {
                this.generationEndTime = Date.now();
                this.updateSendButtonState();
            }
        } catch (error) {
            console.error('[REGENERATE] Failed to regenerate message:', error);
            if (this._genSeq === genSeq) {
                this.setGenerating(false);
                this.endStreamScroll();
                this.updateSendButtonState();
                if (this.currentConversationId === genConvId) {
                    this.showWorkingIndicator('error');
                }
            }
            notifications.error({
                title: t('Regeneration failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        } finally {
            if (this._genSeq === genSeq) {
                if (this.currentConversationId === genConvId) {
                    this.finalizeToolTimeline('interrupted');
                } else {
                    this.resetToolTimeline();
                }
                this._genEventQueue = null;
                this.generationConversationId = null;
                this.flushModelQueue();
            }
        }
    }

    updateGenerationStats(stats) {
        // Store stats temporarily if DOM elements aren't ready yet
        this.pendingGenerationStats = stats;
        this._updateCtxUsage(stats);

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        const tokensCountEl = lastMessage.querySelector('.tokens-count');
        const tokensSpeedEl = lastMessage.querySelector('.tokens-speed');

        if (tokensCountEl) {
            tokensCountEl.textContent = `${stats.generated_tokens} tokens`;
        }

        const tps = stats && stats.tokens_per_second;
        if (tokensSpeedEl) {
            if (typeof tps === 'number' && tps > 0) {
                tokensSpeedEl.textContent = `${tps.toFixed(1)} tok/s`;
            } else {
                tokensSpeedEl.remove();
            }
        } else if (typeof tps === 'number' && tps > 0) {
            // Stats arrived after the actions bar was rendered without a
            // speed reading — add the span now.
            const statsBox = lastMessage.querySelector('.message-stats');
            if (statsBox) {
                const span = document.createElement('span');
                span.className = 'stat-item tokens-speed';
                span.textContent = `${tps.toFixed(1)} tok/s`;
                statsBox.appendChild(span);
            }
        }
    }

    // Context-window usage chip in the composer footer: shows the prompt
    // size of the last generation vs the engine context, persisted per
    // conversation so it survives reloads and conv switches.
    _ctxUsageMap() {
        try { return JSON.parse(localStorage.getItem('auralyne_ctxusage') || '{}'); }
        catch { return {}; }
    }

    _saveCtxUsage(convId, prompt, ctx) {
        const map = this._ctxUsageMap();
        map[String(convId)] = { p: prompt, c: ctx };
        try { localStorage.setItem('auralyne_ctxusage', JSON.stringify(map)); }
        catch { /* best-effort */ }
    }

    _updateCtxUsage(stats) {
        const el = document.getElementById('ctx-usage');
        if (!el || !stats) return;
        const convId = stats.conversation_id ?? this.currentConversationId;
        const prompt = stats.prompt_tokens || 0;
        const ctx = stats.context_size || 0;
        if (!prompt || !ctx || convId == null) { el.classList.add('hidden'); return; }
        if (convId === this.currentConversationId) {
            this._saveCtxUsage(convId, prompt, ctx);
        }
        this._paintCtxUsage(prompt, ctx);
    }

    _paintCtxUsage(prompt, ctx) {
        const el = document.getElementById('ctx-usage');
        if (!el) return;
        const pct = Math.min(100, Math.round((prompt / ctx) * 100));
        el.title = t('Context usage: {pct}% ({used} of {total} tokens)', {
            pct, used: prompt.toLocaleString(), total: ctx.toLocaleString()
        });
        el.classList.remove('hidden', 'ctx-warn', 'ctx-danger');
        if (pct > 95) el.classList.add('ctx-danger');
        else if (pct > 80) el.classList.add('ctx-warn');
        // Ring (donut) indicator only: circumference for r=8 in a 20x20 viewBox.
        const C = 2 * Math.PI * 8;
        const offset = C * (1 - pct / 100);
        el.innerHTML =
            `<svg class="ctx-ring" viewBox="0 0 20 20" aria-hidden="true">` +
            `<circle class="ctx-ring-bg" cx="10" cy="10" r="8"></circle>` +
            `<circle class="ctx-ring-fg" cx="10" cy="10" r="8" ` +
            `stroke-dasharray="${C.toFixed(2)}" stroke-dashoffset="${offset.toFixed(2)}" ` +
            `transform="rotate(-90 10 10)"></circle></svg>`;
    }

    // Restore the chip for the conversation being viewed (call on conv
    // switch / new chat / startup).
    restoreCtxUsage() {
        const el = document.getElementById('ctx-usage');
        if (!el) return;
        const convId = this.currentConversationId;
        const entry = convId != null ? this._ctxUsageMap()[String(convId)] : null;
        if (entry && entry.p && entry.c) this._paintCtxUsage(entry.p, entry.c);
        else el.classList.add('hidden');
    }

    copyMessageContent(messageElement, copyBtn) {
        const contentDiv = messageElement.querySelector('.message-content');
        if (!contentDiv) return;

        // Get text content (excluding tool calls)
        const textContent = contentDiv.innerText || contentDiv.textContent;

        navigator.clipboard.writeText(textContent).then(() => {
            console.log('[COPY] Message copied to clipboard');
            // Add animation class
            if (copyBtn) {
                copyBtn.classList.add('copied');
                setTimeout(() => copyBtn.classList.remove('copied'), 300);
            }
        }).catch(err => {
            console.error('[COPY] Failed to copy:', err);
        });
    }

    addMessageToUI(role, content, reasoningContent = null, toolCalls = [], createdAt = null, messageId = null, rating = null) {
        console.log('[FLOW] ENTER addMessageToUI');
        toolCalls = this.visibleToolCalls(toolCalls);

        console.log('[STATE] addMessageToUI() called');
        console.log('[STATE] role:', role);
        console.log('[STATE] content length:', content.length);
        console.log('[STATE] reasoningContent:', reasoningContent ? reasoningContent.length : 'null');
        console.log('[STATE] toolCalls:', toolCalls.length);
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar.parentElement?.tagName);

        this.debugChatLayout('addMessageToUI');

        // Clean up tool result artifacts from content when reloading
        // Models sometimes include tool results in their response, but we display them separately
        if (role === 'assistant' && toolCalls.length > 0) {
            content = this.cleanToolResultArtifacts(content);
            // Intermediate tool-loop messages were once saved with the literal
            // string "null" - treat it as empty so it doesn't render as text.
            if (content === 'null' || content === 'NULL') content = '';
        }

        // Dedup: the optimistic send bubble and a later re-render can both
        // add the same user prompt. Skip when an identical user bubble is
        // already at the tail (optionally behind an empty assistant
        // placeholder). A real regenerate is preceded by a filled assistant
        // answer, so it is never deduped.
        if (role === 'user') {
            const mc = document.getElementById('messages-content');
            const kids = mc ? [...mc.children].filter(el => el.classList.contains('message')) : [];
            const last = kids[kids.length - 1];
            const prev = kids[kids.length - 2];
            const isDupUser = el => el && el.classList.contains('user') &&
                el.dataset.rawContent === String(content ?? '');
            const emptyAssistant = el => el && el.classList.contains('assistant') &&
                !el.querySelector('.final-content')?.textContent.trim() &&
                !el.querySelector('.tool-timeline, .tf-plan, .taskflow');
            if (isDupUser(last) || (emptyAssistant(last) && isDupUser(prev))) {
                console.log('[DEDUP] skipping duplicate user bubble');
                return;
            }
        }

        // Add message to state
        this.messages.push({ role, content, reasoningContent, toolCalls });
        console.log('[STATE MUTATION] messages.push()');
        console.log('  role:', role);
        console.log('  content length:', content.length);
        console.log('  messages.length AFTER:', this.messages.length);

        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        const bottomSpacer = document.getElementById('bottom-spacer');

        if (!messagesContent || !messagesContainer || !bottomSpacer) return;

        const messageDiv = document.createElement('div');
        messageDiv.className = `message ${role}`;

        // TaskFlow: remember which plan steps this message's tool calls
        // belong to, so a persisted plan block can anchor to the right
        // message on reload (tagged calls no longer render tool lines).
        const tfSteps = [...new Set(toolCalls.filter(tc => tc.taskflow_step).map(tc => tc.taskflow_step))];
        if (tfSteps.length > 0) messageDiv.dataset.tfSteps = tfSteps.join(',');
        if (role === 'user') messageDiv.dataset.rawContent = String(content ?? '');
        if (role === 'assistant') {
            // Keep the markdown source for the "Copy as Markdown" action.
            messageDiv.dataset.rawMarkdown = this._stripThinkMarkup(String(content ?? '')).visible;
        }
        // Timestamp for the hover meta line (persisted value on reload,
        // send time for live bubbles).
        const tsIso = createdAt || new Date().toISOString();
        messageDiv.dataset.ts = tsIso;
        // DB id + thumbs rating when the message comes from persistence;
        // live bubbles get their id stamped by the assistant_message_saved
        // event once the backend finishes writing the row.
        if (messageId != null) messageDiv.dataset.messageId = messageId;
        if (rating != null) messageDiv.dataset.rating = rating;

        // Build message content
        let innerHTML = '<div class="message-content">';

        // Thinking/reasoning blocks are intentionally not rendered: the working
        // indicator covers the "thinking" status and reasoning_content stays
        // available in this.messages for potential future use.

        // Add content block (regular text) before tool calls
        // This matches the most common pattern: thinking -> text -> tools
        // Literal <think>…</think> markup is stripped for display (reasoning
        // is never rendered, same as the reasoning_content channel).
        const visibleContent = role === 'assistant' ? this._stripThinkMarkup(content).visible : content;
        if (visibleContent && visibleContent.trim()) {
            const parsedContent = renderMarkdown(visibleContent);
            innerHTML += `<div class="content-block final-content">${parsedContent}</div>`;
        }

        innerHTML += '</div>';

        // Action bar will be added after generation completes in showGenerationStats()
        // No action bar during generation

        messageDiv.innerHTML = innerHTML;

        // Small timestamp under user bubbles only; assistant responses
        // never show one. Full date on hover.
        const tsDate = new Date(tsIso);
        if (!Number.isNaN(tsDate.getTime()) && role !== 'assistant') {
            const timeEl = document.createElement('div');
            timeEl.className = `message-time ${role}`;
            timeEl.textContent = tsDate.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
            timeEl.title = tsDate.toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
            messageDiv.appendChild(timeEl);
        }

        // Render persisted tool calls as a timeline group AFTER the content
        // block: within an assistant turn the streamed text always precedes
        // the tool_call_detected events, so content -> tools is chronological.
        if (role === 'assistant' && toolCalls && toolCalls.length > 0) {
            const messageContent = messageDiv.querySelector('.message-content');
            if (messageContent) {
                const timeline = this.createReloadToolTimeline(toolCalls);
                if (timeline) {
                    const blocks = messageContent.querySelectorAll('.content-block');
                    const lastBlock = blocks.length > 0 ? blocks[blocks.length - 1] : null;
                    if (lastBlock) {
                        lastBlock.after(timeline);
                    } else {
                        messageContent.appendChild(timeline);
                    }
                    // Generated media (image/video) renders as inline cards
                    // right after the tool timeline on reload too.
                    this.appendReloadMediaCards && this.appendReloadMediaCards(timeline, toolCalls);
                }
            }
        }

        // Date separator: insert one whenever the message day differs from
        // the last separator (covers both reload and live appends).
        const dayKey = this._dayKey(tsDate);
        if (dayKey) {
            const lastSep = [...messagesContent.children].reverse()
                .find(el => el.classList?.contains('date-sep'));
            if (!lastSep || lastSep.dataset.day !== dayKey) {
                const sep = document.createElement('div');
                sep.className = 'date-sep';
                sep.dataset.day = dayKey;
                sep.textContent = this._dateSepLabel(tsDate);
                messagesContent.appendChild(sep);
            }
        }

        messagesContent.appendChild(messageDiv);

        // Apply syntax highlighting to code blocks, then wrap them with the
        // header bar (language label + copy button).
        this.applySyntaxHighlighting(messageDiv);
        this.enhanceCodeBlocks(messageDiv);
        fitTables(messageDiv);
        if (role === 'user') {
            this.setupUserMessageCollapse(messageDiv);
            this.attachUserMessageActions(messageDiv, content);
        }
        
        // Anchor scrolling for user messages
        if (role === 'user') {
            this.lastUserMessageElement = messageDiv;
            this.anchorMode = true;
            this.userIsScrolling = false;
            
            // Wait for layout to complete before anchoring
            requestAnimationFrame(() => {
                this.anchorToUserMessage(messagesContainer, messageDiv, bottomSpacer);
            });
        } else if (content && content.trim() || reasoningContent || (toolCalls && toolCalls.length > 0)) {
            // For assistant messages with real content, scroll to bottom.
            // Empty streaming placeholders must NOT scroll: their rAF would
            // override the user-message anchor and push it above the viewport.
            requestAnimationFrame(() => {
                this._programmaticScrollTarget = messagesContainer.scrollHeight - messagesContainer.clientHeight;
                messagesContainer.scrollTop = messagesContainer.scrollHeight;
            });
        }
        
        // Update custom scrollbar after adding message
        if (this.updateCustomScrollbar) {
            this.updateCustomScrollbar();
        }
        
        console.log('[FLOW] EXIT addMessageToUI');
    }
    
    anchorToUserMessage(container, messageElement, spacer) {
        const TOP_OFFSET = 13; // Distance between container top and user message

        const containerRect = container.getBoundingClientRect();
        const messageRect = messageElement.getBoundingClientRect();

        // Calculate offset needed to position message near top
        const offset = messageRect.top - containerRect.top;
        const targetScrollTop = container.scrollTop + (offset - TOP_OFFSET);

        // Calculate and set bottom spacer height FIRST: the anchor target is
        // only reachable once the spacer provides the scroll room. Setting it
        // after scrollTop made the browser clamp scrollTop, the scroll event
        // then looked "manual", armed the stream latch and the next
        // generation frame yanked the view up over the history.
        const viewportHeight = container.clientHeight;
        const messageHeight = messageRect.height;
        const spacerHeight = Math.max(0, viewportHeight - messageHeight - TOP_OFFSET - 100);

        spacer.style.height = spacerHeight + 'px';

        // Apply scroll clamped to the real bounds and record the exact value
        // written so the scroll handler recognizes it as programmatic.
        const maxScroll = container.scrollHeight - container.clientHeight;
        const clamped = Math.max(0, Math.min(targetScrollTop, maxScroll));
        this._programmaticScrollTarget = clamped;
        container.scrollTop = clamped;
        console.log('[SCROLL-DBG] anchor', { target: Math.round(targetScrollTop), clamped: Math.round(clamped), maxScroll: Math.round(maxScroll), spacer: spacerHeight });
    }
    
    formatMessage(content) {
        return renderMarkdown(content);
    }

    updateSendButton() {
        const input = document.getElementById('message-input');
        const sendBtn = document.getElementById('send-btn');
        if (!sendBtn || !input) return;
        
        if (this.isGenerating) {
            // Show loading icon during generation
            sendBtn.disabled = false;
            sendBtn.innerHTML = `<span class="loading-icon">↻</span>`;
            sendBtn.title = 'Click to stop generation';
            sendBtn.classList.add('generating');
        } else {
            const hasText = input.value.trim().length > 0;
            sendBtn.disabled = !hasText;
            sendBtn.classList.remove('generating');

            if (hasText) {
                sendBtn.innerHTML = `<svg class="send-icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <line x1="22" y1="2" x2="11" y2="13"/>
                    <polygon points="22 2 15 22 11 13 2 9 22 2"/>
                </svg>`;
                sendBtn.title = 'Send message';
            } else {
                sendBtn.innerHTML = `<svg class="mic-icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/>
                    <path d="M19 10v2a7 7 0 0 1-14 0v-2"/>
                    <line x1="12" y1="19" x2="12" y2="23"/>
                    <line x1="8" y1="23" x2="16" y2="23"/>
                </svg>`;
                sendBtn.title = 'Voice input';
            }
        }
    }

    async renderMessages() {
        console.log('[FLOW] ENTER renderMessages');
        this.initSelectionAsk?.();
        
        console.log('[STATE] renderMessages() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE renderMessages');
        
        const messagesContent = document.getElementById('messages-content');
        const welcomeScreen = document.getElementById('welcome-screen');
        const welcomeInputContainer = document.querySelector('.welcome-input-container');
        
        if (!messagesContent) return;
        
        messagesContent.innerHTML = '';
        
        // Decision logic
        console.log('[RENDER DECISION]');
        console.log('  currentConversationId:', this.currentConversationId);
        console.log('  messages.length:', this.messages.length);
        console.log('  condition: !this.currentConversationId');
        console.log('  condition result:', !this.currentConversationId);
        
        if (!this.currentConversationId) {
            console.log('[RENDER DECISION] result: WELCOME');
            // Show welcome screen when no conversation
            console.log('[STATE] OLD LOGIC FOUND in renderMessages() - manipulating DOM directly');
            console.log('[STATE] welcomeScreen.classList.add("active") will be called');
            console.log('[STATE] welcomeInputContainer.appendChild(inputBar) will be called');
            console.log('[STATE] This conflicts with the new CSS state architecture!');
            
            if (welcomeScreen) {
                console.log('[CLASS MUTATION] welcome-screen BEFORE:', welcomeScreen.className);
                welcomeScreen.classList.add('active');
                console.log('[CLASS MUTATION] welcome-screen AFTER:', welcomeScreen.className);
                console.log('[CLASS MUTATION] caller: renderMessages()');
                // Move input bar to welcome screen ONLY if not already there
                if (welcomeInputContainer && inputBar) {
                    if (inputBar.parentElement !== welcomeInputContainer) {
                        console.log('[DOM MUTATION] function: renderMessages');
                        console.log('  element: input-bar');
                        console.log('  operation: appendChild');
                        console.log('  oldParent:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                        console.log('  newParent: welcome-input-container');
                        welcomeInputContainer.appendChild(inputBar);
                        
                        console.log('[INPUT PARENT] BEFORE:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                        console.log('[INPUT PARENT] AFTER: welcome-input-container');
                        console.log('[INPUT PARENT] caller: renderMessages()');
                    } else {
                        console.log('[DOM MUTATION] input-bar already in welcome-input-container, skipping');
                    }
                }
            }
            
            this.debugChatLayout('AFTER renderMessages OLD LOGIC (welcome)');
            console.log('[FLOW] EXIT renderMessages (WELCOME)');
            return;
        }
        
        console.log('[RENDER DECISION] result: CONVERSATION');

        try {
            const messages = await messageService.getByConversation(this.currentConversationId);
            console.log('[RENDER] Loaded messages:', messages.length);

            // Filter out tool messages - they should not be displayed as content
            const filteredMessages = messages.filter(message => message.role !== 'tool');
            console.log('[RENDER] Filtered messages (no tool):', filteredMessages.length);

            // Try to load tool calls, but don't fail if it errors
            let toolCallsByMessage = {};
            try {
                const toolCalls = await tauriClient.getToolCallsForConversation(this.currentConversationId);
                console.log('[RENDER] Tool calls loaded:', toolCalls.length);
                console.log('[RENDER] Tool calls data:', JSON.stringify(toolCalls, null, 2));

                // Group tool calls by message_id
                toolCalls.forEach(tc => {
                    console.log('[RENDER] Processing tool call:', tc.id, 'for message:', tc.message_id);
                    if (!toolCallsByMessage[tc.message_id]) {
                        toolCallsByMessage[tc.message_id] = [];
                    }
                    toolCallsByMessage[tc.message_id].push(tc);
                });
                console.log('[RENDER] Tool calls grouped by message:', Object.keys(toolCallsByMessage));
            } catch (toolError) {
                console.warn('[RENDER] Failed to load tool calls:', toolError);
                // Continue without tool calls
            }

            // Intermediate tool-loop messages (empty content, no reasoning,
            // only tool_calls) are merged into ONE phase bubble per work
            // session so reload matches the live single-group rendering.
            let pendingPhaseCalls = [];
            let pendingPhaseCreatedAt = null;
            const flushPhaseCalls = () => {
                if (pendingPhaseCalls.length === 0) return;
                this.addMessageToUI('assistant', '', null, pendingPhaseCalls, pendingPhaseCreatedAt);
                pendingPhaseCalls = [];
                pendingPhaseCreatedAt = null;
            };

            filteredMessages.forEach(message => {
                console.log('[RENDER] Rendering message:', message.id, message.role);
                const tcs = this.visibleToolCalls(toolCallsByMessage[message.id]);
                const trimmed = message.content ? String(message.content).trim() : '';
                const contentEmpty = !trimmed || trimmed === 'null';
                const hasReasoning = !!(message.reasoning_content && String(message.reasoning_content).trim());

                if (message.role === 'assistant' && contentEmpty && !hasReasoning) {
                    if (tcs.length > 0) {
                        console.log('[RENDER] Merging', tcs.length, 'tool calls into phase group for message:', message.id);
                        if (pendingPhaseCreatedAt === null) {
                            pendingPhaseCreatedAt = message.created_at || null;
                        }
                        pendingPhaseCalls.push(...tcs);
                    } else {
                        console.log('[RENDER] Skipping empty assistant message:', message.id);
                    }
                    return;
                }

                flushPhaseCalls();
                console.log('[RENDER] Tool calls for this message:', tcs);
                this.addMessageToUI(message.role, message.content, message.reasoning_content || null, tcs, message.created_at || null, message.id ?? null, message.rating ?? null);
            });
            flushPhaseCalls();

            // Restore the action bar (copy / regenerate) under the last
            // assistant answer, like after a live generation. Generation
            // stats are not persisted, so they are omitted on reload.
            const assistantEls = [...messagesContent.querySelectorAll('.message.assistant')];
            for (let i = assistantEls.length - 1; i >= 0; i--) {
                const el = assistantEls[i];
                const hasText = el.querySelector('.content-block.final-content')?.textContent.trim();
                if (hasText) {
                    this.attachMessageActions(el, null, { showStats: false });
                    break;
                }
            }

            // TaskFlow: render persisted work plans anchored to their
            // declaring assistant message (ops grouped from tool_calls).
            this.loadTaskflowPlans && this.loadTaskflowPlans();

            // Update custom scrollbar after loading messages
            if (this.updateCustomScrollbar) {
                this.updateCustomScrollbar();
            }
        } catch (error) {
            console.error('Failed to load messages:', error);
        }

        console.log('[FLOW] EXIT renderMessages (CONVERSATION)');
    }

    updateModelSelectButton(model) {
        const button = document.getElementById('model-select-button');
        if (button) {
            button.textContent = model;
        }
    }

    // ---- "Ask about this" on text selection ----

    initSelectionAsk() {
        const container = document.getElementById('messages-content');
        if (!container || container.dataset.selBound) return;
        container.dataset.selBound = '1';
        container.addEventListener('mouseup', () => {
            setTimeout(() => this._maybeShowAskSelection(), 10);
        });
        document.addEventListener('mousedown', (e) => {
            const pop = document.getElementById('ask-selection-pop');
            if (pop && !pop.contains(e.target)) pop.remove();
        });
    }

    _maybeShowAskSelection() {
        const sel = window.getSelection();
        const text = sel && !sel.isCollapsed ? sel.toString().trim() : '';
        document.getElementById('ask-selection-pop')?.remove();
        if (!text || text.length < 3 || text.length > 4000) return;
        const anchor = sel.anchorNode;
        const holder = anchor && (anchor.nodeType === 1 ? anchor : anchor.parentElement);
        const msgEl = holder && holder.closest ? holder.closest('.message') : null;
        const container = document.getElementById('messages-content');
        if (!msgEl || !container || !container.contains(msgEl)) return;

        const range = sel.getRangeAt(0);
        const rect = range.getBoundingClientRect();
        const pop = document.createElement('button');
        pop.id = 'ask-selection-pop';
        pop.className = 'ask-selection-pop';
        pop.type = 'button';
        pop.textContent = t('Ask about this');
        pop.style.left = Math.max(8, Math.min(rect.left + rect.width / 2 - 60, window.innerWidth - 140)) + 'px';
        pop.style.top = Math.max(8, rect.top - 36) + 'px';
        const insert = () => {
            pop.remove();
            this._insertQuoteIntoComposer(text);
        };
        pop.addEventListener('mousedown', (e) => { e.preventDefault(); insert(); });
        pop.addEventListener('click', insert);
        document.body.appendChild(pop);
    }

    _insertQuoteIntoComposer(text) {
        const input = document.getElementById('message-input');
        if (!input) return;
        const quote = text.split('\n').map(l => '> ' + l).join('\n');
        const existing = (input.value || '').trimEnd();
        input.value = existing ? existing + '\n\n' + quote + '\n\n' : quote + '\n\n';
        this.autoResizeMessageInput?.();
        this._saveComposerDraft?.();
        this.updateSendButtonState?.();
        input.focus();
    }

    _dayKey(d) {
        if (!(d instanceof Date) || Number.isNaN(d.getTime())) return null;
        const p = n => String(n).padStart(2, '0');
        return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
    }

    _dateSepLabel(d) {
        const today = new Date();
        const yesterday = new Date(today);
        yesterday.setDate(today.getDate() - 1);
        const dk = this._dayKey(d);
        if (dk === this._dayKey(today)) return t('Today');
        if (dk === this._dayKey(yesterday)) return t('Yesterday');
        return d.toLocaleDateString([], { dateStyle: 'medium' });
    }

    // ---- In-conversation find (Ctrl+F) ----

    initChatFind() {
        const bar = document.getElementById('chat-find');
        const input = document.getElementById('chat-find-input');
        if (!bar || !input || bar.dataset.bound) return;
        bar.dataset.bound = '1';

        input.addEventListener('input', () => {
            this._findIdx = 0;
            this._chatFindRun();
        });
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') {
                e.preventDefault();
                this._chatFindNav(e.shiftKey ? -1 : 1);
            } else if (e.key === 'Escape') {
                e.preventDefault();
                this.closeChatFind();
            }
        });
        document.getElementById('chat-find-next')?.addEventListener('click', () => this._chatFindNav(1));
        document.getElementById('chat-find-prev')?.addEventListener('click', () => this._chatFindNav(-1));
        document.getElementById('chat-find-close')?.addEventListener('click', () => this.closeChatFind());
    }

    openChatFind() {
        this.initChatFind();
        const bar = document.getElementById('chat-find');
        if (!bar || !this.currentConversationId) return;
        bar.classList.remove('hidden');
        const input = document.getElementById('chat-find-input');
        input.focus();
        input.select();
        if (input.value.trim()) this._chatFindRun();
    }

    closeChatFind() {
        const bar = document.getElementById('chat-find');
        if (bar) bar.classList.add('hidden');
        this._chatFindClear();
        const input = document.getElementById('chat-find-input');
        if (input) input.value = '';
        const count = document.getElementById('chat-find-count');
        if (count) count.textContent = '';
    }

    _chatFindClear() {
        const container = document.getElementById('messages-content');
        if (!container) return;
        container.querySelectorAll('mark.find-hl').forEach(m => {
            m.replaceWith(document.createTextNode(m.textContent));
        });
    }

    _chatFindRun() {
        this._chatFindClear();
        const input = document.getElementById('chat-find-input');
        const count = document.getElementById('chat-find-count');
        const q = (input?.value || '').trim().toLowerCase();
        this._findMarks = [];
        if (!q || !count) { if (count) count.textContent = ''; return; }

        const container = document.getElementById('messages-content');
        if (!container) return;

        const walker = document.createTreeWalker(container, NodeFilter.SHOW_TEXT, {
            acceptNode(node) {
                const p = node.parentElement;
                if (!p || p.closest('script,style,#chat-find')) return NodeFilter.FILTER_REJECT;
                return node.nodeValue.toLowerCase().includes(q)
                    ? NodeFilter.FILTER_ACCEPT
                    : NodeFilter.FILTER_REJECT;
            }
        });

        const ranges = [];
        let node;
        while ((node = walker.nextNode())) {
            const lower = node.nodeValue.toLowerCase();
            let i = lower.indexOf(q);
            while (i !== -1) {
                const r = document.createRange();
                r.setStart(node, i);
                r.setEnd(node, i + q.length);
                ranges.push(r);
                i = lower.indexOf(q, i + q.length);
            }
        }

        ranges.forEach(r => {
            const m = document.createElement('mark');
            m.className = 'find-hl';
            try { r.surroundContents(m); this._findMarks.push(m); }
            catch { /* range spans nodes — skip */ }
        });

        if (!this._findMarks.length) {
            count.textContent = t('No results');
            return;
        }
        this._findIdx = 0;
        this._chatFindShowCurrent();
    }

    _chatFindShowCurrent() {
        const count = document.getElementById('chat-find-count');
        const marks = this._findMarks || [];
        if (!marks.length) return;
        this._findIdx = ((this._findIdx % marks.length) + marks.length) % marks.length;
        marks.forEach((m, i) => m.classList.toggle('current', i === this._findIdx));
        marks[this._findIdx].scrollIntoView({ block: 'center', behavior: 'smooth' });
        if (count) count.textContent = `${this._findIdx + 1}/${marks.length}`;
    }

    _chatFindNav(dir) {
        if (!this._findMarks || !this._findMarks.length) {
            this._chatFindRun();
            return;
        }
        this._findIdx += dir;
        this._chatFindShowCurrent();
    }
}
