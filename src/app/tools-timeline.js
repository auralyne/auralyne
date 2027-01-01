// AuralyneApp — Tool timeline: categories, lines, diffs, details.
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
export class ToolTimelineMethods {
    // ---- Tool timeline (grouped tool calls) ----

    resetToolTimeline() {
        if (this.currentToolGroup) {
            this._freezeTimelineCategoryTimers(this.currentToolGroup);
            this._collapseToolCategories(this.currentToolGroup);
        }
        this._stopToolDurationTicker();
        this.activeToolCalls.clear();
        this.currentToolGroup = null;
        this._toolGroupOpen = false;
        this._thinkingBlock = null;
        this._taskflowLivePlan = null;
        this._tfLiveBlockEl = null;
        // Feed elements stay inside their (now ended) plan blocks as the
        // work record; only the live registry is reset.
        this._tfFeedItems = [];
        if (this._mediaGenCards) {
            for (const entry of this._mediaGenCards.values()) {
                if (entry.card && entry.card.isConnected) entry.card.remove();
            }
            this._mediaGenCards.clear();
        }
    }

    // Fold every open category section when a tool phase ends — the last
    // category has no successor to trigger the usual auto-collapse, so
    // without this it would stay expanded forever (e.g. Web calls).
    // Sections where the user expanded a tool line stay open.
    _collapseToolCategories(root) {
        if (!root || !root.querySelectorAll) return;
        root.querySelectorAll('.tool-category').forEach(cat => {
            if (cat.classList.contains('collapsed')) return;
            if (cat.querySelector('.tool-line.open')) return;
            cat.classList.add('collapsed');
        });
        this._refreshScrollLayoutAfterToggle();
    }

    // Live: a tool_call_detected event arrived. Append a compact line to the
    // current phase group (created on first call, closed when thinking/content
    // resumes via appendStreamingChunk).
    addLiveToolCall(toolCall) {
        if (!toolCall || !toolCall.id) return;
        if (this.isToolCallHidden(toolCall.tool_name)) return;
        if (this.activeToolCalls.has(toolCall.id)) return; // dedupe

        const messagesContent = document.getElementById('messages-content');
        // Dedupe against tool lines already rendered from the DB on reload:
        // replaying a buffered tool_call_detected must not duplicate them.
        const existingLine = messagesContent?.querySelector(`.tool-line[data-tool-id="${toolCall.id}"]`);
        if (existingLine) {
            const rec = existingLine._toolRecord || {
                id: toolCall.id, name: toolCall.tool_name || '', args: toolCall.arguments || null,
                state: 'running', result: null, error: null, durationMs: null,
                startedAt: Date.now(), createdAt: toolCall.created_at || null, completedAt: null,
                description: toolCall.description || null,
                category: this.toolCategoryFor(toolCall.tool_name), line: existingLine, detail: null,
            };
            rec.taskflowStep = toolCall.taskflow_step || rec.taskflowStep || null;
            if (rec.taskflowStep) {
                // Tagged call: it must live ONLY inside the TaskFlow block.
                // A classic line may already exist for it (replayed event
                // after reload, late tag) - detach it so nothing leaks
                // into the timeline, then let the plan ops render it.
                if (rec.state === 'interrupted') {
                    rec.state = 'running';
                    rec.completedAt = null;
                    rec.startedAt = Date.now();
                }
                const lineRoot = existingLine.closest('.message-content');
                if (rec.detail && rec.detail.isConnected) rec.detail.remove();
                if (existingLine.isConnected) existingLine.remove();
                rec.line = null;
                rec.detail = null;
                this.activeToolCalls.set(toolCall.id, rec);
                this._tfRemoveEmptyToolContainers && this._tfRemoveEmptyToolContainers(
                    lineRoot || document.getElementById('messages-content')
                );
                this.refreshTaskflowOps && this.refreshTaskflowOps();
                return;
            }
            rec.line = existingLine;
            // A tool persisted as Pending/Running reloads as 'interrupted',
            // but the generation may still be live and its completion event
            // will arrive later - revive it so that event can resolve it.
            if (rec.state === 'interrupted') {
                rec.state = 'running';
                rec.completedAt = null;
                rec.startedAt = Date.now();
                this.setToolLineState(rec, 'running');
            }
            this.activeToolCalls.set(toolCall.id, rec);
            return;
        }

        const lastMessage = messagesContent?.querySelector('.message.assistant:last-child');
        const contentDiv = lastMessage?.querySelector('.message-content');
        if (!contentDiv) return;
        this._collapseThinkingBlocks(contentDiv);

        const groupEl = this.ensureToolGroup(contentDiv);
        if (!groupEl) return;

        const record = {
            id: toolCall.id,
            name: toolCall.tool_name || '',
            args: toolCall.arguments || null,
            state: 'running',
            result: null,
            error: null,
            durationMs: null,
            startedAt: Date.now(),
            createdAt: toolCall.created_at || null,
            completedAt: null,
            description: toolCall.description || null,
            category: this.toolCategoryFor(toolCall.tool_name),
            line: null,
            detail: null,
            taskflowStep: toolCall.taskflow_step || null,
        };
        // Safety net: while a plan is live, every non-hidden call belongs
        // inside it. A missed backend tag lands in "Other operations"
        // instead of leaking a classic timeline line into the chat.
        const livePlan = this._tfLivePlan && this._tfLivePlan();
        if (!record.taskflowStep && livePlan && !livePlan.ended) {
            record.taskflowStep = livePlan._tfOtherTag || '__other__';
        }
        // TaskFlow: calls assigned to a plan step render as compact ops
        // inside the plan block - no classic timeline line is created.
        if (record.taskflowStep) {
            this.activeToolCalls.set(toolCall.id, record);
            this.refreshTaskflowOps && this.refreshTaskflowOps();
            this.requestStreamScroll && this.requestStreamScroll();
            return;
        }
        const line = this.createToolLineElement(record);
        record.line = line;
        const catEl = this.ensureToolCategory(groupEl, record.category, true);
        catEl.querySelector('.tool-category-body').appendChild(line);
        line.addEventListener('click', () => this.toggleToolDetail(record));

        this.activeToolCalls.set(toolCall.id, record);
        // Media generation gets an in-chat canvas card (logo + stage +
        // progress) driven by media_job_update events — it replaces the
        // composer job widget for tool-initiated jobs.
        this.createMediaGenCard && this.createMediaGenCard(record);
        this.refreshToolGroupMeta(groupEl);
        this._startToolDurationTicker();
        this.requestStreamScroll();
        this.refreshTaskflowOps && this.refreshTaskflowOps();
    }

    // ---- Category "open time" counters ----
    // Each .tool-category measures the wall-clock time it stayed open during
    // the tool phase - NOT the sum of tool durations. The counter ticks every
    // second via _toolDurationTicker and stops when the section auto-collapses
    // (work moved to another category), when assistant text resumes, or when
    // the generation ends.

    _categoryElapsedMs(catEl) {
        let ms = catEl._catAccum || 0;
        if (!catEl._catFrozen && catEl._catStart) ms += Date.now() - catEl._catStart;
        return ms;
    }

    _pauseCategoryTimer(catEl) {
        if (catEl._catFrozen || !catEl._catStart) return;
        catEl._catAccum = (catEl._catAccum || 0) + (Date.now() - catEl._catStart);
        catEl._catStart = null;
    }

    _resumeCategoryTimer(catEl) {
        if (catEl._catFrozen || catEl._catStart) return;
        catEl._catStart = Date.now();
        this._startToolDurationTicker();
    }

    _freezeCategoryTimer(catEl) {
        this._pauseCategoryTimer(catEl);
        catEl._catFrozen = true;
    }

    _freezeTimelineCategoryTimers(root) {
        if (!root || !root.querySelectorAll) return;
        root.querySelectorAll('.tool-category').forEach(c => this._freezeCategoryTimer(c));
    }

    _hasLiveCategoryTimers() {
        return [...document.querySelectorAll('.tool-category')]
            .some(c => !c._catFrozen && c._catStart);
    }

    // Live duration ticker: updates "running" lines once per second so the
    // displayed duration grows in real time until the final value arrives.
    // It also refreshes category metas so open-time counters tick live.
    _startToolDurationTicker() {
        if (this._toolDurationTicker) return;
        this._toolDurationTicker = setInterval(() => {
            let anyRunning = false;
            for (const rec of this.activeToolCalls.values()) {
                if (rec.state === 'running' && rec.line) {
                    anyRunning = true;
                    rec.durationMs = Date.now() - rec.startedAt;
                    const d = rec.line.querySelector('.tool-line-duration');
                    if (d) d.textContent = this.formatToolDuration(rec.durationMs);
                }
            }
            if (anyRunning || this._hasLiveCategoryTimers()) {
                document.querySelectorAll('.tool-timeline').forEach(g => this.refreshToolGroupMeta(g));
            } else {
                this._stopToolDurationTicker();
            }
        }, 1000);
    }

    _stopToolDurationTicker() {
        if (this._toolDurationTicker) {
            clearInterval(this._toolDurationTicker);
            this._toolDurationTicker = null;
        }
    }

    // Live: tool_call_completed {id, result, tool_name?, duration_ms?, is_error?}
    completeLiveToolCall(update) {
        const record = this.activeToolCalls.get(update?.id);
        if (!record || record.state !== 'running') return;

        record.result = typeof update.result === 'string' ? update.result : JSON.stringify(update.result);
        record.diff = update.diff || null;
        record.completedAt = Date.now();
        const isError = update.is_error === true || this.isErrorToolResult(record.result);
        this.setToolLineState(record, isError ? 'failed' : 'completed', {
            durationMs: typeof update.duration_ms === 'number' ? update.duration_ms : (record.completedAt - record.startedAt),
            result: record.result,
        });
        this.updateToolDiffBadge(record);
        // Media results (generate_image/video) surface as an inline card
        // in the message flow, not only inside the tool detail. The
        // result card is inserted FIRST: when a live gen canvas exists
        // for this call it is swapped in place (no flicker), then the
        // canvas bookkeeping entry is cleaned up.
        this.insertLiveMediaResultCard && this.insertLiveMediaResultCard(record);
        this._removeMediaGenCard && this._removeMediaGenCard(record.id);
        this.refreshTaskflowOps && this.refreshTaskflowOps();
    }

    // Live: tool_call_failed - payload may be {id, error} or a tuple [name, error]
    failLiveToolCall(update) {
        let record = null;
        let errorText = null;
        if (update && typeof update === 'object' && !Array.isArray(update)) {
            record = this.activeToolCalls.get(update.id);
            errorText = update.error || update.result || null;
        } else if (Array.isArray(update)) {
            // Legacy tuple payload: [tool_name, error] - skip hidden tools so
            // they cannot resolve an unrelated running line.
            if (this.isToolCallHidden(update[0])) return;
            for (const r of this.activeToolCalls.values()) {
                if (r.state === 'running') record = r;
            }
            errorText = update[1] || null;
        }
        if (!record) return;
        record.error = errorText;
        record.completedAt = Date.now();
        this._removeMediaGenCard && this._removeMediaGenCard(record.id);
        this.setToolLineState(record, 'failed', {
            durationMs: record.completedAt - record.startedAt,
            error: errorText,
        });
        this.refreshTaskflowOps && this.refreshTaskflowOps();
    }

    // Called when generation stops or ends: any line still "running" is
    // marked interrupted (cancelled calls are not errors).
    finalizeToolTimeline(state = 'interrupted') {
        for (const record of this.activeToolCalls.values()) {
            if (record.state === 'running') {
                record.completedAt = record.completedAt || Date.now();
                this.setToolLineState(record, state, {
                    durationMs: record.completedAt - record.startedAt,
                });
            }
            this._removeMediaGenCard && this._removeMediaGenCard(record.id);
            const tl = record.line && record.line.closest('.tool-timeline');
            if (tl) this._freezeTimelineCategoryTimers(tl);
        }
        this._stopToolDurationTicker();
        // Generation is over: fold the still-open category sections (the
        // last one has no successor to auto-collapse it otherwise).
        if (this.currentToolGroup) this._collapseToolCategories(this.currentToolGroup);
    }

    isErrorToolResult(result) {
        if (typeof result !== 'string') return false;
        return result.startsWith('Error')
            || result.startsWith('Tool execution error')
            || result.startsWith('Unknown tool');
    }

    ensureToolGroup(contentDiv) {
        // One timeline group per tool PHASE: consecutive tool calls share a
        // group, but once assistant text resumes the group is closed and the
        // next phase opens a new timeline after the new content block.
        if (this.currentToolGroup && this.currentToolGroup.isConnected
            && contentDiv.contains(this.currentToolGroup)) {
            return this.currentToolGroup;
        }
        const groupEl = this.createToolTimelineElement();
        this.insertStreamFlowElement(contentDiv, groupEl);
        this.currentToolGroup = groupEl;
        this._toolGroupOpen = true;
        return groupEl;
    }

    // Tool categories: fixed canonical set, ordered by first occurrence so the
    // sections follow the real work sequence.
    static TOOL_CATEGORIES = {
        docs:     { label: 'Documentation', icon: '<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/>' },
        web:      { label: 'Web',          icon: '<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>' },
        edit:     { label: 'Edit',         icon: '<path d="M17 3a2.83 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/>' },
        command:  { label: 'Command',      icon: '<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>' },
        other:    { label: 'Other',        icon: '<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>' },
    };

    // Read-only / informational tools whose calls are NOT rendered in the
    // tool timeline. ask_user still shows its interactive question card via
    // the dedicated ask_user_request event - only the tool line is hidden.
    static HIDDEN_TOOL_NAMES = new Set([
        'get_system_info',
        'about_auralyne',
        'read_paste',
        'get_paste_info',
        'search_paste',
        'list_project_chats',
        'search_project_chats',
        'get_project_chat_summary',
        'read_project_chat',
        'get_project_memory',
        'search_project_knowledge',
        'read_workspace_file',
        // TaskFlow plan management is meta-work: it renders inside the
        // TaskFlow block itself, never as a timeline line.
        'task_plan',
    ]);

    isToolCallHidden(name) {
        return ToolTimelineMethods.HIDDEN_TOOL_NAMES.has(String(name || ''));
    }

    visibleToolCalls(toolCalls) {
        return (toolCalls || []).filter(tc => !this.isToolCallHidden(tc && tc.tool_name));
    }

    toolCategoryFor(name) {
        const n = String(name || '');
        if (/internet_search|duckduckgo|open_webpage|read_webpage|inspect_website|webpage/.test(n)) return 'web';
        if (/write_file|edit_file|apply_patch|create_directory/.test(n)) return 'edit';
        if (/run_command|run_project_check/.test(n)) return 'command';
        if (/list_files|read_file|search_in_files|search_text|find_references|get_project|project_info|project_dependencies/.test(n)) return 'docs';
        return 'other';
    }

    categoryIconSvg(key) {
        const cat = ToolTimelineMethods.TOOL_CATEGORIES[key] || ToolTimelineMethods.TOOL_CATEGORIES.other;
        return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${cat.icon}</svg>`;
    }

    // The timeline is a plain container: category sections are appended in
    // order of first occurrence (chronological phases of work).
    createToolTimelineElement() {
        const timeline = document.createElement('div');
        timeline.className = 'tool-timeline';
        return timeline;
    }

    ensureToolCategory(groupEl, categoryKey, autoCollapse = false) {
        // Sections are contiguous runs: the previous section is reused ONLY
        // when the same category is used consecutively. Coming back to a
        // category after another one (docs -> web -> docs) starts a NEW
        // section so chronological work phases stay visible.
        // The last section is tracked on the group element itself so it also
        // works while the timeline is detached from the DOM (reload path).
        const last = groupEl._lastCategoryEl;
        if (last && last.dataset.category === categoryKey) {
            return last;
        }

        const catEl = document.createElement('div');
        catEl.className = 'tool-category';
        catEl.dataset.category = categoryKey;

        const header = document.createElement('div');
        header.className = 'tool-category-header';

        const icon = document.createElement('span');
        icon.className = 'tool-category-icon';
        icon.innerHTML = this.categoryIconSvg(categoryKey);

        const label = document.createElement('span');
        label.className = 'tool-category-label';
        label.textContent = (ToolTimelineMethods.TOOL_CATEGORIES[categoryKey] || ToolTimelineMethods.TOOL_CATEGORIES.other).label;

        const meta = document.createElement('span');
        meta.className = 'tool-category-meta';

        const status = document.createElement('span');
        status.className = 'tool-category-status';

        const toggle = document.createElement('span');
        toggle.className = 'tool-category-toggle';
        toggle.textContent = '⌄';

        header.appendChild(icon);
        header.appendChild(label);
        header.appendChild(meta);
        header.appendChild(status);
        header.appendChild(toggle);

        const body = document.createElement('div');
        body.className = 'tool-category-body';

        catEl.appendChild(header);
        catEl.appendChild(body);

        // "Open time" counter: wall-clock seconds the section stays open
        // during the tool phase (includes gaps while the model prepares the
        // next call). Frozen for good on auto-collapse / text resume / end of
        // generation; a manual collapse only pauses it until re-opened.
        catEl._catAccum = 0;
        catEl._catStart = Date.now();
        catEl._catFrozen = false;

        header.addEventListener('click', () => {
            const collapsing = !catEl.classList.contains('collapsed');
            catEl.classList.toggle('collapsed');
            if (collapsing) {
                this._pauseCategoryTimer(catEl);
            } else {
                this._resumeCategoryTimer(catEl);
            }
            this._refreshScrollLayoutAfterToggle();
        });

        if (autoCollapse) {
            // Shutter effect: when work moves to a new category, fold the
            // previous sections away - unless the user expanded a tool line
            // to read a result, in which case leave that section open.
            groupEl.querySelectorAll('.tool-category').forEach(prev => {
                if (prev === catEl) return;
                if (prev.querySelector('.tool-line.open')) return;
                prev.classList.add('collapsed');
                this._freezeCategoryTimer(prev);
            });
            this._refreshScrollLayoutAfterToggle();
        }

        groupEl.appendChild(catEl);
        groupEl._lastCategoryEl = catEl;
        return catEl;
    }

    createToolLineElement(record) {
        const line = document.createElement('div');
        line.className = 'tool-line';
        line.dataset.state = 'running';
        line.dataset.toolId = record.id;

        const icon = document.createElement('span');
        icon.className = 'tool-line-icon';
        icon.innerHTML = this.toolIconSvg(record.name);

        const name = document.createElement('span');
        name.className = 'tool-line-name';
        name.textContent = this.formatToolName(record.name);

        const target = document.createElement('span');
        target.className = 'tool-line-target';
        target.textContent = this.summarizeToolTarget(record.name, record.args);
        target.title = target.textContent;

        const diffBadge = document.createElement('span');
        diffBadge.className = 'tool-line-diff';

        const duration = document.createElement('span');
        duration.className = 'tool-line-duration';

        const status = document.createElement('span');
        status.className = 'tool-line-status running';
        status.innerHTML = this.toolStatusIconSvg('running');

        const chevron = document.createElement('span');
        chevron.className = 'tool-line-chevron';
        chevron.textContent = '›';

        line.appendChild(icon);
        line.appendChild(name);
        line.appendChild(target);
        line.appendChild(diffBadge);
        line.appendChild(duration);
        line.appendChild(status);
        line.appendChild(chevron);

        this.updateToolDiffBadge(record);
        return line;
    }

    // Parse the compact diff JSON stored on file-modifying tool calls:
    // {"added":N,"removed":M,"truncated":bool,"lines":[{"t":"+"|"-"|" ","x":"..."}]}.
    parseToolDiff(diff) {
        if (!diff || typeof diff !== 'string') return null;
        try {
            const d = JSON.parse(diff);
            if (d && typeof d === 'object' && Array.isArray(d.lines)) return d;
        } catch { /* not JSON */ }
        return null;
    }

    // Fill the +N/-N badge on a tool line once a diff payload is known.
    updateToolDiffBadge(record) {
        const el = record.line?.querySelector('.tool-line-diff');
        if (!el) return;
        el.textContent = '';
        const d = this.parseToolDiff(record.diff);
        if (!d) return;
        // Always show the full "+N -N" totals on the collapsed line so the
        // change size is visible without opening the detail panel.
        const sAdd = document.createElement('span');
        sAdd.className = 'diff-add';
        sAdd.textContent = `+${d.added || 0}`;
        el.appendChild(sAdd);
        const sDel = document.createElement('span');
        sDel.className = 'diff-del';
        sDel.textContent = `-${d.removed || 0}`;
        el.appendChild(sDel);
    }

    toolIconSvg(name) {
        const svg = (inner) => `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${inner}</svg>`;
        const n = String(name || '');
        if (/search|find_references/.test(n)) {
            return svg('<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>');
        }
        if (/internet_search|open_webpage|read_webpage|inspect_website|webpage/.test(n)) {
            return svg('<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>');
        }
        if (/run_command|run_project_check/.test(n)) {
            return svg('<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>');
        }
        if (/write_file|edit_file|apply_patch/.test(n)) {
            return svg('<path d="M17 3a2.83 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/>');
        }
        if (/read_file|get_project|project_info/.test(n)) {
            return svg('<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/>');
        }
        if (/create_directory/.test(n)) {
            return svg('<path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/><line x1="12" y1="11" x2="12" y2="17"/><line x1="9" y1="14" x2="15" y2="14"/>');
        }
        if (/list_files/.test(n)) {
            return svg('<line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/>');
        }
        return svg('<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>');
    }

    toolStatusIconSvg(state) {
        const svg = (inner) => `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">${inner}</svg>`;
        switch (state) {
            case 'completed':
                return svg('<polyline points="20 6 9 17 4 12"/>');
            case 'failed':
                return svg('<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/>');
            case 'interrupted':
            case 'cancelled':
                return svg('<line x1="5" y1="12" x2="19" y2="12"/>');
            case 'running':
            default:
                return svg('<path d="M21 12a9 9 0 1 1-6.219-8.56"/>');
        }
    }

    summarizeToolTarget(name, args) {
        if (!args || typeof args !== 'object') return '';
        const pick = (...keys) => {
            for (const k of keys) {
                const v = args[k];
                if (typeof v === 'string' && v.trim()) return v.trim();
            }
            return null;
        };
        let target = pick('relative_path', 'file_path', 'query', 'command', 'path_filter', 'symbol', 'section', 'name', 'url');
        if (!target && Array.isArray(args.urls) && args.urls.length > 0) {
            try {
                target = new URL(args.urls[0]).hostname || args.urls[0];
            } catch {
                target = String(args.urls[0]);
            }
        }
        if (!target && args.project) target = `project: ${args.project}`;
        if (!target) {
            const firstStr = Object.values(args).find(v => typeof v === 'string' && v.trim());
            target = firstStr ? firstStr.trim() : '';
        }
        if (target.length > 90) target = target.slice(0, 87) + '…';
        return target;
    }

    formatToolDuration(ms) {
        if (ms === null || ms === undefined || isNaN(ms)) return '';
        if (ms < 1000) return '1s';
        const s = ms / 1000;
        if (s < 10) return s.toFixed(1).replace('.', ',') + ' s';
        return Math.round(s) + ' s';
    }

    setToolLineState(record, state, opts = {}) {
        record.state = state;
        if (opts.result !== undefined) record.result = opts.result;
        if (opts.error !== undefined) record.error = opts.error;
        if (opts.durationMs !== undefined) record.durationMs = opts.durationMs;

        const line = record.line;
        if (!line) return;
        line.dataset.state = state;

        const status = line.querySelector('.tool-line-status');
        if (status) {
            status.className = `tool-line-status ${state}`;
            status.innerHTML = this.toolStatusIconSvg(state);
        }
        const duration = line.querySelector('.tool-line-duration');
        if (duration) {
            duration.textContent = this.formatToolDuration(record.durationMs);
        }

        const groupEl = line.closest('.tool-timeline');
        if (groupEl) this.refreshToolGroupMeta(groupEl);
    }

    // Recompute count/duration/status for every category section of a timeline.
    refreshToolGroupMeta(groupEl) {
        groupEl.querySelectorAll('.tool-category').forEach(catEl => {
            const lines = [...catEl.querySelectorAll('.tool-line')];
            if (lines.length === 0) return;

            const meta = catEl.querySelector('.tool-category-meta');
            const status = catEl.querySelector('.tool-category-status');
            if (!meta || !status) return;

            const count = lines.length;
            const elapsedMs = this._categoryElapsedMs(catEl);

            meta.textContent = `${count} ${count > 1 ? 'calls' : 'call'} · ${this.formatToolDuration(elapsedMs)}`;

            // Aggregate status: running > failed > cancelled/interrupted > completed
            const states = lines.map(l => l.dataset.state || 'completed');
            let agg = 'completed';
            if (states.includes('running')) agg = 'running';
            else if (states.includes('failed')) agg = 'failed';
            else if (states.includes('cancelled') || states.includes('interrupted')) agg = 'interrupted';

            status.className = `tool-category-status tool-line-status ${agg}`;
            status.innerHTML = this.toolStatusIconSvg(agg === 'interrupted' ? 'interrupted' : agg);
        });
    }

    findToolRecordByLine(line) {
        for (const rec of this.activeToolCalls.values()) {
            if (rec.line === line) return rec;
        }
        if (line._toolRecord) return line._toolRecord;
        return null;
    }

    // Tool detail / category toggles change the content height outside the
    // streaming path: re-plan the bottom spacer (restoring the scroll room
    // an expand took away) and refresh the custom scrollbar once the DOM
    // and the 0.22s height transition have settled.
    _refreshScrollLayoutAfterToggle() {
        const run = (immediate) => {
            const container = document.getElementById('messages-container');
            if (container) this.updateStreamSpacer(container, immediate);
            if (this.updateCustomScrollbar) this.updateCustomScrollbar();
        };
        requestAnimationFrame(() => run(!this.isGenerating));
        // Second pass after the 0.22s height transition settles: snap the
        // spacer to its exact target even mid-generation. The lerp alone
        // needs many resize ticks to converge, and during tool-execution
        // pauses none arrive - leaving scrollHeight too small clamps
        // scrollTop upward and the user gets stuck at the top.
        setTimeout(() => {
            run(true);
            this.requestStreamScroll();
        }, 260);
    }

}
