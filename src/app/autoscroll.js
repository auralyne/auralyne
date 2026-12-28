// AuralyneApp — Stream auto-scroll and spacer logic.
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
export class AutoscrollMethods {
    // ---- Stream auto-scroll (75% viewport target) ----

    ensureStreamMarker(contentDiv) {
        if (!contentDiv) return null;
        if (this.streamMarker && this.streamMarkerParent === contentDiv && this.streamMarker.isConnected) {
            return this.streamMarker;
        }
        const marker = document.createElement('div');
        marker.className = 'stream-marker';
        contentDiv.appendChild(marker);
        this.streamMarker = marker;
        this.streamMarkerParent = contentDiv;
        return marker;
    }

    pinStreamMarker(contentDiv) {
        if (this.streamMarker && this.streamMarkerParent === contentDiv) {
            contentDiv.appendChild(this.streamMarker);
        }
    }

    // Insert a generated block (content/tool group) into the message flow,
    // before the stream marker (= end of flow). The working indicator is
    // pinned at the end of the flow too, so blocks land above it and it
    // stays at the visible frontier.
    insertStreamFlowElement(contentDiv, el) {
        const marker = (this.streamMarker && this.streamMarkerParent === contentDiv)
            ? this.streamMarker
            : null;
        const anchor = marker && marker.previousElementSibling === this.workingIndicator
            ? this.workingIndicator
            : marker;
        if (anchor) {
            contentDiv.insertBefore(el, anchor);
        } else {
            contentDiv.appendChild(el);
        }
    }

    // Shrink the bottom spacer as generated content grows. It only needs to
    // cover the scroll range that natural content cannot provide: the
    // user-message anchor position and the 75% frontier line. The void below
    // the conversation therefore disappears progressively during generation.
    updateStreamSpacer(container, immediate = false) {
        const spacer = document.getElementById('bottom-spacer');
        if (!spacer) return;

        const viewportH = container.clientHeight;
        const cRect = container.getBoundingClientRect();
        const scrollTop = container.scrollTop;
        const spacerOld = spacer.offsetHeight;
        const contentH = container.scrollHeight - spacerOld;
        const naturalMax = contentH - viewportH;

        let requiredScrollTop = -Infinity;

        // Anchor constraint: keep the last user message reachable at the top.
        const msgEl = this.lastUserMessageElement;
        if (msgEl && msgEl.isConnected) {
            const msgDocTop = msgEl.getBoundingClientRect().top - cRect.top + scrollTop;
            requiredScrollTop = Math.max(requiredScrollTop, msgDocTop - 13);
        }

        // Frontier constraint: keep the 75% line reachable.
        let frontierBottom = null;
        const marker = this.streamMarker;
        if (marker && marker.isConnected) {
            frontierBottom = marker.getBoundingClientRect().bottom;
        }
        if (this.workingIndicator && !this.workingIndicator.classList.contains('hidden')) {
            const ib = this.workingIndicator.getBoundingClientRect().bottom;
            frontierBottom = frontierBottom === null ? ib : Math.max(frontierBottom, ib);
        }
        if (frontierBottom !== null) {
            const frontierDocBottom = frontierBottom - cRect.top + scrollTop;
            requiredScrollTop = Math.max(requiredScrollTop, frontierDocBottom - viewportH * this.streamScrollRatio);
        }

        // Never shrink below what the current view needs (avoids scrollTop
        // clamps). The 56px margin absorbs the working-indicator hide (~45px)
        // and small collapses so scrollHeight shrinking cannot clamp
        // scrollTop and produce phantom scroll events.
        const viewportFloor = scrollTop + viewportH + 56 - contentH;

        const needed = requiredScrollTop === -Infinity ? 0 : Math.max(0, requiredScrollTop - naturalMax);
        let target = Math.max(0, Math.ceil(Math.max(needed, viewportFloor)));
        // Hard cap: the spacer only exists to keep the user-message anchor
        // and the 75% frontier reachable — a few viewport heights at most.
        // Without a cap, repeated "back to bottom" visits ratchet the
        // +56px floor margin upward on every toggle, growing scrollHeight
        // without bound: the conversation ends in a giant empty void and
        // the scrollbar becomes effectively infinite.
        const maxSpacer = Math.max(1200, Math.round(viewportH * 3));
        if (target > maxSpacer) target = maxSpacer;
        // The viewport floor must respect the same cap: when the spacer is
        // already larger than maxSpacer (legacy void), floor ≈ spacerOld+56
        // would force next ABOVE the old height on every call — the exact
        // ratchet that created the void. Capping the floor lets the spacer
        // shrink back; scrollTop clamps once and the phantom space collapses.
        const floorCap = Math.min(viewportFloor, maxSpacer);
        // Lerp toward the target instead of jumping: the spacer shrinks/grows
        // smoothly as content streams in, avoiding visible height steps.
        // Never let the lerp cross the viewport floor or overshoot the target.
        // `immediate` snaps straight to the target - used when generation is
        // over and a tool toggle must restore the scroll room in one step.
        let next;
        if (immediate || Math.abs(target - spacerOld) < 1) {
            next = target;
        } else {
            const t = target > spacerOld ? 0.35 : 0.22;
            next = Math.round(spacerOld + (target - spacerOld) * t);
            if (target < spacerOld && next < target) next = target;       // don't overshoot downward
            if (target > spacerOld && next > target) next = target;       // don't overshoot upward
            if (next < floorCap) next = Math.ceil(floorCap);           // keep current view valid
        }

        // Intent-aware stabilizer (ported from unsloth's autoscroll): while
        // the stream follow is live, keep scrollHeight monotonic so transient
        // shrinks (thinking collapse, working-indicator hide, code-block
        // finalize) cannot clamp scrollTop into phantom upward scroll events.
        // Shrinks beyond 64px are real removals: accept them and release.
        if (this.isGenerating && this.streamScrollEnabled) {
            const prospective = contentH + next;
            const seen = Math.max(this._streamMaxScrollH || 0, container.scrollHeight);
            if (prospective < seen) {
                if (seen - prospective <= 64) {
                    next = Math.ceil(seen - contentH);
                } else {
                    this._streamMaxScrollH = prospective;
                }
            } else {
                this._streamMaxScrollH = prospective;
            }
        }

        if (next !== spacerOld) {
            spacer.style.height = next + 'px';
        }
    }

    // Suspend the generation auto-follow. Called on manual upward scroll
    // intent (wheel, keyboard, scrollbar drag) because scroll events are
    // delivered asynchronously and aggregated per frame - by the time they
    // fire, a programmatic correction may already have masked the decrease.
    suspendStreamScroll() {
        if (!this.isGenerating) return;
        this.streamScrollEnabled = false;
        this.autoScrollEnabled = false;
        this._streamUpRecovery = false;
    }

    // Pin the viewport to the bottom and re-arm the follow.
    scrollToBottom() {
        const container = document.getElementById('messages-container');
        if (!container) return;
        this._programmaticScrollTarget = container.scrollHeight - container.clientHeight;
        container.scrollTop = container.scrollHeight;
    }

    // Smooth substitute for native wheel scrolling on the chat margins:
    // each wheel tick retargets a rAF-driven ease-out scroll instead of
    // jumping scrollTop instantly, so the motion has intermediate steps.
    // Cancel an in-flight smooth-wheel animation. Native scrolling inside
    // the messages container must always win: a stale rAF loop otherwise
    // keeps dragging scrollTop back toward the old margin-wheel target
    // every frame — the "scroll snaps back to the same spot" bug.
    _cancelSmoothWheel() {
        if (this._wheelScrollRaf) {
            cancelAnimationFrame(this._wheelScrollRaf);
            this._wheelScrollRaf = null;
        }
        this._wheelScrollTarget = null;
    }

    _smoothWheelScroll(el, deltaPx) {
        // Clamp the target inside the scrollable range: an unclamped
        // target (fast flicks accumulate deltaPx past the bottom) makes
        // the ease-out loop chase a position scrollTop can never reach —
        // an infinite rAF that keeps writing scrollTop forever.
        const clampTarget = (t) => {
            const max = Math.max(0, el.scrollHeight - el.clientHeight);
            return Math.max(0, Math.min(t, max));
        };
        const base = this._wheelScrollRaf ? this._wheelScrollTarget : el.scrollTop;
        this._wheelScrollTarget = clampTarget(base + deltaPx);
        if (this._wheelScrollRaf) return;
        const step = () => {
            const cur = el.scrollTop;
            // Re-clamp every frame: scrollHeight can shrink mid-animation
            // (spacer updates, collapses) and strand the target again.
            this._wheelScrollTarget = clampTarget(this._wheelScrollTarget);
            const diff = this._wheelScrollTarget - cur;
            if (Math.abs(diff) < 0.5) {
                this._programmaticScrollTarget = this._wheelScrollTarget;
                el.scrollTop = this._wheelScrollTarget;
                this._wheelScrollTarget = null;
                this._wheelScrollRaf = null;
                return;
            }
            // Mark each write as programmatic so the scroll handler does
            // not mistake the animation for a user scroll (which would
            // both arm/disarm stream follow AND cancel the animation).
            const next = cur + diff * 0.4;
            this._programmaticScrollTarget = next;
            el.scrollTop = next;
            this._wheelScrollRaf = requestAnimationFrame(step);
        };
        this._wheelScrollRaf = requestAnimationFrame(step);
    }

    requestStreamScroll() {
        if (this._streamScrollRaf) return;
        this._streamScrollRaf = requestAnimationFrame(() => {
            this._streamScrollRaf = null;
            this.correctStreamScroll();
        });
    }

    correctStreamScroll() {
        if (!this.isGenerating) return;

        const container = document.getElementById('messages-container');
        if (!container) return;
        // The spacer must be re-planned on EVERY content resize during
        // generation, even when the user scrolled up and the follow-scroll
        // is suspended: tool details and category collapses change the
        // content height, and without a symmetric spacer update the scroll
        // room removed on expand is never restored on collapse.
        this.updateStreamSpacer(container);
        if (!this.streamScrollEnabled) return;
        const marker = this.streamMarker;
        if (!marker || !marker.isConnected) return;

        // Generation frontier: end of streamed content, or the working
        // indicator when it is visible (it sits below .message-content).
        const containerRect = container.getBoundingClientRect();
        let frontierBottom = marker.getBoundingClientRect().bottom;
        if (this.workingIndicator && !this.workingIndicator.classList.contains('hidden')) {
            frontierBottom = Math.max(frontierBottom, this.workingIndicator.getBoundingClientRect().bottom);
        }

        const targetY = containerRect.top + container.clientHeight * this.streamScrollRatio;
        const delta = frontierBottom - targetY;

        const maxScroll = container.scrollHeight - container.clientHeight;
        if (maxScroll <= 0) return;

        const current = container.scrollTop;
        let next = null;

        // Upward recovery latch: engaged ONLY by the scroll handler when the
        // view genuinely arrives at the bottom (resume case). It must NOT be
        // set here: spacer shrink passively reduces distanceToBottom while
        // scrollTop is static, which would falsely trigger an upward yank
        // right after the user-message anchor.
        if (delta > 2) {
            this._streamUpRecovery = false;
            // Frontier below the 75% line: follow it down progressively.
            next = current + delta * 0.4;
        } else if (delta < -2 && this._streamUpRecovery) {
            next = current + delta * 0.4;
            console.log('[SCROLL-DBG] upward correction', { delta: Math.round(delta), from: Math.round(current), to: Math.round(next), frontier: Math.round(frontierBottom), targetY: Math.round(targetY) });
        }
        if (next === null) return;

        next = Math.max(0, Math.min(next, maxScroll));
        if (Math.abs(next - current) > 0.5) {
            this._programmaticScrollTarget = next;
            container.scrollTop = next;
        }
    }

    endStreamScroll() {
        this.streamScrollEnabled = false;
        this._streamUpRecovery = false;
        this._streamMaxScrollH = 0;
        if (this._streamScrollRaf) {
            cancelAnimationFrame(this._streamScrollRaf);
            this._streamScrollRaf = null;
        }
    }

    // Single place that flips generation state: also toggles the
    // 'is-streaming' class on the scroll container so CSS can disable
    // height-animated collapses while the stream auto-scroll is live.
    setGenerating(value) {
        this.isGenerating = value;
        const mc = document.getElementById('messages-container');
        if (mc) mc.classList.toggle('is-streaming', !!value);
        if (value) {
            this._streamMaxScrollH = 0;
            // A new generation must never reuse the previous response's
            // stream block — its DOM node is still connected in the chat
            // history, so only an explicit lifecycle reset drops it.
            this._streamBlock = null;
            this._thinkingMsg = null;
        } else {
            // Generation over: flush the throttled stream renderer so no
            // trailing chunks are lost, then every thinking preview
            // animates closed and is removed — it cannot be reopened.
            this.flushPendingStreamRenders();
            document.querySelectorAll('.thinking-block').forEach(el => {
                this._closeThinkingBlock(el);
            });
            this._thinkingBlock = null;
        }
    }

    appendStreamingChunk(chunk, isThinking) {
        // Thinking content is not displayed: only the working indicator shows
        // the "Thinking..." status. Reasoning is still persisted by the backend.
        if (isThinking) return;

        // Count tokens (approximate: divide by 4 for characters to tokens ratio)
        if (chunk) {
            this.generationTokens += Math.ceil(chunk.length / 4);
        }

        // Find the last assistant message and append the chunk
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        // Fast path: reuse the block resolved by a previous chunk while it
        // is still the tail of its flow. The full resolution below runs
        // DOM-wide scans (querySelector('.message.assistant:last-child'),
        // children spread, querySelectorAll('.content-block')) — per token
        // that was O(n²) UI work on long responses.
        let contentDiv = null;
        let currentContent = null;
        const cached = this._streamBlock;
        if (
            cached &&
            !this._contentInterrupted &&
            cached.block.isConnected &&
            cached.flowParent.isConnected
        ) {
            let tail = cached.flowParent.lastElementChild;
            while (
                tail &&
                (tail === this.streamMarker ||
                    tail === this.workingIndicator ||
                    tail.classList.contains('stream-marker'))
            ) {
                tail = tail.previousElementSibling;
            }
            if (tail === cached.block) {
                contentDiv = cached.contentDiv;
                currentContent = cached.block;
                // Keep the plan feed timestamp fresh exactly like the slow
                // path does, so ops arriving mid-text sort correctly.
                if (cached.feedKey && this._tfFeedRegister) {
                    const item = this._tfFeedRegister(currentContent, cached.feedKey);
                    if (item) item.ts = Date.now();
                }
                // A thinking episode may have opened since the last chunk:
                // collapse it now (the scan only runs while a block is
                // actually open — _thinkingBlock is null otherwise).
                if (this._thinkingBlock) {
                    this._collapseThinkingBlocks(contentDiv);
                }
            }
        }

        if (!currentContent) {
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (lastMessage) {
            const cd = lastMessage.querySelector('.message-content');
            if (cd) {
                contentDiv = cd;
                // Visible content resumes: the thinking preview for this
                // phase collapses to its header.
                this._collapseThinkingBlocks(contentDiv);
                this.ensureStreamMarker(contentDiv);

                // Live plan: assistant text writes inside the active
                // step's stream, merged chronologically with the step's
                // ops. Without a live plan it stays in the message flow.
                const tfTarget = this._tfLiveFlowTarget ? this._tfLiveFlowTarget() : null;
                const flowParent = tfTarget ? tfTarget.parent : contentDiv;

                // Handle regular content
                // Create or reuse a content block for this segment.
                // The stream marker is always the last child of contentDiv, so
                // position checks must ignore it. Reuse the last .content-block
                // only when nothing comes after it - otherwise a new block
                // preserves chronological order. _contentInterrupted is set
                // when a tool call ran between two contents.
                const flowChildren = [...flowParent.children].filter(el => el !== this.streamMarker && el !== this.workingIndicator);
                const lastFlowEl = flowChildren.length > 0 ? flowChildren[flowChildren.length - 1] : null;
                const contentBlocks = flowParent.querySelectorAll('.content-block');
                const lastContentBlock = contentBlocks.length > 0 ? contentBlocks[contentBlocks.length - 1] : null;
                const canReuseContentBlock = lastContentBlock && lastFlowEl === lastContentBlock;
                const contentInterrupted = this._contentInterrupted;
                this._contentInterrupted = false;

                // Assistant text is streaming again: the tool phase is over,
                // so freeze every category "open time" counter in this message.
                if (contentInterrupted) {
                    this._freezeTimelineCategoryTimers(contentDiv);
                    contentDiv.querySelectorAll('.tool-timeline').forEach(tl => this._collapseToolCategories(tl));
                    // Close the tool phase: a later tool call must open a NEW
                    // timeline below this content block, not reuse the group
                    // sitting above the text (chronological order).
                    if (this.currentToolGroup && contentDiv.contains(this.currentToolGroup)) {
                        this.currentToolGroup = null;
                    }
                    this._toolGroupOpen = false;
                }

                if (canReuseContentBlock && !contentInterrupted) {
                    currentContent = lastContentBlock;
                } else {
                    currentContent = document.createElement('div');
                    currentContent.className = 'content-block final-content';
                    this.insertStreamFlowElement(flowParent, currentContent);
                }

                // Track the block in the plan's narrative feed: its
                // timestamp follows the latest chunk so ops that arrived
                // mid-text sort before it on the next plan refresh.
                if (tfTarget && this._tfFeedRegister) {
                    const item = this._tfFeedRegister(currentContent, tfTarget.key);
                    if (item) item.ts = Date.now();
                }

                // Cache the resolution: subsequent chunks take the O(1)
                // fast path above instead of re-scanning the DOM.
                this._streamBlock = {
                    block: currentContent,
                    contentDiv,
                    flowParent,
                    feedKey: tfTarget ? tfTarget.key : null,
                };
            }
        }
        }

        if (currentContent) {
            // Accumulate chunks and re-render on a ~60ms cadence instead
            // of per token: strip+renderMarkdown+innerHTML over the whole
            // accumulated text was O(n²) across a long response and
            // saturated the UI thread at high token rates.
            if (!currentContent._streamPending) currentContent._streamPending = [];
            currentContent._streamPending.push(chunk);
            this._scheduleStreamRender(currentContent);
        }
    }

    _scheduleStreamRender(el) {
        if (el._streamFlushTimer) return;
        el._streamFlushTimer = setTimeout(() => {
            el._streamFlushTimer = null;
            this._flushStreamRender(el);
        }, 60);
    }

    _flushStreamRender(currentContent) {
        const pending = currentContent._streamPending;
        if (!pending || pending.length === 0) return;
        const chunk = pending.join('');
        currentContent._streamPending = [];

        // Keep "Copy as Markdown" in sync with what was actually streamed.
        const ownerMessage = currentContent.closest('.message.assistant');
        if (ownerMessage) {
            ownerMessage.dataset.streamedMd = (ownerMessage.dataset.streamedMd || '') + chunk;
        }

        // Render regardless of container lookup: a taskflow stream target
        // can live outside .message-content, and skipping the render here
        // would silently drop the buffered chunks.
        const rawText = (currentContent.dataset.rawText || '') + chunk;
        currentContent.dataset.rawText = rawText;
        const { visible, inThink } = this._stripThinkMarkup(rawText);
        currentContent.innerHTML = renderMarkdown(visible);
        if (inThink) {
            this.showWorkingIndicator('thinking');
        }

        // Wrap code blocks with the header (language + copy). Syntax
        // highlighting also runs here, throttled + cached per code text
        // (highlightStreamingBlocks) so colors appear while the model is
        // still writing instead of only at generation end. The final
        // full pass still runs in showGenerationStats.
        this.enhanceCodeBlocks(currentContent, false);
        this.highlightStreamingBlocks(currentContent);
        fitTables(currentContent);

        // Update custom scrollbar during streaming
        if (this.updateCustomScrollbar) {
            this.updateCustomScrollbar();
        }

        // Progressive auto-scroll: keep the generation frontier
        // near 75% of the visible height (never fights manual scroll).
        const contentDiv = currentContent.closest('.message-content');
        if (contentDiv) {
            this.pinStreamMarker(contentDiv);
            this.requestStreamScroll();
        }
    }

    // Generation ended: render any chunks still sitting in the 60ms
    // buffer so the final visible text is complete before the bubble is
    // finalized/reloaded.
    flushPendingStreamRenders() {
        document.querySelectorAll('.content-block').forEach(el => {
            if (el._streamFlushTimer) {
                clearTimeout(el._streamFlushTimer);
                el._streamFlushTimer = null;
            }
            this._flushStreamRender(el);
        });
    }

}
