// AuralyneApp — TaskFlow: dynamic work-plan block fed by real tool execution.
// Methods are mixed into AuralyneApp.prototype (see mixins.js).
//
// Data flow:
//  - Live: `taskflow_plan` events carry the plan snapshot (steps/statuses);
//    ops come from the existing tool_call records which carry
//    `taskflow_step`. Nothing is invented client-side.
//  - Reload: `get_taskflow_plans` returns persisted plans; ops are grouped
//    from tool_calls.taskflow_step.

import tauriClient from '../backend/TauriClient.js';

const TF_MAX_RENDERED_OPS = 500;
// Reserved taskflow_step prefix (mirrors STEP_OTHER in taskflow.rs): calls
// made before the plan was declared group into the "Other operations"
// section of the plan instead of the classic tool timeline. The persisted
// plan row id is appended (`__other__:<plan_id>`); a bare `__other__` is
// used when the plan failed to persist.
const TF_OTHER = '__other__';
const TF_STATUS_LABEL = {
    pending: 'Pending',
    in_progress: 'In progress',
    completed: 'Completed',
    failed: 'Failed',
    blocked: 'Blocked',
    skipped: 'Skipped',
    interrupted: 'Interrupted',
};

export class TaskFlowMethods {
    _tfLivePlan() {
        return this._taskflowLivePlan || null;
    }

    // A live (not yet ended) plan makes the TaskFlow block the activity
    // surface: ops render grouped per step AND thinking/assistant text
    // stream into the active step's chronological feed, mixed with the
    // op rows by arrival time. Before the plan exists (or after it ends)
    // both stay in the normal message flow.
    _tfLiveActive() {
        const p = this._taskflowLivePlan;
        return !!(p && !p.ended);
    }

    // Engine status line at the TOP of the block (Thinking… / Preparing
    // tool call… / Executing X… / Working…). Replaces the floating
    // working indicator while a plan is live.
    _tfSetStatus(state, detail = '') {
        const block = this._tfLiveBlockEl;
        if (!block || !block.isConnected) return;
        const el = block.querySelector('.tf-status');
        // display:none = plan ended (persisted render) - never resurrect it.
        if (!el || el.style.display === 'none') return;
        el.dataset.state = state || '';
        const label = el.querySelector('.tf-status-label');
        if (label) {
            const text = this.workingLabelFor
                ? this.workingLabelFor(state, detail)
                : 'Working…';
            if (label.textContent !== text) label.textContent = text;
        }
        el.classList.remove('hidden');
    }

    // ---- Live event entry point (streaming.js listener) ----
    handleTaskflowPlan(payload) {
        if (!payload || payload.conversation_id !== this.currentConversationId) return;
        // Live view keeps ONE block per generation: a re-'set' plan creates a
        // new persisted row (history) but updates the same live block.
        // The persisted id is kept aside: "other operations" tags carry it
        // so they match the rows the backend retro-tagged on 'set'.
        const prevPlan = this._taskflowLivePlan;
        const hadLivePlan = !!(prevPlan && !prevPlan.ended);
        const prevRealId = prevPlan ? prevPlan._tfRealId : null;
        const realPlanId = payload.plan_id;
        payload._tfOtherTag = realPlanId ? `${TF_OTHER}:${realPlanId}` : TF_OTHER;
        payload._tfRealId = realPlanId;
        // Stale 'ended' markers: a previous generation's plan must never
        // close the plan of the generation now running. Accept an end
        // event only for the plan row currently live (same persisted id).
        if (payload.ended) {
            const live = this._taskflowLivePlan;
            if (!live || live.ended) return;
            if (live._tfRealId != null && realPlanId !== live._tfRealId) return;
        }
        payload.plan_id = 'live';
        this._taskflowLivePlan = payload;
        const contentDiv = this._taskflowLiveContentDiv();
        if (!contentDiv) return;
        // First plan of the generation: tool calls made before it was
        // declared already rendered as classic lines - pull them into the
        // plan's "Other operations" section so nothing leaks outside it.
        if (!hadLivePlan) this._tfSweepPrePlanCalls(contentDiv, payload);
        // A NEW plan row (set/re-set) means the reasoning phase that
        // produced it is over: close any open thinking preview. Step
        // updates on the same plan row must NOT collapse it - the
        // preview now lives inside the plan feed and keeps streaming.
        const newPlanRow = !hadLivePlan || (realPlanId != null && realPlanId !== prevRealId);
        if (newPlanRow) {
            // Collapse across the whole thread, not just this message:
            // an earlier iteration's preview may still be open.
            const thread = document.getElementById('messages-content');
            (thread || contentDiv).querySelectorAll('.thinking-block:not(.is-closing)').forEach(el => {
                this._closeThinkingBlock && this._closeThinkingBlock(el);
            });
            this._thinkingBlock = null;
        }
        // A plan just went live: the floating working indicator is replaced
        // by the status row inside the block from now on.
        this.hideWorkingIndicator && this.hideWorkingIndicator();
        this._renderTaskflowBlock(contentDiv, payload, this._tfLiveOpsByStep(payload), true, this._tfLiveOtherOps(payload));
        // First plan of the generation: thinking/text streamed before the
        // plan was declared join the plan's activity feed, so the block is
        // the sole chronological activity surface for the whole generation.
        if (!hadLivePlan && this._tfSweepPrePlanFlow) {
            this._tfSweepPrePlanFlow(contentDiv);
            this.refreshTaskflowOps();
        }
        this.requestStreamScroll && this.requestStreamScroll();
    }

    // Ops for the live plan, grouped by step id, from activeToolCalls records.
    _tfLiveOpsByStep(plan) {
        const byStep = new Map();
        const stepIds = new Set((plan.steps || []).map(s => s.id));
        for (const rec of this.activeToolCalls.values()) {
            const sid = rec.taskflowStep;
            if (!sid || !stepIds.has(sid)) continue;
            if (this.isToolCallHidden && this.isToolCallHidden(rec.name)) continue;
            if (!byStep.has(sid)) byStep.set(sid, []);
            byStep.get(sid).push({
                id: rec.id,
                name: rec.name,
                desc: rec.description || null,
                state: rec.state, // running | completed | failed | interrupted
                durationMs: rec.durationMs,
                startedAt: rec.startedAt,
                rec, // live record: enables the tool-detail expand on click
            });
        }
        for (const ops of byStep.values()) {
            ops.sort((a, b) => (a.startedAt || 0) - (b.startedAt || 0));
        }
        return byStep;
    }

    // Live "other operations": records tagged __other__ (calls made before
    // the plan was declared, swept in when the plan went live). The live
    // view has a single plan per generation, so any __other__ tag matches.
    _tfLiveOtherOps() {
        const ops = [];
        for (const rec of this.activeToolCalls.values()) {
            const sid = rec.taskflowStep;
            if (typeof sid !== 'string' || !sid.startsWith(TF_OTHER)) continue;
            if (this.isToolCallHidden && this.isToolCallHidden(rec.name)) continue;
            ops.push({
                id: rec.id,
                name: rec.name,
                desc: rec.description || null,
                state: rec.state,
                durationMs: rec.durationMs,
                startedAt: rec.startedAt,
                rec,
            });
        }
        ops.sort((a, b) => (a.startedAt || 0) - (b.startedAt || 0));
        return ops;
    }

    // Once the first plan of a generation goes live, tool calls that ran
    // before it was declared already sit in the classic timeline as lines.
    // Detach those lines and re-tag the records so they render inside the
    // plan's "Other operations" section - the plan becomes the sole
    // activity surface for the whole generation.
    _tfSweepPrePlanCalls(contentDiv, plan) {
        const tag = plan._tfOtherTag || TF_OTHER;
        let swept = false;
        for (const rec of this.activeToolCalls.values()) {
            if (rec.taskflowStep) continue;
            const line = rec.line;
            if (!line || !line.isConnected || !contentDiv.contains(line)) continue;
            if (rec.detail && rec.detail.isConnected) rec.detail.remove();
            line.remove();
            rec.line = null;
            rec.detail = null;
            rec.taskflowStep = tag;
            swept = true;
        }
        if (swept) {
            this._tfRemoveEmptyToolContainers(contentDiv);
            if (this.currentToolGroup && !this.currentToolGroup.isConnected) {
                this.currentToolGroup = null;
                this._toolGroupOpen = false;
            }
        }
    }

    // Remove .tool-category/.tool-timeline shells left empty after lines
    // were detached (sweep or late taskflow tagging).
    _tfRemoveEmptyToolContainers(root) {
        if (!root || !root.querySelectorAll) return;
        root.querySelectorAll('.tool-category').forEach(cat => {
            if (!cat.querySelector('.tool-line')) cat.remove();
        });
        root.querySelectorAll('.tool-timeline').forEach(tl => {
            if (!tl.querySelector('.tool-category')) tl.remove();
        });
        if (this.currentToolGroup && !this.currentToolGroup.isConnected) {
            this.currentToolGroup = null;
            this._toolGroupOpen = false;
        }
    }

    // ---- Live narrative feed (thinking + assistant text inside steps) ----
    // While a plan is live, thinking blocks and content blocks stream
    // into the ACTIVE step's `.tf-step-stream`, merged chronologically
    // with the step's op rows. Feed elements are stateful DOM (rAF
    // renders, markdown, collapse animations) so they are NEVER rebuilt:
    // they are tracked in `_tfFeedItems` and re-parented on each render.

    _tfActiveStep(plan) {
        const steps = (plan && plan.steps) || [];
        return steps.find(s => s.status === 'in_progress') || steps[steps.length - 1] || null;
    }

    // Persistent per-(block, step-key) stream container. Created lazily so
    // streaming can start appending before the next plan render adopts it.
    _tfStreamFor(block, key) {
        if (!block._tfStreams) block._tfStreams = new Map();
        let s = block._tfStreams.get(key);
        if (!s) {
            s = document.createElement('div');
            s.className = 'tf-step-stream';
            block._tfStreams.set(key, s);
        }
        return s;
    }

    // Where live thinking/text should write: the active step's stream
    // inside the live plan block, or null when no plan is live (callers
    // fall back to the normal message flow).
    _tfLiveFlowTarget() {
        if (!this._tfLiveActive || !this._tfLiveActive()) return null;
        const block = this._tfLiveBlockEl;
        if (!block || !block.isConnected) return null;
        const step = this._tfActiveStep(this._taskflowLivePlan);
        const key = step ? step.id : '__activity__';
        const stream = this._tfStreamFor(block, key);
        // First narrative item for this step: the stream may not be in
        // the DOM yet (created lazily on the streaming path). Render the
        // plan once so the container is adopted before chunks land in it.
        if (!stream.isConnected && this.refreshTaskflowOps) {
            this.refreshTaskflowOps();
        }
        return { parent: stream, key };
    }

    _tfFeedItemsForBlock(block) {
        return (this._tfFeedItems || []).filter(it => it.block === block && !it.el._tfDead);
    }

    _tfFeedAdopt(el, key, block, ts) {
        if (!el || el._tfFeedItem) return el._tfFeedItem || null;
        const item = { el, ts: ts != null ? ts : Date.now(), stepId: key || '__activity__', block };
        el._tfFeedItem = item;
        (this._tfFeedItems = this._tfFeedItems || []).push(item);
        return item;
    }

    // Register a streaming element (content-block / thinking-block) into
    // the feed of the step that is active right now.
    _tfFeedRegister(el, key) {
        const item = this._tfFeedAdopt(el, key, this._tfLiveBlockEl || null);
        if (item) {
            item.ts = Date.now();
            // The stream may still be detached (e.g. first item routed to
            // the activity section, which renders only once non-empty):
            // render the plan so the container is adopted now.
            const block = item.block;
            const stream = block && block._tfStreams && block._tfStreams.get(item.stepId);
            if (stream && !stream.isConnected && this.refreshTaskflowOps) {
                this.refreshTaskflowOps();
            }
        }
        return item;
    }

    // Thinking/text that streamed BEFORE the first plan was declared:
    // adopt the existing flow elements into the plan's activity feed
    // (DOM order preserved via synthetic timestamps).
    _tfSweepPrePlanFlow(contentDiv) {
        const block = this._tfLiveBlockEl;
        if (!block || !contentDiv) return;
        const els = [...contentDiv.children].filter(el =>
            el.classList && (el.classList.contains('thinking-block') || el.classList.contains('content-block'))
            && !el.classList.contains('is-closing'));
        if (!els.length) return;
        const base = Date.now();
        els.forEach((el, i) => this._tfFeedAdopt(el, '__activity__', block, base + i));
    }

    // The live plan block lives in the last assistant message (the one
    // currently streaming).
    _taskflowLiveContentDiv() {
        const messagesContent = document.getElementById('messages-content');
        const last = messagesContent && messagesContent.querySelector('.message.assistant:last-child');
        return last ? last.querySelector('.message-content') : null;
    }

    // Called after any live tool record changes: re-render ops sections of
    // the live TaskFlow block (cheap - steps are few, ops capped).
    refreshTaskflowOps() {
        const plan = this._tfLivePlan();
        if (!plan) return;
        const contentDiv = this._taskflowLiveContentDiv();
        if (!contentDiv) return;
        this._renderTaskflowBlock(contentDiv, plan, this._tfLiveOpsByStep(plan), true, this._tfLiveOtherOps());
    }

    // Called when a generation ends: mark the plan ended (ops already get
    // 'interrupted' via finalizeToolTimeline). The status row hides; the
    // streamed content stays inside the block as the work record.
    finalizeTaskflow() {
        const plan = this._tfLivePlan();
        if (plan) {
            plan.ended = true;
            this.refreshTaskflowOps();
        }
    }

    // ---- Rendering ----

    _tfStatusIcon(status) {
        switch (status) {
            case 'completed': return '<span class="tf-ic tf-ic-ok">✓</span>';
            case 'failed': return '<span class="tf-ic tf-ic-err">✕</span>';
            case 'blocked': return '<span class="tf-ic tf-ic-err">!</span>';
            case 'skipped': return '<span class="tf-ic tf-ic-mut">–</span>';
            case 'interrupted': return '<span class="tf-ic tf-ic-mut">‖</span>';
            case 'in_progress': return '<span class="tf-ic tf-ic-run"><span class="model-loading-spinner"></span></span>';
            default: return '<span class="tf-ic tf-ic-mut">○</span>';
        }
    }

    _tfOpStateIcon(state) {
        switch (state) {
            case 'completed': return '<span class="tf-op-state tf-op-ok">✓</span>';
            case 'failed': return '<span class="tf-op-state tf-op-err">✕</span>';
            case 'interrupted': return '<span class="tf-op-state tf-op-mut">‖</span>';
            default: return '<span class="tf-op-state tf-op-run"><span class="model-loading-spinner"></span></span>';
        }
    }

    _renderTaskflowBlock(contentDiv, plan, opsByStep, live, otherOps = []) {
        if (!contentDiv || !plan || !plan.steps || plan.steps.length === 0) return;
        const steps = plan.steps;
        const planKey = String(plan.plan_id || plan.message_id || 'live');
        const done = steps.filter(s => s.status === 'completed' || s.status === 'skipped').length;

        let block = contentDiv.querySelector(`.taskflow[data-plan-key="${planKey}"]`);
        const isNew = !block;
        if (!block) {
            block = document.createElement('div');
            block.className = 'taskflow';
            block.dataset.planKey = planKey;
            block.dataset.live = live ? '1' : '0';
            block._tfUserToggles = new Set();
        }
        if (live) {
            this._tfLiveBlockEl = block;
            if (!block._tfStreams) block._tfStreams = new Map();
        }

        // Header: title + progress + collapse toggle.
        let header = block.querySelector('.taskflow-header');
        if (!header) {
            header = document.createElement('div');
            header.className = 'taskflow-header';
            header.innerHTML =
                '<span class="tf-icon"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg></span>' +
                '<span class="tf-title">Task plan</span>' +
                '<span class="tf-progress"></span>' +
                '<span class="tf-chevron">⌄</span>';
            header.addEventListener('click', () => {
                block.classList.toggle('collapsed');
                header.querySelector('.tf-chevron').textContent = block.classList.contains('collapsed') ? '›' : '⌄';
                this._refreshScrollLayoutAfterToggle && this._refreshScrollLayoutAfterToggle();
            });
            block.appendChild(header);
        }
        header.querySelector('.tf-progress').textContent = `${done}/${steps.length}`;

        // Engine status row under the header — only while the plan is live.
        // It replaces the floating working indicator for the whole
        // generation (Thinking… / Preparing tool call… / Executing X…).
        let statusEl = block.querySelector('.tf-status');
        const showStatus = live && !plan.ended;
        if (showStatus && !statusEl) {
            statusEl = document.createElement('div');
            statusEl.className = 'tf-status';
            statusEl.innerHTML =
                '<span class="tf-status-dot"></span>' +
                '<span class="tf-status-label">Working…</span>';
            header.after(statusEl);
        }
        if (statusEl) {
            statusEl.style.display = showStatus ? '' : 'none';
        }

        // Steps container (rebuilt on each update - steps are few).
        let stepsEl = block.querySelector('.taskflow-steps');
        if (!stepsEl) {
            stepsEl = document.createElement('div');
            stepsEl.className = 'taskflow-steps';
            block.appendChild(stepsEl);
        }
        stepsEl.innerHTML = '';

        steps.forEach((step, idx) => {
            const ops = opsByStep ? (opsByStep.get(step.id) || []) : [];
            const stepEl = document.createElement('div');
            stepEl.className = 'tf-step';
            stepEl.dataset.step = step.id;
            stepEl.dataset.status = step.status;

            // Auto-expand: in-progress and failed/blocked steps are open;
            // everything else collapsed unless the user toggled it (the
            // toggle inverts the auto state and is remembered per step).
            const autoOpen = step.status === 'in_progress' || step.status === 'failed' || step.status === 'blocked';
            const userFlipped = block._tfUserToggles.has(step.id);
            stepEl.classList.toggle('open', userFlipped ? !autoOpen : autoOpen);

            const head = document.createElement('div');
            head.className = 'tf-step-header';
            const opCount = ops.length;
            const errCount = ops.filter(o => o.state === 'failed').length;
            head.innerHTML =
                this._tfStatusIcon(step.status) +
                `<span class="tf-step-num">${idx + 1}</span>` +
                `<span class="tf-step-title"></span>` +
                `<span class="tf-step-meta"></span>`;
            head.querySelector('.tf-step-title').textContent = step.title;
            const metaParts = [TF_STATUS_LABEL[step.status] || step.status];
            if (opCount > 0) metaParts.push(`${opCount} op${opCount > 1 ? 's' : ''}`);
            if (errCount > 0) metaParts.push(`${errCount} failed`);
            head.querySelector('.tf-step-meta').textContent = metaParts.join(' · ');
            head.addEventListener('click', () => {
                const nowOpen = !stepEl.classList.contains('open');
                stepEl.classList.toggle('open', nowOpen);
                // Remember only genuine deviations from the auto state.
                if (nowOpen === autoOpen) block._tfUserToggles.delete(step.id);
                else block._tfUserToggles.add(step.id);
                this._refreshScrollLayoutAfterToggle && this._refreshScrollLayoutAfterToggle();
            });
            stepEl.appendChild(head);

            const body = document.createElement('div');
            body.className = 'tf-step-body';
            if (step.description) {
                const d = document.createElement('div');
                d.className = 'tf-step-desc';
                d.textContent = step.description;
                body.appendChild(d);
            }
            if (step.summary) {
                const s = document.createElement('div');
                s.className = 'tf-step-summary';
                s.textContent = step.summary;
                body.appendChild(s);
            }
            // Live plan: once a step has narrative feed items (thinking /
            // assistant text) - or already had them - its body becomes a
            // chronological stream merging op rows and feed elements by
            // timestamp. Steps without feed keep the compact ops list.
            const stepFeed = live
                ? this._tfFeedItemsForBlock(block).filter(it => it.stepId === step.id)
                : [];
            const hasStream = live && block._tfStreams.has(step.id);
            if (live && (stepFeed.length > 0 || hasStream)) {
                body.appendChild(this._tfStepStream(block, step.id, ops, stepFeed));
            } else if (opCount > 0) {
                body.appendChild(this._tfOpsElement(ops));
            }
            stepEl.appendChild(body);
            stepsEl.appendChild(stepEl);
        });

        // "Other operations": calls that ran before the plan was declared
        // (tagged __other__:<plan_id>). Always open - there is no step
        // status to wait for.
        if (otherOps.length > 0) {
            const sec = document.createElement('div');
            sec.className = 'tf-step tf-step-other open';
            sec.dataset.status = 'other';
            const head = document.createElement('div');
            head.className = 'tf-step-header';
            head.innerHTML =
                '<span class="tf-ic tf-ic-mut">•</span>' +
                '<span class="tf-step-title">Other operations</span>' +
                '<span class="tf-step-meta"></span>';
            head.querySelector('.tf-step-meta').textContent =
                `${otherOps.length} op${otherOps.length > 1 ? 's' : ''}`;
            sec.appendChild(head);
            const body = document.createElement('div');
            body.className = 'tf-step-body';
            body.appendChild(this._tfOpsElement(otherOps));
            sec.appendChild(body);
            stepsEl.appendChild(sec);
        }

        // "Activity": narrative feed items that belong to no current step -
        // pre-plan thinking/text swept in at plan creation, or items whose
        // step id disappeared after a plan re-'set'. Always open.
        if (live) {
            const stepKeys = new Set(steps.map(s => s.id));
            const actFeed = this._tfFeedItemsForBlock(block)
                .filter(it => it.stepId === '__activity__' || !stepKeys.has(it.stepId));
            if (actFeed.length > 0) {
                const sec = document.createElement('div');
                sec.className = 'tf-step tf-step-other open';
                sec.dataset.status = 'other';
                const head = document.createElement('div');
                head.className = 'tf-step-header';
                head.innerHTML =
                    '<span class="tf-ic tf-ic-mut">•</span>' +
                    '<span class="tf-step-title">Activity</span>' +
                    '<span class="tf-step-meta"></span>';
                head.querySelector('.tf-step-meta').textContent =
                    `${actFeed.length} item${actFeed.length > 1 ? 's' : ''}`;
                sec.appendChild(head);
                const body = document.createElement('div');
                body.className = 'tf-step-body';
                body.appendChild(this._tfStepStream(block, '__activity__', [], actFeed));
                sec.appendChild(body);
                stepsEl.appendChild(sec);
            }
        }

        // Insert at the flow frontier (before the stream marker / working
        // indicator) so the block stays last in the message, after any
        // pre-plan content and untagged tool lines.
        if (isNew) {
            if (this.insertStreamFlowElement) {
                this.insertStreamFlowElement(contentDiv, block);
            } else {
                contentDiv.appendChild(block);
            }
        }
    }

    // One compact op row (icon + name + desc + duration + state). Shared
    // by the ops-list renderer and the live step stream.
    _tfOpRow(op) {
        const row = document.createElement('div');
        row.className = 'tf-op';
        row.dataset.state = op.state;
        const icon = document.createElement('span');
        icon.className = 'tf-op-icon';
        icon.innerHTML = this.toolIconSvg ? this.toolIconSvg(op.name) : '';
        const name = document.createElement('span');
        name.className = 'tf-op-name';
        name.textContent = this.formatToolName ? this.formatToolName(op.name) : op.name;
        const desc = document.createElement('span');
        desc.className = 'tf-op-desc';
        desc.textContent = op.desc || '';
        const dur = document.createElement('span');
        dur.className = 'tf-op-dur';
        dur.textContent = (op.state === 'running' && op.startedAt)
            ? this.formatToolDuration(Date.now() - op.startedAt)
            : (op.durationMs != null ? this.formatToolDuration(op.durationMs) : '');
        const st = document.createElement('span');
        st.innerHTML = this._tfOpStateIcon(op.state);
        row.append(icon, name, desc, dur, st);

        // Live ops keep their tool record: clicking expands the same
        // detail panel the classic timeline lines open (args, result,
        // diff, timings). The record's `line` anchor is this row so
        // setToolLineState/updateToolDiffBadge stay null-safe.
        if (op.rec) {
            row.classList.add('tf-op-clickable');
            row.title = 'Click for details';
            row.addEventListener('click', () => {
                const rec = op.rec;
                rec.line = row;
                const wasOpen = !!(rec.detail && rec.detail.isConnected);
                this.toggleToolDetail && this.toggleToolDetail(rec);
                rec._tfDetailOpen = !wasOpen && !!rec.detail;
            });
        }
        return row;
    }

    // Re-attach an open detail panel after its row was rebuilt. The detail
    // element survives renders detached (referenced by the tool record).
    _tfAttachOpDetail(row, op) {
        const rec = op.rec;
        if (rec && rec._tfDetailOpen && rec.detail) {
            row.classList.add('open');
            row.after(rec.detail);
        }
    }

    // Live step stream: op rows and narrative feed elements (thinking
    // blocks, content blocks) merged in chronological order. Feed
    // elements are re-parented, never rebuilt - their DOM state (open
    // thinking preview, streaming markdown) survives every refresh.
    _tfStepStream(block, key, ops, feedItems) {
        const stream = this._tfStreamFor(block, key);
        while (stream.firstChild) stream.removeChild(stream.firstChild);

        const shownOps = ops.length > TF_MAX_RENDERED_OPS ? ops.slice(-TF_MAX_RENDERED_OPS) : ops;
        if (ops.length > TF_MAX_RENDERED_OPS) {
            const note = document.createElement('div');
            note.className = 'tf-ops-note';
            note.textContent = `… ${ops.length - TF_MAX_RENDERED_OPS} earlier operations (showing last ${TF_MAX_RENDERED_OPS})`;
            stream.appendChild(note);
        }

        const items = [];
        for (const op of shownOps) items.push({ ts: op.startedAt || 0, op });
        for (const f of feedItems) items.push({ ts: f.ts || 0, feed: f.el });
        items.sort((a, b) => a.ts - b.ts);

        for (const it of items) {
            if (it.op) {
                const row = this._tfOpRow(it.op);
                stream.appendChild(row);
                this._tfAttachOpDetail(row, it.op);
            } else if (it.feed && !it.feed._tfDead) {
                stream.appendChild(it.feed);
            }
        }
        return stream;
    }

    _tfOpsElement(ops) {
        const wrap = document.createElement('div');
        wrap.className = 'tf-ops';
        const scroll = document.createElement('div');
        scroll.className = 'tf-ops-scroll';

        const total = ops.length;
        const shown = ops.slice(-TF_MAX_RENDERED_OPS);
        if (total > TF_MAX_RENDERED_OPS) {
            const note = document.createElement('div');
            note.className = 'tf-ops-note';
            note.textContent = `… ${total - TF_MAX_RENDERED_OPS} earlier operations (showing last ${TF_MAX_RENDERED_OPS})`;
            scroll.appendChild(note);
        }

        for (const op of shown) {
            const row = this._tfOpRow(op);
            scroll.appendChild(row);
            this._tfAttachOpDetail(row, op);
        }
        wrap.appendChild(scroll);

        // Auto-scroll to latest unless the user scrolled up manually.
        const jump = document.createElement('button');
        jump.className = 'tf-jump';
        jump.textContent = '↓ latest';
        jump.style.display = 'none';
        jump.addEventListener('click', () => {
            scroll.scrollTop = scroll.scrollHeight;
            jump.style.display = 'none';
        });
        wrap.appendChild(jump);

        scroll.addEventListener('scroll', () => {
            const atBottom = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 24;
            jump.style.display = atBottom ? 'none' : 'block';
        });
        requestAnimationFrame(() => { scroll.scrollTop = scroll.scrollHeight; });
        return wrap;
    }

    // ---- Reload path ----

    // Called at the end of renderMessages: fetch persisted plans and anchor
    // each block to the assistant message that declared it.
    async loadTaskflowPlans() {
        if (!this.currentConversationId) return;
        let plans;
        try {
            plans = await tauriClient.getTaskflowPlans(this.currentConversationId);
        } catch (e) {
            console.warn('[TASKFLOW] Failed to load plans:', e);
            return;
        }
        if (!plans || plans.length === 0) return;

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        // Index persisted tool calls once: id -> call, for op lookup.
        const allCalls = [];
        for (const m of this.messages) {
            for (const tc of (m.toolCalls || [])) allCalls.push(tc);
        }

        // Bare step ids (s1, s2…) are only unique within ONE plan: a
        // mid-generation 'set'/'replace' creates a new plan row reusing the
        // same ids, so an op counts for the plan declared closest BEFORE
        // its assistant message (message_id boundary). __other__ tags
        // already carry the plan row id and need no boundary.
        const bounds = plans.map((p, i) => ({
            lo: p.message_id != null ? p.message_id : -Infinity,
            hi: i + 1 < plans.length && plans[i + 1].message_id != null
                ? plans[i + 1].message_id
                : Infinity,
        }));
        const ownerOf = (tc) => {
            const mid = tc.message_id;
            if (mid == null) return 0; // legacy rows: keep first-plan behavior
            for (let i = bounds.length - 1; i >= 0; i--) {
                if (mid >= bounds[i].lo && mid < bounds[i].hi) return i;
            }
            for (let i = bounds.length - 1; i >= 0; i--) {
                if (mid >= bounds[i].lo) return i;
            }
            return 0;
        };
        // Resolve each step-tagged call's owning plan ONCE (step ids
        // collide across plans, so per-plan matching would duplicate ops).
        const stepOpOwner = new Map();
        for (const tc of allCalls) {
            if (!tc.taskflow_step || String(tc.taskflow_step).startsWith(TF_OTHER)) continue;
            if (this.isToolCallHidden && this.isToolCallHidden(tc.tool_name)) continue;
            stepOpOwner.set(tc, ownerOf(tc));
        }

        for (const [planIdx, plan] of plans.entries()) {
            if (!plan.steps || plan.steps.length === 0) continue;
            const stepIds = new Set(plan.steps.map(s => s.id));
            // "Other operations" tags are scoped to the plan row id; a bare
            // __other__ (unpersisted plan) attaches to the first plan only.
            const otherTag = plan.plan_id ? `${TF_OTHER}:${plan.plan_id}` : TF_OTHER;
            const isFirstPlan = planIdx === 0;
            const anchorIds = new Set(stepIds);
            anchorIds.add(otherTag);
            if (isFirstPlan) anchorIds.add(TF_OTHER);
            const opsByStep = new Map();
            const otherOps = [];
            for (const tc of allCalls) {
                // Plan-management and other hidden meta calls are not
                // operations - never let them into a step or Other ops.
                if (this.isToolCallHidden && this.isToolCallHidden(tc.tool_name)) continue;
                if (tc.taskflow_step === otherTag
                    || (isFirstPlan && tc.taskflow_step === TF_OTHER)) {
                    otherOps.push(this._tfPersistedOp(tc));
                    continue;
                }
                if (!tc.taskflow_step || !stepIds.has(tc.taskflow_step)) continue;
                if (stepOpOwner.get(tc) !== planIdx) continue;
                if (!opsByStep.has(tc.taskflow_step)) opsByStep.set(tc.taskflow_step, []);
                opsByStep.get(tc.taskflow_step).push(this._tfPersistedOp(tc));
            }
            for (const ops of opsByStep.values()) {
                ops.sort((a, b) => (a.startedAt || 0) - (b.startedAt || 0));
            }
            otherOps.sort((a, b) => (a.startedAt || 0) - (b.startedAt || 0));

            // Anchor: the first assistant message whose tool calls carry
            // one of this plan's steps (tagged calls render no tool line,
            // so messages are tagged with data-tf-steps at creation).
            // Fall back to the last assistant message.
            let contentDiv = null;
            for (const el of messagesContent.querySelectorAll('.message.assistant')) {
                const attr = el.dataset.tfSteps;
                if (attr && attr.split(',').some(s => anchorIds.has(s))) {
                    contentDiv = el.querySelector('.message-content');
                    break;
                }
            }
            if (!contentDiv) {
                const last = messagesContent.querySelector('.message.assistant:last-child');
                contentDiv = last && last.querySelector('.message-content');
            }
            if (contentDiv) {
                this._renderTaskflowBlock(contentDiv, plan, opsByStep, false, otherOps);
            }
        }
    }

    _tfPersistedOp(tc) {
        const created = tc.created_at ? new Date(tc.created_at) : null;
        const completed = tc.completed_at ? new Date(tc.completed_at) : null;
        return {
            id: tc.id,
            name: tc.tool_name,
            desc: tc.description || null,
            state: this._tfPersistedOpState(tc),
            durationMs: created && completed ? completed - created : null,
            startedAt: created ? created.getTime() : null,
        };
    }

    _tfPersistedOpState(tc) {
        const s = String(tc.state || '').replace(/"/g, '');
        if (s === 'Completed') return 'completed';
        if (s === 'Failed') return 'failed';
        if (s === 'Running') return 'running';
        return 'interrupted'; // Pending rows from dead generations
    }
}
