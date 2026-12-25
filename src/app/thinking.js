// AuralyneApp — Live thinking preview.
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
export class ThinkingMethods {
    // ---- Live thinking preview ----
    // The backend streams reasoning as "EPISODE_<id>:<chunk>" on the
    // thinking_chunk event. Each episode is one reasoning phase; the
    // preview shows only the TAIL (~10 lines) of the current episode,
    // pinned to the bottom like an autoscroll — old lines slide out of
    // view and the box itself cannot be scrolled.

    _parseThinkingPayload(payload) {
        const s = payload == null ? '' : String(payload);
        const m = s.match(/^EPISODE_(\d+):([\s\S]*)$/);
        return m ? { episode: m[1], text: m[2] } : { episode: '0', text: s };
    }

    appendThinkingChunk(payload) {
        if (!this.isGenerating) return;
        const { episode, text } = this._parseThinkingPayload(payload);
        if (!text) {
            this.showWorkingIndicator('thinking');
            return;
        }

        // Cache the target message/contentDiv: the querySelector scans
        // ran per thinking token and were O(DOM) each. Invalidated in
        // setGenerating(true) — a new response always gets a fresh bubble.
        let contentDiv = null;
        const tmsg = this._thinkingMsg;
        if (tmsg && tmsg.message.isConnected && tmsg.contentDiv.isConnected) {
            contentDiv = tmsg.contentDiv;
        } else {
            const messagesContent = document.getElementById('messages-content');
            if (!messagesContent) return;
            let lastMessage = messagesContent.querySelector('.message.assistant:last-child');
            if (!lastMessage) {
                this.addMessageToUI('assistant', '');
                lastMessage = messagesContent.querySelector('.message.assistant:last-child');
                if (!lastMessage) return;
            }
            const cd = lastMessage.querySelector('.message-content');
            if (!cd) return;
            contentDiv = cd;
            this._thinkingMsg = { message: lastMessage, contentDiv: cd };
        }
        this.ensureStreamMarker(contentDiv);
        // The working indicator must exist BEFORE the thinking block is
        // inserted: both anchor to the stream marker, so the indicator
        // (logo + "Thinking…") lands above and the reasoning writes
        // below it.
        this.showWorkingIndicator('thinking');

        // Live plan: thinking writes inside the active step's stream so
        // it stays chronological with that step's ops. Otherwise it
        // renders in the normal message flow.
        const tfTarget = this._tfLiveFlowTarget ? this._tfLiveFlowTarget() : null;
        const flowParent = tfTarget ? tfTarget.parent : contentDiv;
        // A new episode (or a step change that moved the stream) closes
        // previews anywhere in the message - they are never shown twice.
        if (tfTarget && this._thinkingBlock
            && (this._thinkingBlock.episode !== episode
                || this._thinkingBlock.el.parentNode !== flowParent)) {
            this._collapseThinkingBlocks(contentDiv);
        }
        const blk = this._ensureThinkingBlock(flowParent, episode);
        if (tfTarget && this._tfFeedRegister) {
            const item = this._tfFeedRegister(blk.el, tfTarget.key);
            if (item) item.ts = Date.now();
        }
        blk.raw += text;
        // Bound the rendered source: the preview only ever shows the tail,
        // so keeping the last ~20k chars is plenty and caps markdown cost.
        // Slice at 2x the cap so the O(n) copy runs once per ~20k chars
        // instead of on every single chunk past the threshold.
        if (blk.raw.length > 40000) blk.raw = blk.raw.slice(-20000);
        this._scheduleThinkingRender(blk);
    }

    _ensureThinkingBlock(contentDiv, episode) {
        const cur = this._thinkingBlock;
        if (cur && cur.episode === episode && cur.el.isConnected && cur.el.parentNode === contentDiv) {
            return cur;
        }
        // A new episode (or a different message) closes the previous preview.
        this._collapseThinkingBlocks(contentDiv);

        const el = document.createElement('div');
        el.className = 'thinking-block';
        const body = document.createElement('div');
        body.className = 'thinking-body';
        el.appendChild(body);
        // The preview is autoscroll-locked to the tail: user scrolling
        // (wheel, touch, keys, scrollbar drag) is swallowed and any stray
        // scroll position snaps back to the bottom.
        body.addEventListener('wheel', (e) => e.preventDefault(), { passive: false });
        body.addEventListener('touchmove', (e) => e.preventDefault(), { passive: false });
        body.addEventListener('scroll', () => {
            const max = body.scrollHeight - body.clientHeight;
            if (body.scrollTop < max - 1) body.scrollTop = max;
        });
        // Position: directly AFTER the working indicator = right below
        // the spinning Auralyne logo / "Thinking…" label, so the
        // reasoning writes under it instead of above it.
        const wi = this.workingIndicator;
        const ref = (wi && wi.parentNode === contentDiv) ? wi.nextSibling : null;
        if (ref) {
            contentDiv.insertBefore(el, ref);
        } else if (this.streamMarker && this.streamMarkerParent === contentDiv) {
            contentDiv.insertBefore(el, this.streamMarker);
        } else {
            contentDiv.appendChild(el);
        }

        const blk = {
            episode,
            el,
            body,
            raw: '',
            raf: 0,
            lastRender: 0,
        };
        this._thinkingBlock = blk;
        return blk;
    }

    // Markdown re-parse on every chunk would be O(n²) on long reasoning:
    // coalesce renders to ~8fps via rAF + a minimum interval.
    _scheduleThinkingRender(blk) {
        if (blk.raf) return;
        const tick = () => {
            blk.raf = 0;
            const now = performance.now();
            if (now - blk.lastRender < 120) {
                blk.raf = requestAnimationFrame(tick);
                return;
            }
            blk.lastRender = now;
            blk.body.innerHTML = renderMarkdown(blk.raw);
            // Pin to the tail: old lines scroll out of the clipped box,
            // exactly like an autoscroll locked to the bottom.
            blk.body.scrollTop = blk.body.scrollHeight;
            this.requestStreamScroll();
            if (this.updateCustomScrollbar) this.updateCustomScrollbar();
        };
        blk.raf = requestAnimationFrame(tick);
    }

    // Thinking ends for good: the preview animates closed (height +
    // fade) and is removed from the DOM — it cannot be reopened.
    _closeThinkingBlock(el) {
        if (!el || el.classList.contains('is-closing')) return;
        el._tfDead = true; // never re-adopt into a TaskFlow feed
        el.classList.add('is-closing');
        el.style.maxHeight = el.scrollHeight + 'px';
        void el.offsetHeight; // reflow: give the transition a start value
        requestAnimationFrame(() => {
            el.style.maxHeight = '0px';
            el.style.opacity = '0';
        });
        setTimeout(() => el.remove(), 320);
    }

    _collapseThinkingBlocks(contentDiv) {
        if (!contentDiv) return;
        contentDiv.querySelectorAll('.thinking-block:not(.is-closing)').forEach(el => {
            this._closeThinkingBlock(el);
        });
        this._thinkingBlock = null;
    }

    cleanToolResultArtifacts(content) {
        if (!content) return content;

        let cleaned = content;

        // Remove JSON arrays that look like tool results (large JSON arrays)
        // Pattern: starts with [ { and contains "id":, "project_id":, etc.
        const lines = cleaned.split('\n');
        const filteredLines = [];
        let skipLine = false;

        for (const line of lines) {
            const trimmed = line.trim();

            // Skip lines that are large JSON arrays (likely tool results)
            if (trimmed.startsWith('[') && trimmed.includes('"id":') && trimmed.length > 100) {
                skipLine = true;
                continue;
            }

            // If we're skipping, continue until we see a non-JSON line
            if (skipLine) {
                // Stop skipping if line doesn't look like JSON continuation
                if (!trimmed.startsWith('{') && !trimmed.startsWith('[') && !trimmed.startsWith(']') && !trimmed.startsWith(',') && trimmed.length > 0) {
                    skipLine = false;
                } else {
                    continue;
                }
            }

            filteredLines.push(line);
        }

        cleaned = filteredLines.join('\n');

        // Remove "Error reading file:" messages that are tool errors
        cleaned = cleaned.replace(/Error reading file: File not found in project index/g, '');
        cleaned = cleaned.replace(/Error reading file:/g, '');

        // Remove truncated notices
        cleaned = cleaned.replace(/\[TRUNCATED - Original result was.*tokens\]/g, '');

        // Clean up excessive whitespace
        while (cleaned.includes('\n\n\n')) {
            cleaned = cleaned.replace(/\n\n\n/g, '\n\n');
        }

        return cleaned.trim();
    }

    formatToolName(name) {
        if (!name) return '';
        const aliases = {
            duckduckgo_search: 'internet search',
            internet_search: 'internet search',
            open_webpage: 'open webpage',
            read_webpage_section: 'read webpage section',
            inspect_website: 'inspect website',
            list_files: 'list files',
            read_file: 'read file',
            write_file: 'write file',
            edit_file: 'edit file',
            run_command: 'run command',
            search_in_files: 'search in files',
            create_directory: 'create directory',
        };
        if (aliases[name]) return aliases[name];
        return String(name).replace(/[_-]+/g, ' ').replace(/\s+/g, ' ').trim();
    }

}
