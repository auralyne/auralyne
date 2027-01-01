// AuralyneApp — Composer panel, ask_user and approval cards, working indicator.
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
const auralyneLogo = '/auralyne-logo.png';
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
export class CardsMethods {
    renderComposerPanel() {
        const panel = this.composerPanelEl();
        if (!panel) return;
        this._initComposerSheet();
        const content = document.getElementById('composer-sheet-content');
        if (!content) return;
        content.innerHTML = '';

        const convId = this.currentConversationId;
        const kind = this._composerKind;
        let hasWidgets = false;

        // Pending command approvals render as a widget glued above the
        // input bar; the in-stream card stays a passive record.
        for (const req of (this.pendingApprovals ? this.pendingApprovals.values() : [])) {
            if (req.conversation_id === convId && !req.answered) {
                content.appendChild(this.buildApprovalWidget(req));
                hasWidgets = true;
            }
        }
        for (const req of this.pendingAskUsers.values()) {
            if (req.conversation_id === convId && !req.answered) {
                content.appendChild(this.buildAskUserWidget(req));
                hasWidgets = true;
            }
        }

        // Media generation: install approvals + live job progress render
        // as composer widgets too — the chat never blocks on a download
        // or a diffusion run, the card just sits above the input bar.
        if (!this.pendingMediaInstalls) this.pendingMediaInstalls = new Map();
        if (!this.pendingMediaJobs) this.pendingMediaJobs = new Map();
        for (const job of this.pendingMediaInstalls.values()) {
            if (!job.answered) {
                content.appendChild(this.buildMediaInstallWidget(job));
                hasWidgets = true;
            }
        }
        for (const job of this.pendingMediaJobs.values()) {
            if (this._mediaJobTerminal(job)) {
                this.pendingMediaJobs.delete(job.id);
                continue;
            }
            if (job._hasCanvas) continue; // in-chat gen canvas owns it
            if (job.state === 'awaiting_approval') continue; // install widget covers it
            content.appendChild(this.buildMediaJobWidget(job));
            hasWidgets = true;
        }

        // User menus only render when no mandatory widget is pending.
        if (!hasWidgets && kind === 'attach') {
            content.appendChild(this.buildAttachSheet());
        } else if (!hasWidgets && kind === 'tools') {
            content.appendChild(this.buildToolsSheet());
        } else if (!hasWidgets && kind === 'autonomy') {
            content.appendChild(this.buildAutonomySheet());
        }

        // Embedded pickers: visible only for their own kind, no widgets.
        const showPickers = !hasWidgets;
        const mp = document.getElementById('model-picker-popover');
        const tp = document.getElementById('thinking-effort-popover');
        mp?.classList.toggle('sheet-active', showPickers && kind === 'model');
        tp?.classList.toggle('sheet-active', showPickers && kind === 'thinking');

        const menuVisible = !hasWidgets
            && (content.childElementCount > 0 || kind === 'model' || kind === 'thinking');
        panel.classList.toggle('hidden', !(hasWidgets || menuVisible));

    }

    // ask_user questions live ONLY in the composer widget above the input
    // bar — no card is rendered inside the message flow. The outcome shows
    // up as a regular tool line (ask_user is no longer hidden).
    renderAskUserCard(requestId) {
        this.renderComposerPanel();
        this.requestStreamScroll();
    }

    // Interactive widget rendered inside the composer panel.
    buildAskUserWidget(req) {
        const requestId = req.request_id;
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-ask';
        widget.dataset.requestId = requestId;

        const head = document.createElement('div');
        head.className = 'composer-widget-head';
        head.textContent = t('Assistant has a question');
        widget.appendChild(head);

        const question = document.createElement('div');
        question.className = 'ask-user-question';
        question.textContent = req.question;
        widget.appendChild(question);

        const finish = (answer) => {
            if (widget.classList.contains('composer-answered')) return;
            widget.classList.add('composer-answered');
            widget.querySelectorAll('button, input').forEach(el => { el.disabled = true; });
            const pending = this.pendingAskUsers.get(requestId);
            if (pending) pending.answered = true;
            tauriClient.submitAskUserAnswer(requestId, answer).catch(err => {
                console.error('[ASK_USER] Failed to submit answer:', err);
            });
            this.renderComposerPanel();
        };

        if (Array.isArray(req.options) && req.options.length > 0) {
            const optionsEl = document.createElement('div');
            optionsEl.className = 'ask-user-options';
            for (const opt of req.options) {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className = 'ask-user-option';
                btn.textContent = opt;
                btn.addEventListener('click', () => finish(opt));
                optionsEl.appendChild(btn);
            }
            widget.appendChild(optionsEl);
        }

        const inputRow = document.createElement('div');
        inputRow.className = 'ask-user-input-row';
        const input = document.createElement('input');
        input.type = 'text';
        input.className = 'ask-user-input';
        input.placeholder = t('Type your answer…');
        const sendBtn = document.createElement('button');
        sendBtn.type = 'button';
        sendBtn.className = 'ask-user-send';
        sendBtn.textContent = t('Send');
        const skipBtn = document.createElement('button');
        sendBtn.type = 'button';
        skipBtn.className = 'ask-user-skip';
        skipBtn.textContent = t('Skip');
        sendBtn.addEventListener('click', () => {
            const value = input.value.trim();
            if (value) finish(value);
        });
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') sendBtn.click();
        });
        skipBtn.addEventListener('click', () => finish(''));
        inputRow.appendChild(input);
        inputRow.appendChild(sendBtn);
        inputRow.appendChild(skipBtn);
        widget.appendChild(inputRow);

        // Focus once the panel is visible.
        setTimeout(() => input.focus(), 50);
        return widget;
    }

    // Command approvals live ONLY in the composer widget above the input
    // bar — no card is rendered inside the message flow. The gated command
    // itself shows up as a regular tool line once it runs or is refused.
    renderApprovalCard(req) {
        this.renderComposerPanel();
        this.requestStreamScroll();
    }

    // Interactive approval widget rendered inside the composer panel,
    // glued above the input bar while a command waits for a decision.
    buildApprovalWidget(req) {
        const requestId = req.request_id;
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-approval';
        widget.dataset.requestId = requestId;

        const card = document.createElement('div');
        card.className = 'approval-card';
        card.dataset.requestId = requestId;

        const head = document.createElement('div');
        head.className = 'approval-head';
        const title = document.createElement('span');
        title.className = 'approval-title';
        title.textContent = t('Command approval');
        const risk = document.createElement('span');
        risk.className = `approval-risk approval-risk-${req.risk || 'sensitive'}`;
        risk.textContent = (req.risk || 'sensitive').toUpperCase();
        head.appendChild(title);
        head.appendChild(risk);
        card.appendChild(head);

        if (req.explanation) {
            const why = document.createElement('div');
            why.className = 'approval-why';
            why.textContent = req.explanation;
            card.appendChild(why);
        }

        const pre = document.createElement('pre');
        pre.className = 'approval-cmd';
        const code = document.createElement('code');
        code.textContent = req.command;
        pre.appendChild(code);
        card.appendChild(pre);

        if (Array.isArray(req.segments) && req.segments.length > 1) {
            const segs = document.createElement('div');
            segs.className = 'approval-segments';
            for (const s of req.segments) {
                const row = document.createElement('div');
                row.className = 'approval-segment';
                const badge = document.createElement('span');
                badge.className = `approval-risk approval-risk-${s.risk}`;
                badge.textContent = s.risk;
                const txt = document.createElement('code');
                txt.textContent = s.command;
                row.appendChild(badge);
                row.appendChild(txt);
                segs.appendChild(row);
            }
            card.appendChild(segs);
        }

        if (req.preview) {
            const pv = document.createElement('pre');
            pv.className = 'approval-preview';
            pv.textContent = req.preview;
            card.appendChild(pv);
        }

        this.appendApprovalActions(card, req);
        widget.appendChild(card);
        return widget;
    }

    // Yes/No + "always allow" scope menu appended to the in-stream approval
    // card, so the request can be answered where it appears (like a tool
    // call) instead of inside the composer sheet.
    appendApprovalActions(card, req) {
        const requestId = req.request_id;
        const answered = (scope) => {
            if (card.classList.contains('approval-answered')) return;
            card.classList.add('approval-answered');
            card.querySelectorAll('button').forEach(b => { b.disabled = true; });
            const statusText = scope === 'deny'
                ? 'Refused — the command was not executed.'
                : scope === 'once'
                    ? 'Allowed once.'
                    : `Always allowed (${scope}) for this ${scope === 'global' ? 'app' : scope}.`;
            // Update every card for this request: the widget above the
            // input bar and the passive record inside the message flow.
            document.querySelectorAll(`.approval-card[data-request-id="${requestId}"]`).forEach(c => {
                c.classList.add('approval-answered');
                c.querySelectorAll('button').forEach(b => { b.disabled = true; });
                const old = c.querySelector('.approval-status');
                if (old) old.remove();
                const status = document.createElement('div');
                status.className = 'approval-status';
                status.textContent = statusText;
                c.appendChild(status);
            });
            const pending = this.pendingApprovals && this.pendingApprovals.get(requestId);
            if (pending) pending.answered = true;
            tauriClient.submitApprovalResponse(requestId, scope !== 'deny', scope === 'deny' ? 'once' : scope)
                .catch(err => console.error('[APPROVAL] submit failed:', err));
            this.renderComposerPanel();
        };

        const actions = document.createElement('div');
        actions.className = 'approval-actions';

        const yesBtn = document.createElement('button');
        yesBtn.type = 'button';
        yesBtn.className = 'approval-yes';
        yesBtn.textContent = t('Yes');
        yesBtn.addEventListener('click', () => answered('once'));

        // Compound commands can only be approved once — persistent grants
        // are per-category and must never cover chained operations.
        if (!req.compound) {
            const wrap = document.createElement('div');
            wrap.className = 'approval-yes-wrap';
            const arrow = document.createElement('button');
            arrow.type = 'button';
            arrow.className = 'approval-arrow';
            arrow.setAttribute('aria-label', 'Always allow options');
            arrow.innerHTML = '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M6 9l6 6 6-6"/></svg>';
            const menu = document.createElement('div');
            menu.className = 'approval-menu';

            const mkItem = (label, scope) => {
                const it = document.createElement('button');
                it.type = 'button';
                it.className = 'approval-menu-item';
                it.textContent = label;
                it.addEventListener('click', (e) => {
                    e.stopPropagation();
                    answered(scope);
                });
                return it;
            };
            menu.appendChild(mkItem('Yes, always allow this command on this chat', 'chat'));
            if (req.has_workspace) {
                menu.appendChild(mkItem('Yes, always allow this command on this workspace', 'workspace'));
            }
            menu.appendChild(mkItem('Yes, always allow this command', 'global'));

            arrow.addEventListener('click', (e) => {
                e.stopPropagation();
                menu.classList.toggle('open');
            });
            document.addEventListener('click', function outside(ev) {
                if (!wrap.contains(ev.target)) menu.classList.remove('open');
            }, { once: true });
            wrap.appendChild(yesBtn);
            wrap.appendChild(arrow);
            wrap.appendChild(menu);
            actions.appendChild(wrap);
        } else {
            actions.appendChild(yesBtn);
        }

        const noBtn = document.createElement('button');
        noBtn.type = 'button';
        noBtn.className = 'approval-no';
        noBtn.textContent = t('No');
        noBtn.addEventListener('click', () => answered('deny'));
        actions.appendChild(noBtn);
        card.appendChild(actions);
    }

    // Pending ask_user / approval widgets re-render from their maps after
    // the conversation DOM is rebuilt (switch, regeneration, etc.).
    restoreAskUserCards() {
        this.renderComposerPanel();
    }

    restoreApprovalCards() {
        this.renderComposerPanel();
    }

    // ---- Media generation widgets -------------------------------------

    _mediaJobTerminal(job) {
        return ['completed', 'failed', 'cancelled'].includes(job && job.state);
    }

    // Segmented overall progress: each pipeline phase owns a slice of
    // the bar so it never resets when the stage changes —
    //   queue/approval ~1% · install 2→62% (bytes) · verifying ~63%
    //   · generation 66→100% (engine progress) · finalizing ~97%
    // Skipped phases simply jump forward; monotonic guard below makes
    // sure a late stage regression can't move the bar backwards.
    _mediaOverallProgress(job) {
        const stage = job.stage || job.state || '';
        const p = Math.max(0, Math.min(1, job.progress || 0));
        if (job.state === 'completed') return 1;
        if (stage === 'awaiting_approval' || stage === 'queued') return 0.01;
        if (job.state === 'installing' || stage.startsWith('installing')) {
            return 0.02 + p * 0.60;
        }
        if (stage === 'verifying') return 0.63;
        if (job.state === 'generating' || stage.startsWith('generating')) {
            return 0.66 + p * 0.34;
        }
        if (stage === 'finalizing' || stage === 'preparing') return 0.97;
        return Math.max(p, 0.02);
    }

    // Monotonic wrapper: stores the highest fraction seen on the job
    // object itself so widget + canvas stay in sync.
    _mediaProgressShown(job) {
        const v = this._mediaOverallProgress(job);
        const prev = job._shownProgress || 0;
        const out = Math.max(v, prev);
        job._shownProgress = out;
        return out;
    }

    _fmtBytes(mb) {
        const bytes = (mb || 0) * 1024 * 1024;
        if (bytes >= 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
        return `${Math.round(bytes / 1024 / 1024)} MB`;
    }

    // "1.2 GB / 9.8 GB · 12.4 MB/s" — the rate makes a slow download
    // visibly alive instead of looking frozen.
    _mediaBytesSub(job) {
        if (!(job && job.bytes_total > 0)) return '';
        let s = `${this._fmtBytes(job.bytes_done / 1048576)} / ${this._fmtBytes(job.bytes_total / 1048576)}`;
        if (job._rateBps > 512 * 1024) s += ` · ${(job._rateBps / 1048576).toFixed(1)} MB/s`;
        return s;
    }

    // Patch an already-rendered media job widget in place. Returns true
    // when the widget was found and updated — callers must NOT rebuild
    // the whole composer panel on every progress tick (it flickers).
    _updateMediaJobWidget(job) {
        const card = document.querySelector(`.media-job-card[data-job-id="${job.id}"]`);
        if (!card) return false;
        if (this._mediaJobTerminal(job)) {
            // Terminal states need the panel rebuild to drop the widget.
            this.renderComposerPanel();
            return true;
        }
        const kindLabel = job.kind === 'video' ? t('Video') : t('Image');
        const title = card.querySelector('.media-job-title');
        if (title) title.textContent = `${kindLabel} — ${this._mediaStageLabel(job)}`;
        const fill = card.querySelector('.media-job-fill');
        if (fill) {
            const pct = Math.max(0, Math.min(100, Math.round(this._mediaProgressShown(job) * 100)));
            fill.style.width = `${pct}%`;
        }
        let sub = card.querySelector('.media-job-sub');
        const showSub = job.bytes_total > 0 && job.bytes_done > 0;
        if (showSub) {
            const text = this._mediaBytesSub(job);
            if (sub) {
                sub.textContent = text;
            } else {
                sub = document.createElement('div');
                sub.className = 'media-job-sub';
                sub.textContent = text;
                card.appendChild(sub);
            }
        } else if (sub) {
            sub.remove();
        }
        return true;
    }

    _mediaStageLabel(job) {
        const stage = job.stage || job.state || '';
        const map = {
            queued: t('Queued'),
            awaiting_approval: t('Waiting for approval'),
            installing: t('Installing'),
            installing_engine: t('Installing engine'),
            installing_model: t('Downloading model'),
            verifying: t('Verifying files'),
            preparing: t('Preparing'),
            generating: t('Generating'),
            generating_api: t('Generating (cloud)'),
            finalizing: t('Finishing'),
            completed: t('Done'),
            failed: t('Failed'),
            cancelled: t('Cancelled'),
        };
        if (map[stage]) return map[stage];
        // Engine progress stages arrive as "stage:detail" — show the
        // detail when present, else the head without a dangling colon.
        if (stage.includes(':')) {
            const [head, ...rest] = stage.split(':');
            const detail = rest.join(':').trim();
            return (detail || head.trim() || t('Working')).replace(/_/g, ' ');
        }
        return (stage || t('Working')).replace(/_/g, ' ');
    }

    // Install proposal: the backend paused the job until the user
    // approves the download. Payload mirrors `media_install_required`.
    buildMediaInstallWidget(payload) {
        const jobId = payload.job_id;
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-approval';

        const card = document.createElement('div');
        card.className = 'approval-card media-install-card';
        card.dataset.jobId = jobId;

        const head = document.createElement('div');
        head.className = 'approval-head';
        const title = document.createElement('span');
        title.className = 'approval-title';
        title.textContent = t('Media engine install');
        const risk = document.createElement('span');
        risk.className = 'approval-risk approval-risk-sensitive';
        risk.textContent = t('DOWNLOAD');
        head.appendChild(title);
        head.appendChild(risk);
        card.appendChild(head);

        const totalGb = ((payload.total_bytes || 0) / 1024 / 1024 / 1024).toFixed(1);
        const parts = [];
        if (payload.engine_bytes) parts.push(`${payload.engine_name || 'engine'} (~${this._fmtBytes(payload.engine_bytes / 1024 / 1024)})`);
        if (payload.model_bytes) parts.push(`${payload.model_name || 'model'} (~${this._fmtBytes(payload.model_bytes / 1024 / 1024)})`);
        const why = document.createElement('div');
        why.className = 'approval-why';
        why.textContent = t(
            'To generate this media, Auralyne needs to install {what} — about {size} of disk. It runs fully on your machine afterwards.',
            { what: parts.join(' + ') || 'the generation engine', size: `${totalGb} GB` }
        );
        card.appendChild(why);

        const actions = document.createElement('div');
        actions.className = 'approval-actions';
        const answer = (approve) => {
            if (card.classList.contains('approval-answered')) return;
            card.classList.add('approval-answered');
            card.querySelectorAll('button').forEach(b => { b.disabled = true; });
            const pending = this.pendingMediaInstalls && this.pendingMediaInstalls.get(jobId);
            if (pending) pending.answered = true;
            const status = document.createElement('div');
            status.className = 'approval-status';
            status.textContent = approve ? t('Installing…') : t('Install declined — generation cancelled.');
            card.appendChild(status);
            tauriClient.mediaDecideInstall(jobId, approve)
                .catch(err => console.error('[MEDIA] decide_install failed:', err));
            this.renderComposerPanel();
        };
        const yesBtn = document.createElement('button');
        yesBtn.type = 'button';
        yesBtn.className = 'approval-yes';
        yesBtn.textContent = t('Install');
        yesBtn.addEventListener('click', () => answer(true));
        const noBtn = document.createElement('button');
        noBtn.type = 'button';
        noBtn.className = 'approval-no';
        noBtn.textContent = t('Not now');
        noBtn.addEventListener('click', () => answer(false));
        actions.appendChild(yesBtn);
        actions.appendChild(noBtn);
        card.appendChild(actions);
        widget.appendChild(card);
        return widget;
    }

    // Live job progress widget (install handled by the approval card).
    buildMediaJobWidget(job) {
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-media';

        const card = document.createElement('div');
        card.className = 'media-job-card';
        card.dataset.jobId = job.id;

        const head = document.createElement('div');
        head.className = 'media-job-head';
        const kindLabel = job.kind === 'video' ? t('Video') : t('Image');
        const title = document.createElement('span');
        title.className = 'media-job-title';
        title.textContent = `${kindLabel} — ${this._mediaStageLabel(job)}`;
        head.appendChild(title);

        const cancelBtn = document.createElement('button');
        cancelBtn.type = 'button';
        cancelBtn.className = 'media-job-cancel';
        cancelBtn.textContent = t('Cancel');
        cancelBtn.addEventListener('click', () => {
            cancelBtn.disabled = true;
            tauriClient.mediaCancelJob(job.id)
                .catch(err => console.error('[MEDIA] cancel failed:', err));
        });
        head.appendChild(cancelBtn);
        card.appendChild(head);

        const bar = document.createElement('div');
        bar.className = 'media-job-bar';
        const fill = document.createElement('div');
        fill.className = 'media-job-fill';
        const pct = Math.max(0, Math.min(100, Math.round((job.progress || 0) * 100)));
        fill.style.width = `${pct}%`;
        bar.appendChild(fill);
        card.appendChild(bar);

        // Byte-level detail while downloading.
        if (job.state === 'installing' && job.bytes_total > 0) {
            const sub = document.createElement('div');
            sub.className = 'media-job-sub';
            sub.textContent = `${this._fmtBytes(job.bytes_done / 1024 / 1024)} / ${this._fmtBytes(job.bytes_total / 1024 / 1024)}`;
            card.appendChild(sub);
        }
        widget.appendChild(card);
        return widget;
    }

    showWorkingIndicator(state = 'waiting', detail = '') {
        if (!this.isGenerating && state !== 'error') return;

        // TaskFlow: while a plan is live the engine status lives INSIDE
        // the plan block (top status row) - the floating indicator is
        // never shown for plan generations.
        if (this._tfLiveActive && this._tfLiveActive()) {
            this._tfSetStatus(state, detail);
            return;
        }

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;
        // Must stay INSIDE the last assistant .message: selectors like
        // '.message.assistant:last-child' are used by the streaming handlers.
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        if (!this.workingIndicator) {
            this.workingIndicator = document.createElement('div');
            this.workingIndicator.className = 'working-indicator';

            const logo = document.createElement('img');
            logo.className = 'working-logo';
            logo.src = auralyneLogo;
            logo.alt = 'Auralyne';

            const label = document.createElement('span');
            label.className = 'working-label';

            this.workingIndicator.appendChild(logo);
            this.workingIndicator.appendChild(label);
        }

        const label = this.workingIndicator.querySelector('.working-label');
        const newLabel = this.workingLabelFor(state, detail);

        // tool_call_streaming fires per chunk: when the displayed status is
        // already correct, skip ALL DOM work and the scroll re-plan - that
        // per-chunk layout pass was a major source of scroll jitter.
        const sig = `${state}|${newLabel}`;
        if (sig === this._workingSig
            && !this.workingIndicator.classList.contains('hidden')
            && !this.workingIndicator.classList.contains('working-indicator-exit')
            && lastMessage.contains(this.workingIndicator)) {
            return;
        }
        this._workingSig = sig;

        // Cancel any pending hide animation: the indicator is needed again.
        clearTimeout(this._workingHideTimer);
        this.workingIndicator.classList.remove('working-indicator-exit');

        // Pinned at the END of the message flow, right before the stream
        // marker: the working status stays at the visible stream frontier.
        // (Top-pinning scrolled it out of view on long multi-phase messages,
        // leaving silent phases like prompt evaluation with no status.)
        // Only re-insert when needed: every DOM move restarts the logo's CSS
        // animation - with per-chunk events that made the spinner stutter.
        const contentDiv = lastMessage.querySelector('.message-content');
        const parent = contentDiv || lastMessage;
        const marker = contentDiv && this.streamMarker && this.streamMarkerParent === contentDiv
            ? this.streamMarker
            : null;
        if (marker) {
            if (this.workingIndicator.parentNode !== contentDiv ||
                this.workingIndicator.nextElementSibling !== marker) {
                contentDiv.insertBefore(this.workingIndicator, marker);
            }
        } else if (this.workingIndicator.parentNode !== parent ||
            parent.lastElementChild !== this.workingIndicator) {
            parent.appendChild(this.workingIndicator);
        }
        const wasHidden = this.workingIndicator.classList.contains('hidden');
        this.workingIndicator.dataset.state = state;
        this.workingIndicator.classList.toggle('hidden', false);
        this.updateWorkingLabel(label, newLabel, !wasHidden);

        // Keep the status visible during generation: the stream auto-scroll
        // correction treats the indicator as part of the generation frontier.
        this.requestStreamScroll();
    }

    updateWorkingLabel(label, newLabel, animate) {
        if (label.textContent === newLabel) return;
        clearTimeout(this._workingLabelTimer);

        if (!animate) {
            label.textContent = newLabel;
            return;
        }

        // Wipe the old label out to the left, swap the text, wipe the new one in.
        label.classList.add('working-label-exit');
        this._workingLabelTimer = setTimeout(() => {
            label.textContent = newLabel;
            label.classList.remove('working-label-exit');
            label.classList.add('working-label-enter');
            requestAnimationFrame(() => {
                label.classList.remove('working-label-enter');
            });
        }, 160);
    }

    hideWorkingIndicator() {
        // First streamed chunk (or generation end) means the model is up.
        this._modelLoading = false;
        // TaskFlow: streamed content also silences the in-block status row.
        const tfStatus = this._tfLiveBlockEl && this._tfLiveBlockEl.isConnected
            ? this._tfLiveBlockEl.querySelector('.tf-status')
            : null;
        if (tfStatus) tfStatus.classList.add('hidden');
        if (!this.workingIndicator) return;
        if (this.workingIndicator.classList.contains('hidden') ||
            this.workingIndicator.classList.contains('working-indicator-exit')) {
            return;
        }

        // Slide the whole indicator out to the left, then hide it.
        this._workingSig = null;
        this.workingIndicator.classList.add('working-indicator-exit');
        clearTimeout(this._workingHideTimer);
        this._workingHideTimer = setTimeout(() => {
            this.workingIndicator.classList.add('hidden');
            this.workingIndicator.classList.remove('working-indicator-exit');
        }, 180);
    }

}
