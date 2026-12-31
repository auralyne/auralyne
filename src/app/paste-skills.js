// AuralyneApp — User prefs, paste vault, skills chips and slash menu.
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
export class PasteSkillsMethods {
    async loadUserPreferences() {
        try {
            const settings = await tauriClient.getUserSettings();
            const t = settings?.paste_threshold ?? settings?.pasteThreshold;
            if (typeof t === 'number' && t > 0) {
                this.pasteThreshold = Math.min(8000, Math.max(500, t));
            }
            this.userNickname = (settings?.nickname || '').trim();
            this.updateWelcomeGreeting();
        } catch (e) {
            // Keep the 2000-char default
        }
    }

    handleComposerPaste(e) {
        const cd = e.clipboardData;
        if (!cd) return;
        const text = cd.getData('text/plain') || cd.getData('text') || '';
        // Only plain text pastes above the threshold become vault documents.
        // Files/images and small texts keep the default behavior.
        if (!text || text.length <= this.pasteThreshold) return;
        if (cd.files && cd.files.length > 0) return;

        // Dedupe: some platforms fire paste twice for the same clipboard
        // content — ignore an identical paste within 1.5s.
        const sig = `${text.length}:${text.slice(0, 64)}:${text.slice(-64)}`;
        const now = Date.now();
        if (this._lastPasteSig === sig && now - (this._lastPasteAt || 0) < 1500) {
            e.preventDefault();
            return;
        }
        this._lastPasteSig = sig;
        this._lastPasteAt = now;

        e.preventDefault();
        this.savePastedDocument(text);
    }

    async savePastedDocument(text) {
        if (this._pasteSaveInFlight) {
            // Serialize saves so two rapid pastes cannot interleave.
            setTimeout(() => this.savePastedDocument(text), 50);
            return;
        }
        this._pasteSaveInFlight = true;
        try {
            const doc = await tauriClient.savePaste(this.currentConversationId, text);
            // Insert at the front; dedupe by id in case of a double event.
            if (!this.pasteDocs.some(d => d.id === doc.id)) {
                this.pasteDocs.unshift(doc);
            }
            this.renderPasteChips();
        } catch (err) {
            console.error('[PasteVault] save failed:', err);
            // Never lose the pasted text: restore it into the composer.
            this.restoreTextToComposer(text);
            notifications.error({
                title: t('Could not save paste'),
                description: String(err?.message || err),
            });
        } finally {
            this._pasteSaveInFlight = false;
        }
    }

    restoreTextToComposer(text) {
        const input = document.getElementById('message-input');
        if (!input) return;
        const start = input.selectionStart ?? input.value.length;
        const end = input.selectionEnd ?? input.value.length;
        input.value = input.value.slice(0, start) + text + input.value.slice(end);
        input.focus();
        input.selectionStart = input.selectionEnd = start + text.length;
        this.autoResizeMessageInput();
        this.updateSendButtonState();
    }

    async loadPasteDocs() {
        try {
            const docs = await tauriClient.listPastes(this.currentConversationId);
            this.pasteDocs = Array.isArray(docs) ? docs : [];
            this.renderPasteChips();
        } catch (e) {
            console.warn('[PasteVault] Failed to list pastes:', e);
        }
    }

    renderPasteChips() {
        const container = document.getElementById('paste-chips');
        if (!container) return;
        container.innerHTML = '';
        const docs = this.pasteDocs || [];
        container.classList.toggle('empty', docs.length === 0);

        docs.forEach(doc => {
            const chip = document.createElement('div');
            chip.className = 'paste-chip';
            chip.dataset.pasteId = doc.id;

            const statusLabel = this.pasteStatusLabel(doc);
            const removable = doc.pending && !doc.referenced;
            chip.innerHTML = `
                <div class="paste-chip-icon">📄</div>
                <div class="paste-chip-info">
                    <div class="paste-chip-name" title="${this.escapeHtml(doc.filename)}">${this.escapeHtml(doc.filename)}</div>
                    <div class="paste-chip-meta">${this.formatFileSize(doc.size_bytes)} · ${doc.line_count} lignes · ${statusLabel}</div>
                </div>
                <button class="paste-chip-preview" title="${t('Preview')}">👁</button>
                ${removable ? `<button class="paste-chip-remove" title="${t('Remove')}">×</button>` : ''}
            `;

            chip.querySelector('.paste-chip-preview').addEventListener('click', (e) => {
                e.stopPropagation();
                this.previewPaste(doc);
            });
            const removeBtn = chip.querySelector('.paste-chip-remove');
            if (removeBtn) {
                removeBtn.addEventListener('click', async (e) => {
                    e.stopPropagation();
                    await this.removePendingPaste(doc);
                });
            }
            container.appendChild(chip);
        });
    }

    pasteStatusLabel(doc) {
        if (doc.status === 'trashed') return t('trash');
        if (doc.status === 'expired') return t('expired');
        if (!doc.referenced && doc.pending) return t('pending');
        switch (doc.status) {
            case 'unread': return t('unread');
            case 'partially_read': return `${t('partially read')} (${doc.lines_covered}/${doc.line_count})`;
            case 'fully_read': return t('read');
            default: return doc.status || '';
        }
    }

    async removePendingPaste(doc) {
        try {
            // Pending documents were never sent: delete them entirely.
            await tauriClient.deletePaste(doc.id, this.currentConversationId);
        } catch (e) {
            console.warn('[PasteVault] delete failed:', e);
        }
        this.pasteDocs = this.pasteDocs.filter(d => d.id !== doc.id);
        this.renderPasteChips();
    }

    async previewPaste(doc) {
        try {
            const content = await tauriClient.readPasteContent(doc.id, this.currentConversationId, 1, 200);
            this.showPastePreview(doc, content);
        } catch (e) {
            notifications.error({
                title: t('Preview failed'),
                description: String(e?.message || e),
            });
        }
    }

    showPastePreview(doc, content) {
        let overlay = document.getElementById('paste-preview-overlay');
        if (!overlay) {
            overlay = document.createElement('div');
            overlay.id = 'paste-preview-overlay';
            overlay.className = 'paste-preview-overlay';
            overlay.innerHTML = `
                <div class="paste-preview-modal">
                    <div class="paste-preview-header">
                        <span class="paste-preview-title"></span>
                        <button class="paste-preview-close" title="${t('Close')}">×</button>
                    </div>
                    <pre class="paste-preview-content"></pre>
                </div>
            `;
            document.body.appendChild(overlay);
            overlay.addEventListener('click', (e) => {
                if (e.target === overlay) overlay.remove();
            });
            overlay.querySelector('.paste-preview-close').addEventListener('click', () => overlay.remove());
        }
        overlay.querySelector('.paste-preview-title').textContent =
            `${doc.filename} — ${this.formatFileSize(doc.size_bytes)}`;
        overlay.querySelector('.paste-preview-content').textContent = content;
        overlay.style.display = 'flex';
    }

    // Ids of vault documents that must be sent with the next message.
    pendingPasteIds() {
        return (this.pasteDocs || [])
            .filter(d => d.pending && !d.referenced)
            .map(d => d.id);
    }

    formatFileSize(bytes) {
        if (bytes === 0) return '0 B';
        const k = 1024;
        const sizes = ['B', 'KB', 'MB', 'GB'];
        const i = Math.floor(Math.log(bytes) / Math.log(k));
        return Math.round(bytes / Math.pow(k, i) * 100) / 100 + ' ' + sizes[i];
    }

    // ---------- Skills ("/" menu + active chips) ----------

    async loadActiveSkills() {
        if (!this.currentConversationId) {
            this.activeSkills = [];
            this.renderSkillChips();
            return;
        }
        try {
            const skills = await tauriClient.skillsListActive(this.currentConversationId);
            // Guard against a conversation switch while the request flew.
            if (!this.currentConversationId) return;
            this.activeSkills = Array.isArray(skills) ? skills : [];
        } catch (e) {
            this.activeSkills = [];
        }
        this.renderSkillChips();
    }

    renderSkillChips() {
        // Active skills render as green inline mentions at the start of
        // the editable area — plain text flow, no cards. The mention
        // spans live INSIDE #message-input (contenteditable=false
        // islands) so wrapped prompt lines flow full-width below them.
        const input = document.getElementById('message-input');
        if (!input) return;
        // Preserve the caret across the rebuild — the mention islands are
        // zero-width in the serialized text, so the same offsets map to
        // the same text position afterwards.
        const hadFocus = document.activeElement === input;
        const selStart = input.selectionStart;
        const selEnd = input.selectionEnd;
        // Drop stale mention islands only — user text stays untouched.
        input.querySelectorAll('.skill-mention').forEach(m => m.remove());
        const skills = this.activeSkills || [];
        if (!skills.length) {
            input.__syncEmptyClass?.();
            if (hadFocus) input.setSelectionRange(selStart, selEnd);
            this.autoResizeMessageInput();
            return;
        }
        const frag = document.createDocumentFragment();
        skills.forEach(s => {
            const mention = document.createElement('span');
            mention.className = 'skill-mention';
            mention.contentEditable = 'false';
            mention.dataset.skillId = s.id;
            mention.title = s.description || s.id;
            // Leading "/" marks it as an invoked command — a bare name
            // read as plain text and users couldn't tell it was a skill.
            mention.textContent = `/${s.name || s.id}`;
            frag.appendChild(mention);
        });
        input.insertBefore(frag, input.firstChild);
        input.__syncEmptyClass?.();
        if (hadFocus) input.setSelectionRange(selStart, selEnd);
        this.autoResizeMessageInput();
    }

    async activateSkill(skillId, displayName) {
        // Active skills attach to a conversation — create one lazily, same
        // as file attachments do on the welcome screen.
        if (!this.currentConversationId) {
            await this.newConversation();
        }
        if (!this.currentConversationId) return;
        try {
            await tauriClient.skillsActivate(this.currentConversationId, skillId);
        } catch (e) {
            notifications.error({
                title: t('Skill not loaded'),
                description: String(e?.message || e),
            });
            return;
        }
        await this.loadActiveSkills();
        notifications.success({
            title: t('Skill loaded'),
            description: displayName || skillId,
            duration: 3000,
        });
    }

    async deactivateSkill(skillId) {
        if (this.currentConversationId) {
            try {
                await tauriClient.skillsDeactivate(this.currentConversationId, skillId);
            } catch (e) {
                console.warn('[Skills] deactivate failed:', e);
            }
        }
        this.activeSkills = (this.activeSkills || []).filter(s => s.id !== skillId);
        this.renderSkillChips();
    }

    // Slash menu: "/" at a word boundary opens a skill picker. Returns the
    // {start,end,query} span of the "/query" token, or null.
    skillSlashContext() {
        const input = document.getElementById('message-input');
        if (!input) return null;
        const pos = input.selectionStart ?? input.value.length;
        const before = input.value.slice(0, pos);
        const m = before.match(/(?:^|\s)\/([\w\-/]*)$/);
        if (!m) return null;
        const query = m[1];
        return { start: pos - query.length - 1, end: pos, query };
    }

    skillMenuOpen() {
        const menu = document.getElementById('skill-menu');
        return !!menu && !menu.classList.contains('hidden');
    }

    async skillCatalog() {
        // An empty snapshot is never cached for long: on first run the
        // skills channel may still be installing when the "/" menu first
        // opens, and a cached [] would stick until a page reload.
        const now = Date.now();
        const stale = !this._skillCatalog
            || (this._skillCatalog.length === 0
                && now - (this._skillCatalogAt || 0) > 10000);
        if (stale) {
            try {
                this._skillCatalog = await tauriClient.skillsList() || [];
                this._skillCatalogAt = now;
            } catch (e) {
                this._skillCatalog = this._skillCatalog || [];
            }
        }
        return this._skillCatalog;
    }

    async updateSkillMenu() {
        const menu = document.getElementById('skill-menu');
        if (!menu) return;
        const ctx = this.skillSlashContext();
        if (!ctx) {
            this.hideSkillMenu();
            return;
        }
        const catalog = await this.skillCatalog();
        const q = ctx.query.toLowerCase();
        const enabled = catalog.filter(s => s.enabled !== false);
        const matches = enabled
            .filter(s => !q
                || s.id.toLowerCase().includes(q)
                || (s.name || '').toLowerCase().includes(q)
                || (s.description || '').toLowerCase().includes(q))
            .sort((a, b) => {
                // Prefix matches on id first, then name order.
                const ap = a.id.toLowerCase().startsWith(q) ? 0 : 1;
                const bp = b.id.toLowerCase().startsWith(q) ? 0 : 1;
                return ap - bp || a.id.localeCompare(b.id);
            })
            .slice(0, 8);
        this._skillMenuItems = matches;
        this._skillMenuIndex = matches.length ? 0 : -1;
        if (!matches.length) {
            this.hideSkillMenu();
            return;
        }
        menu.innerHTML = matches.map((s, i) => `
            <div class="skill-menu-item ${i === this._skillMenuIndex ? 'active' : ''}" data-skill-id="${this.escapeHtml(s.id)}">
                <span class="skill-menu-cmd">/${this.escapeHtml(s.id)}</span>
                <span class="skill-menu-kind">${s.kind === 'core' ? 'core' : s.kind === 'sub' ? 'sub' : 'skill'}</span>
                <span class="skill-menu-desc">${this.escapeHtml((s.description || '').slice(0, 90))}</span>
            </div>`).join('');
        menu.classList.remove('hidden');
        menu.querySelectorAll('.skill-menu-item').forEach(el => {
            el.addEventListener('mousedown', (e) => {
                e.preventDefault(); // keep textarea focus
                this.selectSkillMenuItem(el.dataset.skillId);
            });
        });
    }

    hideSkillMenu() {
        const menu = document.getElementById('skill-menu');
        if (menu) menu.classList.add('hidden');
        this._skillMenuItems = [];
        this._skillMenuIndex = -1;
    }

    async selectSkillMenuItem(skillId) {
        const input = document.getElementById('message-input');
        const ctx = this.skillSlashContext();
        const catalog = await this.skillCatalog();
        const skill = catalog.find(s => s.id === skillId);
        if (input && ctx) {
            // Remove the "/query" token, keep the rest of the draft.
            // "… /cmd …" would leave a doubled space — collapse it.
            const before = input.value.slice(0, ctx.start);
            let after = input.value.slice(ctx.end);
            if (/\s$/.test(before) && /^\s/.test(after)) after = after.replace(/^\s/, '');
            input.value = before + after;
            input.focus();
            input.selectionStart = input.selectionEnd = ctx.start;
            this.autoResizeMessageInput();
            this.updateSendButtonState();
        }
        this.hideSkillMenu();
        if (skill) {
            await this.activateSkill(skill.id, skill.name || skill.id);
        }
    }

    skillMenuKeydown(e) {
        if (!this.skillMenuOpen()) return false;
        const items = this._skillMenuItems || [];
        if (e.key === 'ArrowDown') {
            e.preventDefault();
            this._skillMenuIndex = Math.min(this._skillMenuIndex + 1, items.length - 1);
            this.renderSkillMenuHighlight();
            return true;
        }
        if (e.key === 'ArrowUp') {
            e.preventDefault();
            this._skillMenuIndex = Math.max(this._skillMenuIndex - 1, 0);
            this.renderSkillMenuHighlight();
            return true;
        }
        if (e.key === 'Enter' || e.key === 'Tab') {
            e.preventDefault();
            const item = items[this._skillMenuIndex];
            if (item) this.selectSkillMenuItem(item.id);
            return true;
        }
        if (e.key === 'Escape') {
            e.preventDefault();
            this.hideSkillMenu();
            return true;
        }
        return false;
    }

    renderSkillMenuHighlight() {
        const menu = document.getElementById('skill-menu');
        if (!menu) return;
        menu.querySelectorAll('.skill-menu-item').forEach((el, i) => {
            el.classList.toggle('active', i === this._skillMenuIndex);
        });
    }

}
