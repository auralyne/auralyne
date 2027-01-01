// AuralyneApp — Generation event queue and streaming setup.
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
export class StreamingMethods {
    _bufferGenEvent(type, payload) {
        if (this._genEventQueue) this._genEventQueue.push({ type, payload });
    }

    // True when the event belongs to the generation the UI currently
    // tracks. A stopped chat's backend task can keep emitting for a while
    // (long tool calls, retry backoff); those events carry THEIR
    // conversation_id and must be dropped here - _isViewingGeneration only
    // compares the tracked conv with the visible one, so without this
    // check a zombie stream renders inside whatever chat is open.
    _eventForCurrentGeneration(payload) {
        const pid = payload && payload.conversation_id;
        return pid == null || pid === this.generationConversationId;
    }

    // Replays buffered stream events into the freshly rendered conversation.
    // Safe to call on every select: the queue keeps the WHOLE generation and
    // the DOM is rebuilt from the DB each time, so replaying everything does
    // not duplicate (text is not persisted until generation end; tool lines
    // already rendered from the DB are deduped by data-tool-id).
    _replayGenerationQueue(conversationId) {
        if (!this.isGenerating || conversationId !== this.generationConversationId) return;
        const queue = this._genEventQueue;
        if (!queue || queue.length === 0) return;

        const messagesContent = document.getElementById('messages-content');
        if (messagesContent && !messagesContent.querySelector('.message.assistant:last-child')) {
            this.addMessageToUI('assistant', '');
        }

        // Still cold-starting and nothing streamed yet: restore the
        // "loading model" status for the conversation being viewed.
        const hasStreamedContent = queue.some(e => e.type === 'chunk' || e.type === 'tool_detected');
        if (this._modelLoading && !hasStreamedContent && this._isViewingGeneration()) {
            this.showWorkingIndicator('loading');
        }

        // Merge consecutive text chunks: replaying thousands of tiny appends
        // would re-parse markdown O(n²); concatenation is equivalent.
        // Status events mirror the live handlers so the working indicator
        // ends up in the same state the generation is actually in.
        for (let i = 0; i < queue.length; i++) {
            const ev = queue[i];
            if (ev.type === 'chunk') {
                let text = ev.payload;
                while (i + 1 < queue.length && queue[i + 1].type === 'chunk') {
                    text += queue[++i].payload;
                }
                this.hideWorkingIndicator();
                this.appendStreamingChunk(text, false);
            } else if (ev.type === 'thinking') {
                if (ev.payload != null) {
                    this.appendThinkingChunk(ev.payload);
                } else {
                    this.showWorkingIndicator('thinking');
                }
            } else if (ev.type === 'tool_detected') {
                this._contentInterrupted = true;
                this.addLiveToolCall(ev.payload);
                this.showWorkingIndicator('tool', ev.payload && ev.payload.tool_name ? this.formatToolName(ev.payload.tool_name) : '');
            } else if (ev.type === 'tool_completed') {
                this.completeLiveToolCall(ev.payload);
                this.showWorkingIndicator('waiting');
            } else if (ev.type === 'tool_failed') {
                this.failLiveToolCall(ev.payload);
                this.showWorkingIndicator('waiting');
            } else if (ev.type === 'taskflow_plan') {
                this.handleTaskflowPlan(ev.payload);
            } else if (ev.type === 'stats') {
                this.updateGenerationStats(ev.payload);
            }
        }
    }

    setupStreaming() {
        // Listen for streaming chunks from backend
        if (window.__TAURI__) {
            // A Auralyne Flow session ended: its recap was written into a
            // conversation — refresh the list and open it so the user lands
            // on the agent's report instead of a bare home screen.
            window.__TAURI__.event.listen('freefall-session-finished', async (event) => {
                const p = event.payload || {};
                // Where the user launched Flow from: null = compose screen
                // (no chat bound), otherwise the conversation id. If the
                // user has switched chats since, do NOT yank them back —
                // the recap is in the sidebar, they can open it themselves.
                const launchedFrom = this._flowLaunchConvId;
                this._flowLaunchConvId = undefined;
                this.hideFlowContinuePrompt();
                try {
                    await this.loadConversations();
                    const stillThere = launchedFrom === undefined
                        ? true
                        : launchedFrom === this.currentConversationId;
                    if (p.conversation_id && p.conversation_id !== this.currentConversationId && stillThere) {
                        await this.selectConversation(p.conversation_id);
                    } else if (p.conversation_id && p.conversation_id === this.currentConversationId) {
                        // Flow was bound to the chat already on screen:
                        // selectConversation() early-returns on same id, so
                        // refresh the messages in place instead.
                        this.renderMessages();
                    }
                } catch (e) {
                    console.warn('[FreeFall] open session chat failed:', e);
                }
            });

            // Flow writes its per-task recaps into the conversation while
            // the session is still running — reload the open chat so they
            // appear live instead of only after the session ends.
            window.__TAURI__.event.listen('conversation-updated', (event) => {
                const id = event.payload && event.payload.id;
                if (id && id === this.currentConversationId && !this.isGenerating) {
                    this.renderMessages();
                }
            });

            // Flow detected a premature stop (model said "I'll…" then
            // ended the task): offer to resume from a banner under the
            // chat. "Always continue" persists via freefall settings.
            window.__TAURI__.event.listen('freefall-event', (event) => {
                const p = event.payload || {};
                if (p.kind === 'continue_prompt') this.showFlowContinuePrompt(p);
            });

            window.__TAURI__.event.listen('message_chunk', (event) => {
                if (!this.isGenerating) return; // drop late chunks after stop
                const p = event.payload;
                // Payload is {conversation_id, text}; tolerate a bare
                // string for safety.
                const chunk = typeof p === 'string' ? p : (p && p.text) || '';
                if (!chunk || !this._eventForCurrentGeneration(p)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('chunk', chunk);
                    return;
                }
                this.hideWorkingIndicator();
                this.appendStreamingChunk(chunk, false);
            });

            // llama-server cold start: the backend emits this right before
            // generation while the model loads — show it in the chat status.
            window.__TAURI__.event.listen('model_loading', () => {
                if (!this.isGenerating) return;
                this._modelLoading = true;
                if (this._isViewingGeneration()) {
                    this.showWorkingIndicator('loading');
                }
            });

            // llama-server is up and the prompt is being processed: the wait
            // is now inference, not model loading — switch the status to
            // "Working" instead of leaving "Loading model" stuck for the
            // whole prompt-evaluation phase.
            window.__TAURI__.event.listen('model_ready', () => {
                if (!this.isGenerating) return;
                this._modelLoading = false;
                // Emitted once per generate_stream call - i.e. at every prompt
                // evaluation (prefill), including tool-loop continuations.
                // Re-show the status so silent phases between streamed chunks
                // always display the working state at the stream frontier.
                if (this._isViewingGeneration()) {
                    this.showWorkingIndicator('waiting');
                }
            });

            // ask_user tool: the backend pauses generation until the user
            // answers. The question shows as a widget above the input bar;
            // the answer is submitted back through submit_ask_user_answer
            // and the outcome appears as a regular tool line.
            window.__TAURI__.event.listen('ask_user_request', (event) => {
                const req = event.payload || {};
                if (!req.request_id || !req.question) return;
                this.pendingAskUsers.set(req.request_id, { ...req, answered: false });
                if (req.conversation_id === this.currentConversationId) {
                    this.renderAskUserCard(req.request_id);
                }
            });

            window.__TAURI__.event.listen('ask_user_resolved', (event) => {
                const p = event.payload || {};
                const pending = this.pendingAskUsers.get(p.request_id);
                if (!pending) return;
                pending.answered = true;
                this.pendingAskUsers.delete(p.request_id);
                this.renderComposerPanel();
            });

            // Permission approvals: the backend pauses command execution
            // until the user answers. Yes/No + scope dropdown render as a
            // widget above the input bar; the gated command itself appears
            // as a regular tool line once it runs or is refused.
            window.__TAURI__.event.listen('approval_request', (event) => {
                const req = event.payload || {};
                if (!req.request_id || !req.command) return;
                if (!this.pendingApprovals) this.pendingApprovals = new Map();
                this.pendingApprovals.set(req.request_id, { ...req, answered: false });
                if (req.conversation_id === this.currentConversationId) {
                    // The approval renders as a card in the message flow —
                    // any open composer sheet (mode/model/attach) closes so
                    // the request is visible where the work is happening.
                    if (this._composerKind) this.closeUserSheet();
                    this.renderApprovalCard(req);
                }
            });

            window.__TAURI__.event.listen('approval_resolved', (event) => {
                const p = event.payload || {};
                const pending = this.pendingApprovals && this.pendingApprovals.get(p.request_id);
                if (!pending) return;
                pending.answered = true;
                this.pendingApprovals.delete(p.request_id);
                document.querySelectorAll(
                    `.approval-card[data-request-id="${p.request_id}"]`
                ).forEach(card => {
                    card.classList.add('approval-answered');
                    card.querySelectorAll('button').forEach(b => { b.disabled = true; });
                    const old = card.querySelector('.approval-status');
                    if (old) old.remove();
                    const status = document.createElement('div');
                    status.className = 'approval-status';
                    status.textContent = t('Cancelled — no decision was made.');
                    card.appendChild(status);
                });
                this.renderComposerPanel();
            });

            // ---- Media generation events --------------------------------
            // Install proposal: the media job is paused until the user
            // approves — render the composer widget and wait.
            const _mediaPayload = (raw) => {
                // emit_main_event ships a JSON string; tolerate objects too.
                if (raw && typeof raw === 'string') {
                    try { return JSON.parse(raw); } catch { return null; }
                }
                return raw || null;
            };

            window.__TAURI__.event.listen('media_install_required', (event) => {
                const p = _mediaPayload(event.payload);
                if (!p || !p.job_id) return;
                if (!this.pendingMediaInstalls) this.pendingMediaInstalls = new Map();
                this.pendingMediaInstalls.set(p.job_id, { ...p, answered: false });
                this.renderComposerPanel();
            });

            // Job lifecycle/progress — keep the composer widget in sync;
            // terminal states drop the widget (the tool line shows the
            // outcome in the message flow).
            window.__TAURI__.event.listen('media_job_update', (event) => {
                let job = _mediaPayload(event.payload);
                if (!job || !job.id) return;
                if (!this.pendingMediaJobs) this.pendingMediaJobs = new Map();
                const prev = this.pendingMediaJobs.get(job.id);
                // Keep the install payload fields if a job update arrives
                // for a job still awaiting approval.
                const merged = { ...(prev || {}), ...job };
                // Download throughput (EMA) so the UI can show MB/s —
                // a silent multi-GB download looks frozen without it.
                const now = Date.now();
                if (prev && typeof job.bytes_done === 'number' && typeof prev.bytes_done === 'number') {
                    const dt = (now - (prev._t || now)) / 1000;
                    if (dt > 0.3) {
                        const inst = Math.max(0, (job.bytes_done - prev.bytes_done) / dt);
                        merged._rateBps = prev._rateBps ? prev._rateBps * 0.6 + inst * 0.4 : inst;
                    }
                }
                merged._t = now;
                this.pendingMediaJobs.set(job.id, merged);
                job = merged;
                // A generate_* tool call owns an in-chat canvas card:
                // it consumes the progress events and the composer
                // widget stays hidden for this job.
                if (this._syncMediaGenCard && this._syncMediaGenCard(job)) return;
                // Patch the live widget in place — rebuilding the whole
                // composer panel on every progress tick flickers.
                if (this._updateMediaJobWidget && this._updateMediaJobWidget(job)) return;
                this.renderComposerPanel();
            });

            // Local engine failed → cloud provider took over: tell the
            // user once, quietly (the result still lands in the chat).
            window.__TAURI__.event.listen('media_fallback', (event) => {
                const p = _mediaPayload(event.payload) || {};
                notifications?.info({
                    title: t('Media generation switched to a cloud provider'),
                    description: t('The on-device engine could not complete the request, so it was retried via your configured API provider.'),
                });
            });

            // The idle watchdog stopped llama-server on purpose: the next
            // /health failure is expected and must not raise the
            // "llama.cpp unreachable" error notification.
            window.__TAURI__.event.listen('llama_server_stopped', () => {
                this._llamaIdleStop = true;
            });

            window.__TAURI__.event.listen('thinking_chunk', (event) => {
                if (!this.isGenerating) return;
                const p = event.payload;
                const text = typeof p === 'string' ? p : (p && p.text) || null;
                if (!this._eventForCurrentGeneration(p)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('thinking', text);
                    return;
                }
                this.appendThinkingChunk(text);
            });

            // The model is streaming tool_call arguments: no content or
            // reasoning chunks flow during this phase, so without this event
            // the status would stay hidden until tool_call_detected arrives.
            window.__TAURI__.event.listen('tool_call_streaming', () => {
                if (!this.isGenerating) return;
                if (!this._isViewingGeneration()) return;
                this.showWorkingIndicator('tool_prepare');
            });

            // Tool calls: rendered as compact lines inside chronological
            // .tool-timeline groups in the message flow.
            window.__TAURI__.event.listen('tool_call_detected', (event) => {
                if (!this.isGenerating) return;
                const toolCall = event.payload;
                if (!this._eventForCurrentGeneration(toolCall)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_detected', toolCall);
                    return;
                }
                console.log('[TOOLS] Tool call detected:', toolCall);
                this._contentInterrupted = true;
                this.addLiveToolCall(toolCall);
                this.showWorkingIndicator('tool', toolCall.tool_name ? this.formatToolName(toolCall.tool_name) : '');
            });

            window.__TAURI__.event.listen('tool_call_started', (event) => {
                if (!this.isGenerating) return;
                if (!this._isViewingGeneration()) return;
                const update = event.payload;
                console.log('[TOOLS] Tool call started:', update);
                this.showWorkingIndicator('tool');
            });

            window.__TAURI__.event.listen('tool_call_completed', (event) => {
                const update = event.payload;
                if (!this._eventForCurrentGeneration(update)) return;
                // Late events (after isGenerating flipped) still resolve a line
                // that is still marked running - they are not dropped.
                if (!this.isGenerating && !this.activeToolCalls.has(update?.id)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_completed', update);
                    return;
                }
                console.log('[TOOLS] Tool call completed:', update);
                this.completeLiveToolCall(update);
                if (this.isGenerating) this.showWorkingIndicator('waiting');
            });

            // TaskFlow: plan snapshots (steps/statuses). Ops flow through the
            // regular tool_call events which carry taskflow_step.
            window.__TAURI__.event.listen('taskflow_plan', (event) => {
                if (!this.isGenerating && !event.payload.ended) return;
                if (!this._eventForCurrentGeneration(event.payload)) return;
                if (!this._isViewingGeneration() && !event.payload.ended) {
                    this._bufferGenEvent('taskflow_plan', event.payload);
                    return;
                }
                this.handleTaskflowPlan(event.payload);
            });

            window.__TAURI__.event.listen('tool_call_failed', (event) => {
                const update = event.payload;
                if (!this._eventForCurrentGeneration(update)) return;
                if (!this.isGenerating && !this.activeToolCalls.has(update?.id)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_failed', update);
                    return;
                }
                console.log('[TOOLS] Tool call failed:', update);
                this.failLiveToolCall(update);
                if (this.isGenerating) this.showWorkingIndicator('waiting');
            });

            // Model download events
            window.__TAURI__.event.listen('model_download_completed', (event) => {
                const [modelId, filePath] = event.payload;
                console.log('[MODELS] Model download completed:', modelId, filePath);
                // Refresh the model picker list + cached model array so
                // workspace/conversation pickers see the new model too.
                this.loadModelsForPicker();
                modelService.discover()
                    .then(ms => { this.availableModels = ms || []; })
                    .catch(() => {});

                const filename = filePath ? String(filePath).split(/[\\/]/).pop() : null;
                const displayName = filename || modelId || 'model';
                // Never auto-load: the user picks when to switch. The
                // notification offers an explicit "Load model" action.
                const doLoad = async () => {
                    if (filename && filename !== this.currentModel && !this.isSwitchingModel) {
                        console.log('[MODELS] Loading downloaded model:', filename);
                        await this.selectModel(filename, filename, 'auralyne');
                        if (this.modelStatus === 'ready') {
                            await this.clearCurrentConversationModelPin();
                        }
                    }
                };

                // No model loaded at all (fresh install / all models removed):
                // load the finished download right away instead of making the
                // user dig through the picker.
                if (filename && !this.currentModel && !this.isSwitchingModel) {
                    notifications.info({
                        title: `${displayName} ${t('downloaded')}`,
                        description: t('No model was loaded — loading it now.'),
                        duration: 8000,
                        key: `model-dl-auto-${modelId || filename}`,
                    });
                    doLoad();
                    return;
                }

                notifications.success({
                    title: `${displayName} downloaded`,
                    description: t('The model finished downloading and is ready to load.'),
                    duration: 15000,
                    key: `model-dl-${modelId || filename}`,
                    actions: [
                        { label: t('Load model'), primary: true, onClick: doLoad },
                        { label: t('Later') },
                    ],
                });
            });

            // Download failures (network, hash mismatch, disk space, ...)
            window.__TAURI__.event.listen('model_download_error', (event) => {
                const [modelId, error] = event.payload || [];
                console.error('[MODELS] Download error:', modelId, error);
                const name = modelId ? String(modelId).split(/[\\/]/).pop() : 'model';
                notifications.error({
                    title: `Download failed: ${name}`,
                    description: String(error || 'Unknown error'),
                    duration: 12000,
                    key: `model-dl-err-${modelId}`,
                });
            });

            // Marketplace download failures: same global visibility as the
            // legacy path — the downloads view shows the error too, but a
            // user chatting elsewhere must still be told it failed.
            window.__TAURI__.event.listen('mp_download_failed', (event) => {
                const d = event.payload || {};
                console.error('[MODELS] Marketplace download failed:', d.id, d.error);
                notifications.error({
                    title: t('Download failed') + `: ${d.model_name || 'model'}`,
                    description: String(d.error || 'Unknown error'),
                    duration: 12000,
                    key: `mp-dl-err-${d.id}`,
                });
            });

            // The backend auto-switched models because the selected file
            // was deleted/truncated outside the app — reflect it in the UI
            // instead of leaving the picker on a ghost entry.
            window.__TAURI__.event.listen('model_auto_switched', (event) => {
                const p = event.payload || {};
                console.warn('[MODELS] auto-switched:', p.from, '->', p.to);
                if (p.to) this.currentModel = p.to;
                this.loadModelsForPicker?.();
                modelService.discover()
                    .then(ms => { this.availableModels = ms || []; })
                    .catch(() => {});
                notifications.warning({
                    title: t('Model file missing'),
                    description: t('Switched to') + ` ${p.to || ''}`,
                    duration: 10000,
                    key: `model-auto-switched-${p.to}`,
                });
            });

            // Generation stats event
            window.__TAURI__.event.listen('generation_stats', (event) => {
                const stats = event.payload;
                if (!this._eventForCurrentGeneration(stats)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('stats', stats);
                    return;
                }
                console.log('[STATS] Generation stats received:', stats);
                this.updateGenerationStats(stats);
            });

            // The backend stamps each persisted assistant row — hand the DB
            // id to the live bubble so rating/actions can target it.
            window.__TAURI__.event.listen('assistant_message_saved', (event) => {
                const p = event.payload || {};
                if (p.conversation_id !== this.currentConversationId) return;
                const container = document.getElementById('messages-content')
                    || document.querySelector('.messages-content');
                if (!container) return;
                const bubbles = [...container.querySelectorAll('.message.assistant:not([data-message-id])')];
                const target = bubbles[bubbles.length - 1];
                if (target) target.dataset.messageId = p.message_id;
            });

            // Same stamping for the user bubble saved at send time.
            window.__TAURI__.event.listen('user_message_saved', (event) => {
                const p = event.payload || {};
                if (p.conversation_id !== this.currentConversationId) return;
                const container = document.getElementById('messages-content')
                    || document.querySelector('.messages-content');
                if (!container) return;
                const bubbles = [...container.querySelectorAll('.message.user:not([data-message-id])')];
                const target = bubbles[bubbles.length - 1];
                if (target) target.dataset.messageId = p.message_id;
            });
        }
    }

    async registerMockTool() {
        try {
            const mockTool = {
                name: 'mock_echo',
                description: t('A mock tool that echoes back the arguments for testing purposes'),
                parameters: {
                    type: 'object',
                    properties: {
                        message: {
                            type: 'string',
                            description: t('The message to echo back')
                        }
                    },
                    required: ['message']
                }
            };
            await tauriClient.registerTool(mockTool);
            console.log('[TOOLS] Mock tool registered in frontend');
        } catch (error) {
            console.error('[TOOLS] Failed to register mock tool:', error);
        }
    }

    // ------------------------------------------------------------------
    // Auralyne Flow "continue?" banner
    // ------------------------------------------------------------------

    static FLOW_CONTINUE_TEXT = 'Continue — you stopped before the task was finished. Check the screen and keep going until it is actually done.';

    showFlowContinuePrompt(payload) {
        this.hideFlowContinuePrompt();
        const host = document.querySelector('.conversation-input-container');
        if (!host) return;
        const say = String(payload.say || '').slice(0, 160)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
        const bar = document.createElement('div');
        bar.id = 'flow-continue-banner';
        bar.className = 'flow-continue-banner';
        bar.innerHTML = `
            <div class="fc-text">
                <strong>${t('Auralyne Flow stopped early')}</strong>
                <span class="fc-say">${say}</span>
                <span class="fc-hint">${t('The model seems to have paused mid-task. Want it to continue?')}</span>
            </div>
            <div class="fc-actions">
                <button type="button" class="fc-btn fc-btn-ghost" data-fc="never">${t('Don’t ask again')}</button>
                <button type="button" class="fc-btn fc-btn-ghost" data-fc="always">${t('Always continue')}</button>
                <button type="button" class="fc-btn fc-btn-primary" data-fc="once">${t('Continue')}</button>
            </div>`;
        bar.querySelector('[data-fc="once"]').addEventListener('click', () => {
            this.hideFlowContinuePrompt();
            tauriClient.freefallSendText(StreamingMethods.FLOW_CONTINUE_TEXT).catch(() => {});
        });
        bar.querySelector('[data-fc="always"]').addEventListener('click', () => {
            this.hideFlowContinuePrompt();
            tauriClient.freefallSettingsSet(null, null, true, null).catch(() => {});
            tauriClient.freefallSendText(StreamingMethods.FLOW_CONTINUE_TEXT).catch(() => {});
        });
        bar.querySelector('[data-fc="never"]').addEventListener('click', () => {
            this.hideFlowContinuePrompt();
            tauriClient.freefallSettingsSet(null, null, null, false).catch(() => {});
        });
        host.insertBefore(bar, host.firstChild);
    }

    hideFlowContinuePrompt() {
        document.getElementById('flow-continue-banner')?.remove();
    }

    workingLabelFor(state, detail = '') {
        switch (state) {
            case 'tool':
                return detail ? `Executing ${detail}...` : 'Executing tool...';
            case 'tool_prepare':
                return 'Preparing tool call…';
            case 'thinking':
                return 'Thinking…';
            case 'loading':
                return 'Loading model…';
            case 'error':
                return 'Something went wrong';
            case 'waiting':
            default:
                return 'Working...';
        }
    }

    // ---- ask_user interactive card ----

    // ------------------------------------------------------------------
    // Composer panel: a single surface above the input bar hosting the
    // interactive widgets (ask_user questions, command approvals). The
    // chat message keeps a compact, non-interactive record of each one.
    // ------------------------------------------------------------------

}
