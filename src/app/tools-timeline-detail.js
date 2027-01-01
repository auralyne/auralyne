// AuralyneApp — Tool timeline detail panels and builders.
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
import { ToolTimelineMethods } from './tools-timeline.js';
export class ToolTimelineDetailMethods {
    toggleToolDetail(record) {
        if (record.detail && record.detail.isConnected) {
            record.detail.remove();
            record.line.classList.remove('open');
            record.detail = null;
            this._refreshScrollLayoutAfterToggle();
            return;
        }
        const detail = this.ensureToolDetail(record);
        record.line.parentNode.insertBefore(detail, record.line.nextSibling);
        record.line.classList.add('open');
        this._refreshScrollLayoutAfterToggle();
    }

    ensureToolDetail(record) {
        if (record.detail && record.detail.isConnected) return record.detail;

        const detail = document.createElement('div');
        detail.className = 'tool-detail';

        // Meta row: harmonized label/value pairs (Status, Duration, Started,
        // Finished, ID) - same visual rhythm as the rest of the app.
        const stateLabels = {
            running: t('Running'), completed: t('Completed'), failed: t('Failed'),
            cancelled: t('Cancelled'), interrupted: t('Interrupted'),
        };
        const meta = document.createElement('div');
        meta.className = 'tool-detail-meta';
        const addMeta = (label, value) => {
            if (value === null || value === undefined || value === '') return;
            const item = document.createElement('span');
            item.className = 'tool-detail-meta-item';
            const l = document.createElement('span');
            l.className = 'tool-detail-meta-label';
            l.textContent = label;
            const v = document.createElement('span');
            v.className = 'tool-detail-meta-value';
            v.textContent = value;
            item.appendChild(l);
            item.appendChild(v);
            meta.appendChild(item);
        };
        addMeta(t('Status'), stateLabels[record.state] || record.state);
        addMeta(t('Duration'), this.formatToolDuration(record.durationMs));
        addMeta(t('Started'), this.formatToolTimestamp(record.createdAt || record.startedAt));
        addMeta(t('Finished'), this.formatToolTimestamp(record.completedAt));
        if (record.id) {
            const item = document.createElement('span');
            item.className = 'tool-detail-meta-item';
            const l = document.createElement('span');
            l.className = 'tool-detail-meta-label';
            l.textContent = 'ID';
            const v = document.createElement('code');
            v.className = 'tool-detail-meta-value tool-detail-id';
            v.textContent = record.id;
            v.title = t('Click to copy');
            v.addEventListener('click', (e) => {
                e.stopPropagation();
                navigator.clipboard.writeText(record.id).then(() => {
                    v.textContent = t('copied');
                    setTimeout(() => { v.textContent = record.id; }, 1200);
                }).catch(() => {});
            });
            item.appendChild(l);
            item.appendChild(v);
            meta.appendChild(item);
        }
        detail.appendChild(meta);

        // Line diff for file-modifying tools: new lines on green, removed
        // lines on red, a few context lines around the change.
        const diffEl = this.buildDiffDetail(record);
        if (diffEl) detail.appendChild(diffEl);

        // Generated image/video: render the result inline (lazy data-URL
        // fetch — only when the user expands the tool detail).
        const mediaEl = this.buildMediaDetail(record);
        if (mediaEl) detail.appendChild(mediaEl);

        // Arguments (payload object or raw JSON string)
        const argsIsObj = record.args && typeof record.args === 'object';
        const argsText = argsIsObj
            ? (Object.keys(record.args).length > 0 ? JSON.stringify(record.args, null, 2) : '(no arguments)')
            : (record.args ? String(record.args) : '(no arguments)');
        const argsLang = (argsIsObj || /^\s*[[{]/.test(argsText)) ? 'json' : null;
        detail.appendChild(this.buildDetailSection(t('Arguments'), argsText, record.args !== null, '', argsLang));

        // Result / error
        if (record.error) {
            detail.appendChild(this.buildDetailSection(t('Error'), record.error, true, 'tool-error-block'));
        } else if (record.result !== null && record.result !== undefined) {
            const isErr = record.state === 'failed' || this.isErrorToolResult(record.result);
            const webpagesEl = !isErr ? this.buildWebpagesDetail(record) : null;
            if (webpagesEl) {
                detail.appendChild(webpagesEl);
                // Keep the raw payload available but collapsed.
                const rawText = typeof record.result === 'string'
                    ? record.result
                    : JSON.stringify(record.result, null, 2);
                const raw = document.createElement('details');
                raw.className = 'tool-raw-details';
                const summary = document.createElement('summary');
                summary.textContent = t('Raw result (JSON)');
                const pre = document.createElement('pre');
                if (/^\s*[[{]/.test(rawText) && hljs.getLanguage('json')) {
                    try {
                        pre.innerHTML = `<code class="hljs language-json">${hljs.highlight(rawText, { language: 'json' }).value}</code>`;
                    } catch {
                        pre.textContent = rawText;
                    }
                } else {
                    pre.textContent = rawText;
                }
                raw.appendChild(summary);
                raw.appendChild(pre);
                detail.appendChild(raw);
            } else {
                const resultText = typeof record.result === 'string'
                    ? record.result
                    : JSON.stringify(record.result, null, 2);
                const resultLang = !isErr && /^\s*[[{]/.test(resultText) ? 'json' : null;
                detail.appendChild(this.buildDetailSection(
                    t('Result'),
                    resultText,
                    true,
                    isErr ? 'tool-error-block' : 'tool-result-block',
                    resultLang
                ));
            }
        }

        record.detail = detail;
        return detail;
    }

    // Parse a generate_image/generate_video tool result into its media
    // payload, or null when the call did not produce a viewable file.
    parseMediaToolResult(record) {
        if (!record || !['generate_image', 'generate_video'].includes(record.name)) return null;
        const res = record.result;
        if (!res) return null;
        let parsed = null;
        try {
            parsed = typeof res === 'string' ? JSON.parse(res) : res;
        } catch {
            return null;
        }
        if (!parsed || parsed.status !== 'completed' || !parsed.media_path) return null;
        return parsed;
    }

    // Inline media card rendered directly in the message flow (not inside
    // the collapsible tool detail): the generated image/video is a first-
    // class result of the turn, so it must be visible without expanding
    // anything. Inserted right after the tool timeline group.
    buildMediaResultCard(record) {
        const parsed = this.parseMediaToolResult(record);
        if (!parsed) return null;
        const mediaPath = parsed.media_path;

        const card = document.createElement('div');
        card.className = 'media-result-card';

        const frame = document.createElement('div');
        frame.className = 'media-result-frame';
        const loading = document.createElement('div');
        loading.className = 'media-result-loading';
        loading.textContent = t('Loading media…');
        frame.appendChild(loading);
        card.appendChild(frame);

        const openFile = () => {
            tauriClient.mediaOpenFile(mediaPath).catch(() => {});
        };

        tauriClient.mediaFileDataUrl(mediaPath).then(url => {
            frame.innerHTML = '';
            const isVideo = (parsed.mime_type || '').startsWith('video')
                || /\.(mp4|webm|mov|m4v)$/i.test(mediaPath);
            if (isVideo) {
                const v = document.createElement('video');
                v.src = url;
                v.controls = true;
                v.loop = true;
                v.muted = true;
                v.playsInline = true;
                v.className = 'media-result-media';
                frame.appendChild(v);
            } else {
                const img = document.createElement('img');
                img.src = url;
                img.className = 'media-result-media';
                img.alt = parsed.prompt || 'generated image';
                // Click → in-app viewer, not the OS file manager.
                img.addEventListener('click', () => {
                    this.showMediaLightbox(url, mediaPath, false, parsed.prompt);
                });
                img.style.cursor = 'zoom-in';
                frame.appendChild(img);
            }
        }).catch(() => {
            frame.innerHTML = '';
            const err = document.createElement('div');
            err.className = 'media-result-loading';
            err.textContent = t('Could not load the generated file.');
            frame.appendChild(err);
        });

        const info = document.createElement('div');
        info.className = 'media-result-info';
        if (parsed.prompt) {
            const prompt = document.createElement('div');
            prompt.className = 'media-result-prompt';
            prompt.textContent = parsed.prompt;
            info.appendChild(prompt);
        }
        const bits = [];
        if (parsed.width && parsed.height) bits.push(`${parsed.width}×${parsed.height}`);
        if (parsed.elapsed_seconds != null) bits.push(`${Math.round(parsed.elapsed_seconds)}s`);
        if (parsed.model) bits.push(parsed.model);
        else if (parsed.provider) bits.push(parsed.provider);
        if (bits.length > 0) {
            const meta = document.createElement('div');
            meta.className = 'media-result-meta';
            meta.textContent = bits.join(' · ');
            info.appendChild(meta);
        }
        const openBtn = document.createElement('button');
        openBtn.type = 'button';
        openBtn.className = 'media-result-open';
        openBtn.textContent = t('Open file');
        openBtn.addEventListener('click', openFile);
        info.appendChild(openBtn);
        card.appendChild(info);
        return card;
    }

    // First insertion anchor after a tool timeline: skips over media
    // cards already placed there so successive results keep their order.
    _mediaCardAnchor(timelineEl) {
        let anchor = timelineEl;
        while (anchor.nextElementSibling
            && (anchor.nextElementSibling.classList.contains('media-result-card')
                || anchor.nextElementSibling.classList.contains('media-gen-card'))) {
            anchor = anchor.nextElementSibling;
        }
        return anchor;
    }

    // Live path: a generate_* tool just completed — pin its result card
    // right after the tool timeline, before any later text/tool phase.
    insertLiveMediaResultCard(record) {
        const card = this.buildMediaResultCard(record);
        if (!card) return;
        // A live gen canvas for this same tool call sits exactly where
        // the result belongs — swap it atomically (replaceWith) instead
        // of remove-then-insert so the user never sees an empty gap.
        const genEntry = this._mediaGenCards && this._mediaGenCards.get(record.id);
        if (genEntry && genEntry.card && genEntry.card.isConnected) {
            genEntry.card.replaceWith(card);
            this.requestStreamScroll && this.requestStreamScroll();
            return;
        }
        const tl = record.line && record.line.closest('.tool-timeline');
        if (tl) {
            this._mediaCardAnchor(tl).insertAdjacentElement('afterend', card);
        } else {
            const contentDiv = record.line && record.line.closest('.message-content');
            if (!contentDiv) return;
            contentDiv.appendChild(card);
        }
        this.requestStreamScroll && this.requestStreamScroll();
    }

    // Reload path: persisted tool calls — append one card per successful
    // media generation, in call order, right after the timeline.
    appendReloadMediaCards(timelineEl, toolCalls) {
        if (!timelineEl) return;
        const sorted = [...(toolCalls || [])]
            .filter(tc => !tc.taskflow_step)
            .sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)));
        for (const tc of sorted) {
            const card = this.buildMediaResultCard({
                name: tc.tool_name || '',
                result: tc.result ?? null,
            });
            if (!card) continue;
            this._mediaCardAnchor(timelineEl).insertAdjacentElement('afterend', card);
        }
    }

    // Generated image/video preview for generate_image/generate_video
    // tool calls. The file is fetched lazily as a data URL only when the
    // detail panel is opened — never blocks the timeline render.
    buildMediaDetail(record) {
        const parsed = this.parseMediaToolResult(record);
        if (!parsed) return null;
        const mediaPath = parsed.media_path;

        const wrap = document.createElement('div');
        wrap.className = 'tool-media-preview';
        const loading = document.createElement('div');
        loading.className = 'tool-media-loading';
        loading.textContent = t('Loading media…');
        wrap.appendChild(loading);

        tauriClient.mediaFileDataUrl(mediaPath).then(url => {
            wrap.innerHTML = '';
            const isVideo = (parsed.mime_type || '').startsWith('video')
                || /\.(mp4|webm|mov|m4v)$/i.test(mediaPath);
            if (isVideo) {
                const v = document.createElement('video');
                v.src = url;
                v.controls = true;
                v.loop = true;
                v.muted = true;
                v.playsInline = true;
                v.className = 'tool-media-video';
                wrap.appendChild(v);
            } else {
                const img = document.createElement('img');
                img.src = url;
                img.className = 'tool-media-img';
                img.alt = parsed.prompt || 'generated image';
                wrap.appendChild(img);
            }
            const meta = document.createElement('div');
            meta.className = 'tool-media-meta';
            const bits = [];
            if (parsed.width && parsed.height) bits.push(`${parsed.width}×${parsed.height}`);
            if (parsed.elapsed_seconds != null) bits.push(`${parsed.elapsed_seconds}s`);
            if (parsed.model) bits.push(parsed.model);
            else if (parsed.provider) bits.push(parsed.provider);
            meta.textContent = bits.join(' · ');
            wrap.appendChild(meta);

            const openBtn = document.createElement('button');
            openBtn.type = 'button';
            openBtn.className = 'tool-media-open';
            openBtn.textContent = t('Open file');
            openBtn.addEventListener('click', () => {
                tauriClient.mediaOpenFile(mediaPath).catch(() => {});
            });
            wrap.appendChild(openBtn);
        }).catch(() => {
            wrap.innerHTML = '';
            const err = document.createElement('div');
            err.className = 'tool-media-error';
            err.textContent = t('Could not load the generated file.');
            wrap.appendChild(err);
        });
        return wrap;
    }

    // Render the stored line-diff of a file-modifying tool call as a
    // read-only colored view: '+' lines green, '-' lines red.
    buildDiffDetail(record) {
        const d = this.parseToolDiff(record.diff);
        if (!d) return null;

        const section = document.createElement('div');
        section.className = 'tool-detail-section tool-diff-section';

        const labelEl = document.createElement('div');
        labelEl.className = 'tool-detail-label';
        labelEl.textContent = `Changes (+${d.added || 0} -${d.removed || 0})`;
        section.appendChild(labelEl);

        const body = document.createElement('div');
        body.className = 'tool-diff-body';
        for (const l of d.lines) {
            const row = document.createElement('div');
            const t = l.t === '+' ? 'add' : (l.t === '-' ? 'del' : 'ctx');
            row.className = `tool-diff-line ${t}`;
            const sign = document.createElement('span');
            sign.className = 'tool-diff-sign';
            sign.textContent = l.t === ' ' ? '·' : l.t;
            const txt = document.createElement('span');
            txt.className = 'tool-diff-text';
            txt.textContent = l.x ?? '';
            row.appendChild(sign);
            row.appendChild(txt);
            body.appendChild(row);
        }
        if (d.truncated) {
            const note = document.createElement('div');
            note.className = 'tool-diff-truncated';
            note.textContent = t('… diff truncated (large file)');
            body.appendChild(note);
        }
        section.appendChild(body);
        return section;
    }

    buildDetailSection(label, text, copyable = true, preClass = '', lang = null) {
        const section = document.createElement('div');
        section.className = 'tool-detail-section';

        const labelEl = document.createElement('div');
        labelEl.className = 'tool-detail-label';
        labelEl.textContent = label;

        if (copyable) {
            const copyBtn = document.createElement('button');
            copyBtn.className = 'tool-detail-copy';
            copyBtn.textContent = t('Copy');
            copyBtn.addEventListener('click', (e) => {
                e.stopPropagation();
                navigator.clipboard.writeText(text).then(() => {
                    copyBtn.textContent = t('Copied');
                    setTimeout(() => { copyBtn.textContent = t('Copy'); }, 1200);
                }).catch(() => {});
            });
            labelEl.appendChild(copyBtn);
        }

        const pre = document.createElement('pre');
        if (preClass) pre.classList.add(preClass);
        if (lang && hljs.getLanguage(lang)) {
            try {
                pre.innerHTML = `<code class="hljs language-${lang}">${hljs.highlight(text, { language: lang }).value}</code>`;
            } catch {
                pre.textContent = text; // textContent: never interpret tool output as HTML
            }
        } else {
            pre.textContent = text; // textContent: never interpret tool output as HTML
        }

        section.appendChild(labelEl);
        section.appendChild(pre);
        return section;
    }

    // Render open_webpage results (manual calls and the backend auto-prefetch)
    // as readable page cards. Section bodies are loaded lazily from the
    // backend content cache via read_webpage_section.
    buildWebpagesDetail(record) {
        if (!record.result || typeof record.result !== 'string') return null;
        let data;
        try {
            data = JSON.parse(record.result);
        } catch {
            return null;
        }

        let sources = null;
        let failedAttempts = null;
        if (Array.isArray(data)) {
            sources = data;
        } else if (data && typeof data === 'object' && Array.isArray(data.sources)) {
            sources = data.sources;
            failedAttempts = Array.isArray(data.failed_attempts) ? data.failed_attempts : null;
        }
        if (!sources || sources.length === 0) return null;
        const looksLikePages = sources.every(s => s && typeof s === 'object' && (s.document_id || s.url));
        if (!looksLikePages) return null;

        const wrap = document.createElement('div');
        wrap.className = 'tool-detail-section webpages-detail';

        const labelEl = document.createElement('div');
        labelEl.className = 'tool-detail-label';
        labelEl.textContent = `Pages (${sources.length})`;
        wrap.appendChild(labelEl);

        for (const source of sources) {
            wrap.appendChild(this.buildWebpageCard(source));
        }

        if (failedAttempts && failedAttempts.length > 0) {
            const failedBox = document.createElement('div');
            failedBox.className = 'webpage-failed';
            const failedTitle = document.createElement('div');
            failedTitle.className = 'webpage-failed-title';
            failedTitle.textContent = `${failedAttempts.length} URL(s) could not be extracted`;
            failedBox.appendChild(failedTitle);
            for (const attempt of failedAttempts) {
                const line = document.createElement('div');
                line.className = 'webpage-failed-line';
                line.textContent = `${attempt.url || 'unknown'} — ${attempt.error || 'error'}`;
                failedBox.appendChild(line);
            }
            wrap.appendChild(failedBox);
        }

        return wrap;
    }

    buildWebpageCard(source) {
        const card = document.createElement('div');
        card.className = 'webpage-card';

        const head = document.createElement('div');
        head.className = 'webpage-card-head';

        const title = document.createElement('div');
        title.className = 'webpage-card-title';
        title.textContent = source.title || source.url || '(untitled)';
        head.appendChild(title);

        if (source.url) {
            const url = document.createElement('div');
            url.className = 'webpage-card-url';
            url.textContent = source.url;
            url.title = source.url;
            head.appendChild(url);
        }

        const badges = document.createElement('div');
        badges.className = 'webpage-badges';
        const addBadge = (text, cls = '') => {
            const b = document.createElement('span');
            b.className = `webpage-badge ${cls}`.trim();
            b.textContent = text;
            badges.appendChild(b);
        };
        if (source.extraction_status) {
            addBadge(source.extraction_status, `status-${source.extraction_status}`);
        }
        if (typeof source.quality_score === 'number') {
            addBadge(`quality ${source.quality_score}`);
        }
        if (typeof source.usable_chars === 'number') {
            addBadge(`${source.usable_chars.toLocaleString()} chars`);
        }
        if (Array.isArray(source.warnings) && source.warnings.length > 0) {
            addBadge(`${source.warnings.length} warning(s)`, 'warn');
        }
        if (badges.childElementCount > 0) head.appendChild(badges);
        card.appendChild(head);

        const sections = Array.isArray(source.sections) ? source.sections : [];
        if (sections.length === 0) {
            const empty = document.createElement('div');
            empty.className = 'webpage-no-sections';
            empty.textContent = t('No sections available for this page.');
            card.appendChild(empty);
        }
        sections.forEach((section, index) => {
            card.appendChild(this.buildWebpageSection(source, section, index));
        });

        return card;
    }

    buildWebpageSection(source, section, index) {
        const documentId = source.document_id;
        const sectionId = typeof section === 'string' ? section : section && section.section_id;
        const sectionTitle = typeof section === 'object' && section ? section.title : null;

        const row = document.createElement('div');
        row.className = 'webpage-section';

        const head = document.createElement('button');
        head.type = 'button';
        head.className = 'webpage-section-head';
        const chevron = document.createElement('span');
        chevron.className = 'webpage-section-chevron';
        chevron.textContent = '▸';
        const label = document.createElement('span');
        label.className = 'webpage-section-title';
        label.textContent = sectionTitle || `Section ${index + 1}`;
        head.appendChild(chevron);
        head.appendChild(label);
        row.appendChild(head);

        const body = document.createElement('div');
        body.className = 'webpage-section-body';
        row.appendChild(body);

        let loaded = false;
        head.addEventListener('click', async () => {
            const opening = !row.classList.contains('open');
            row.classList.toggle('open', opening);
            chevron.textContent = opening ? '▾' : '▸';
            if (!opening || loaded || !documentId || !sectionId) return;
            loaded = true;
            body.innerHTML = `<div class="webpage-section-loading">${t('Loading…')}</div>`;
            try {
                const res = await tauriClient.readWebpageSection(documentId, sectionId);
                const sectionData = res && res.section ? res.section : {};
                const content = sectionData.content || '';
                // Upgrade the row label once the real section title is known:
                // cached title first, then the first markdown heading in content.
                if (!sectionTitle) {
                    const resolved = sectionData.title
                        || (content.match(/^#{1,6}\s+(.+?)\s*$/m) || [])[1];
                    if (resolved) label.textContent = resolved;
                }
                body.innerHTML = '';
                const md = document.createElement('div');
                md.className = 'message-content webpage-section-markdown';
                md.innerHTML = renderMarkdown(content || '(empty section)');
                body.appendChild(md);
                fitTables(md);
            } catch (err) {
                body.innerHTML = '';
                const errEl = document.createElement('div');
                errEl.className = 'webpage-section-error';
                errEl.textContent = `Could not load section: ${err && err.message ? err.message : err}`;
                body.appendChild(errEl);
                // Fallback: show the bounded page preview once, on the first
                // section only (it covers the start of the document).
                if (index === 0 && source.content_preview) {
                    const preview = document.createElement('div');
                    preview.className = 'message-content webpage-section-markdown';
                    preview.innerHTML = renderMarkdown(source.content_preview);
                    body.appendChild(preview);
                    fitTables(preview);
                }
            }
        });

        return row;
    }

    // ---- Live generation canvas -------------------------------------
    // A generate_image/generate_video call gets an in-chat "canvas" card
    // (Auralyne logo + stage + progress bar) sized to the requested
    // aspect ratio. It replaces the composer job widget for tool-
    // initiated jobs; media_job_update events drive it via
    // _syncMediaGenCard (matched by prompt + kind).

    _genCardKindForTool(name) {
        if (name === 'generate_image') return 'image';
        if (name === 'generate_video') return 'video';
        return null;
    }

    _toolArgText(record, key) {
        const a = record && record.args;
        if (a && typeof a === 'object') {
            return a[key] != null ? String(a[key]) : null;
        }
        if (typeof a === 'string') {
            try {
                const p = JSON.parse(a);
                return p && p[key] != null ? String(p[key]) : null;
            } catch { return null; }
        }
        return null;
    }

    // Called from addLiveToolCall once the record is registered. The
    // card is inserted right after the tool timeline (before any media
    // result cards already placed there is NOT wanted — gen cards come
    // first chronologically, results replace them).
    createMediaGenCard(record) {
        const kind = this._genCardKindForTool(record.name);
        if (!kind) return null;
        if (!this._mediaGenCards) this._mediaGenCards = new Map();
        if (this._mediaGenCards.has(record.id)) return this._mediaGenCards.get(record.id).card;

        const card = document.createElement('div');
        card.className = 'media-gen-card';
        card.dataset.kind = kind;

        const frame = document.createElement('div');
        frame.className = 'media-gen-frame';
        const inner = document.createElement('div');
        inner.className = 'media-gen-inner';
        const logo = document.createElement('img');
        logo.className = 'media-gen-logo';
        logo.src = '/auralyne-logo.png';
        logo.alt = 'Auralyne';
        logo.draggable = false;
        const stage = document.createElement('div');
        stage.className = 'media-gen-stage';
        stage.textContent = t('Starting…');
        const bar = document.createElement('div');
        bar.className = 'media-gen-bar';
        const fill = document.createElement('div');
        fill.className = 'media-gen-fill';
        bar.appendChild(fill);
        const sub = document.createElement('div');
        sub.className = 'media-gen-sub';
        inner.appendChild(logo);
        inner.appendChild(stage);
        inner.appendChild(bar);
        inner.appendChild(sub);
        frame.appendChild(inner);
        card.appendChild(frame);

        const foot = document.createElement('div');
        foot.className = 'media-gen-foot';
        const prompt = this._toolArgText(record, 'prompt');
        if (prompt) {
            const p = document.createElement('div');
            p.className = 'media-gen-prompt';
            p.textContent = prompt;
            foot.appendChild(p);
        }
        const cancelBtn = document.createElement('button');
        cancelBtn.type = 'button';
        cancelBtn.className = 'media-gen-cancel';
        cancelBtn.textContent = t('Cancel');
        cancelBtn.disabled = true; // enabled once the job id is known
        cancelBtn.addEventListener('click', () => {
            const entry = this._mediaGenCards && this._mediaGenCards.get(record.id);
            if (entry && entry.jobId) {
                cancelBtn.disabled = true;
                tauriClient.mediaCancelJob(entry.jobId)
                    .catch(err => console.error('[MEDIA] cancel failed:', err));
            }
        });
        foot.appendChild(cancelBtn);
        card.appendChild(foot);

        const entry = {
            record, card, kind,
            prompt: prompt ? prompt.trim() : null,
            jobId: null,
            frame, stage, fill, sub, cancelBtn,
        };
        this._mediaGenCards.set(record.id, entry);

        // Anchor: right after the tool timeline, skipping cards already
        // placed there so successive generations keep chronological
        // order (gen2 card lands after gen1's card/result).
        const tl = record.line && record.line.closest('.tool-timeline');
        if (tl) {
            this._mediaCardAnchor(tl).insertAdjacentElement('afterend', card);
        } else {
            const contentDiv = record.line && record.line.closest('.message-content');
            (contentDiv || document.getElementById('messages-content'))?.appendChild(card);
        }
        this.requestStreamScroll && this.requestStreamScroll();
        return card;
    }

    // media_job_update arrived: bind it to the waiting gen card (prompt
    // + kind match; first unbound card wins) and repaint the canvas.
    // Returns true when a card consumed the event — the composer widget
    // must then stay hidden for this job.
    _syncMediaGenCard(job) {
        if (!this._mediaGenCards || this._mediaGenCards.size === 0) return false;
        const kind = job.kind === 'video' ? 'video' : 'image';
        for (const entry of this._mediaGenCards.values()) {
            if (entry.kind !== kind) continue;
            if (entry.jobId && entry.jobId !== job.id) continue;
            if (entry.jobId == null) {
                // Unbound card: require a prompt match when both sides
                // know it (avoids stealing another generation's job).
                if (entry.prompt && job.prompt && entry.prompt !== String(job.prompt).trim()) continue;
            }
            entry.jobId = job.id;
            if (entry.cancelBtn) entry.cancelBtn.disabled = false;
            const stored = this.pendingMediaJobs && this.pendingMediaJobs.get(job.id);
            if (stored) stored._hasCanvas = true;
            if (!entry.card.isConnected) continue;

            // Canvas aspect follows the requested output dims.
            if (job.width && job.height && entry.frame) {
                entry.frame.style.aspectRatio = `${job.width} / ${job.height}`;
            }
            if (entry.stage) {
                entry.stage.textContent = this._mediaStageLabel(job);
            }
            if (entry.fill) {
                const frac = this._mediaProgressShown
                    ? this._mediaProgressShown(job)
                    : Math.max(0, Math.min(1, job.progress || 0));
                const pct = Math.max(0, Math.min(100, Math.round(frac * 100)));
                entry.fill.style.width = `${pct}%`;
            }
            if (entry.sub) {
                entry.sub.textContent = this._mediaBytesSub ? this._mediaBytesSub(job) : '';
            }
            return true;
        }
        return false;
    }

    _removeMediaGenCard(recordId) {
        const entry = this._mediaGenCards && this._mediaGenCards.get(recordId);
        if (!entry) return;
        this._mediaGenCards.delete(recordId);
        if (entry.card && entry.card.isConnected) entry.card.remove();
    }

    // Fullscreen viewer for a generated image — click the result card
    // to inspect it without leaving the chat. Offers "open with default
    // app" and "show in folder" for the power user.
    showMediaLightbox(url, mediaPath, isVideo, prompt) {
        this.closeMediaLightbox();
        const overlay = document.createElement('div');
        overlay.className = 'media-lightbox';

        const stage = document.createElement('div');
        stage.className = 'media-lightbox-stage';
        if (isVideo) {
            const v = document.createElement('video');
            v.src = url;
            v.controls = true;
            v.autoplay = true;
            v.loop = true;
            v.playsInline = true;
            stage.appendChild(v);
        } else {
            const img = document.createElement('img');
            img.src = url;
            img.alt = prompt || 'generated image';
            stage.appendChild(img);
        }
        overlay.appendChild(stage);

        const bar = document.createElement('div');
        bar.className = 'media-lightbox-bar';
        if (prompt) {
            const p = document.createElement('span');
            p.className = 'media-lightbox-prompt';
            p.textContent = prompt;
            bar.appendChild(p);
        }
        const mkBtn = (label, cls, fn) => {
            const b = document.createElement('button');
            b.type = 'button';
            b.className = `media-lightbox-btn ${cls}`;
            b.textContent = label;
            b.addEventListener('click', (e) => { e.stopPropagation(); fn(); });
            bar.appendChild(b);
        };
        mkBtn(t('Open'), 'media-lightbox-open', () => {
            tauriClient.mediaOpenFile(mediaPath).catch(() => {});
        });
        mkBtn(t('Show in folder'), 'media-lightbox-reveal', () => {
            tauriClient.mediaRevealFile(mediaPath).catch(() => {});
        });
        mkBtn(t('Close'), 'media-lightbox-close', () => this.closeMediaLightbox());
        overlay.appendChild(bar);

        overlay.addEventListener('click', (e) => {
            if (e.target === overlay || e.target === stage) this.closeMediaLightbox();
        });
        const onKey = (e) => { if (e.key === 'Escape') this.closeMediaLightbox(); };
        overlay._keyHandler = onKey;
        document.addEventListener('keydown', onKey);
        document.body.appendChild(overlay);
        this._mediaLightbox = overlay;
    }

    closeMediaLightbox() {
        const lb = this._mediaLightbox;
        if (!lb) return;
        if (lb._keyHandler) document.removeEventListener('keydown', lb._keyHandler);
        lb.remove();
        this._mediaLightbox = null;
    }

    formatToolTimestamp(value) {
        if (!value) return '';
        const d = value instanceof Date ? value : new Date(value);
        if (isNaN(d.getTime())) return String(value);
        return d.toLocaleTimeString();
    }

    // Reload path: render persisted tool calls as one timeline group inside
    // this message. toolCalls are already grouped by message_id (= iteration).
    createReloadToolTimeline(toolCalls) {
        const sorted = [...toolCalls].sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)));
        const timeline = this.createToolTimelineElement();

        for (const tc of sorted) {
            // TaskFlow: calls tagged with a plan step render as ops inside
            // the plan block - skip them in the classic timeline.
            if (tc.taskflow_step) continue;
            const durationMs = this.durationFromTimestamps(tc.created_at, tc.completed_at);
            const stateStr = typeof tc.state === 'string' ? tc.state : String(tc.state || '');
            let state;
            if (stateStr === 'Completed') {
                state = (tc.error || this.isErrorToolResult(tc.result)) ? 'failed' : 'completed';
            } else if (stateStr === 'Failed') {
                state = 'failed';
            } else {
                // Pending/Running after reload = interrupted (crash or cancel)
                state = 'interrupted';
            }

            const record = {
                id: tc.id,
                name: tc.tool_name || '',
                args: tc.arguments || null,
                state,
                result: tc.result ?? null,
                error: tc.error ?? null,
                durationMs,
                startedAt: null,
                createdAt: tc.created_at || null,
                completedAt: tc.completed_at || null,
                description: tc.description || null,
                category: this.toolCategoryFor(tc.tool_name),
                line: null,
                detail: null,
                diff: tc.diff || null,
            };
            const line = this.createToolLineElement(record);
            record.line = line;
            this.updateToolDiffBadge(record);
            line._toolRecord = record; // lets refreshToolGroupMeta find it
            const catEl = this.ensureToolCategory(timeline, record.category);
            // Track the wall-clock span of each category run so the header can
            // show how long the section stayed open (first tool start -> the
            // moment the next section started, or the last tool completion).
            if (!catEl._firstCreatedAt) catEl._firstCreatedAt = tc.created_at;
            catEl._lastCompletedAt = tc.completed_at || catEl._lastCompletedAt || tc.created_at;
            catEl.querySelector('.tool-category-body').appendChild(line);
            line.addEventListener('click', () => this.toggleToolDetail(record));
            this.applyToolLineFinalState(record);
        }

        // Every call was TaskFlow-tagged: nothing belongs in the classic
        // timeline - return null so no empty shell is appended. The ops
        // render inside the persisted plan block instead.
        if (!timeline.querySelector('.tool-line')) return null;

        // Freeze each category's "open time" from persisted timestamps.
        const cats = [...timeline.querySelectorAll('.tool-category')];
        cats.forEach((catEl, i) => {
            const openTs = new Date(catEl._firstCreatedAt).getTime();
            const closeRaw = i + 1 < cats.length
                ? cats[i + 1]._firstCreatedAt
                : (catEl._lastCompletedAt || catEl._firstCreatedAt);
            const closeTs = new Date(closeRaw).getTime();
            if (!isNaN(openTs) && !isNaN(closeTs) && closeTs >= openTs) {
                catEl._catAccum = closeTs - openTs;
            }
            catEl._catStart = null;
            catEl._catFrozen = true;
        });

        this.refreshToolGroupMeta(timeline);
        return timeline;
    }

    applyToolLineFinalState(record) {
        const line = record.line;
        if (!line) return;
        line.dataset.state = record.state;
        const status = line.querySelector('.tool-line-status');
        if (status) {
            status.className = `tool-line-status ${record.state}`;
            status.innerHTML = this.toolStatusIconSvg(record.state);
        }
        const duration = line.querySelector('.tool-line-duration');
        if (duration) duration.textContent = this.formatToolDuration(record.durationMs);
    }

    durationFromTimestamps(createdAt, completedAt) {
        if (!createdAt || !completedAt) return null;
        const a = new Date(createdAt).getTime();
        const b = new Date(completedAt).getTime();
        if (isNaN(a) || isNaN(b) || b < a) return null;
        return b - a;
    }

    escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }

}
