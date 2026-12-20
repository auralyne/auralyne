// AuralyneApp — Composer sheets: attach, tools, autonomy.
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
import auralyneLogo from '../assets/auralyne-logo.png';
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
// Tool groups that can never be disabled (mirrors ALWAYS_ENABLED in
// src-tauri/src/tool_prefs.rs): project memory and system info are core
// assistant capabilities.
const TOOL_GROUPS_LOCKED = new Set(['memory', 'system']);

export class SheetsMethods {
    composerPanelEl() {
        return document.getElementById('composer-panel');
    }

    // ------------------------------------------------------------------
    // Input sheet manager — ONE floating panel above the input bar.
    // User-opened menus: 'attach' | 'model' | 'tools' | 'autonomy' | 'thinking' (this._composerKind).
    // Pending ask_user / approval widgets always take precedence: they
    // are mandatory interactions, so they replace whatever menu is open
    // and the menu reappears once they are answered.
    // ------------------------------------------------------------------

    _initComposerSheet() {
        if (this._sheetInitialized) return;
        this._sheetInitialized = true;
        const panel = this.composerPanelEl();
        if (!panel) return;
        const scroll = panel.querySelector('.composer-sheet-scroll');
        // Embed the existing pickers inside the sheet's scroll area once —
        // their inner logic (model list, mode options, autonomy levels,
        // thinking toggle) is preserved untouched.
        for (const id of ['model-picker-popover', 'thinking-effort-popover']) {
            const pop = document.getElementById(id);
            if (pop && scroll) scroll.appendChild(pop);
        }
    }

    openUserSheet(kind) {
        this._composerKind = kind;
        this.renderComposerPanel();
    }

    closeUserSheet() {
        this._composerKind = null;
        // Re-fetch tool/MCP state on next open so toggles reflect
        // changes made elsewhere (settings, another window).
        this._toolsSheetLoaded = false;
        ['model-picker-trigger', 'thinking-effort-trigger', 'tools-trigger', 'autonomy-trigger']
            .forEach(id => document.getElementById(id)?.setAttribute('aria-expanded', 'false'));
        this.renderComposerPanel();
    }

    toggleUserSheet(kind) {
        const panel = this.composerPanelEl();
        const sheetShowingThis = !panel.classList.contains('hidden')
            && this._composerKind === kind;
        if (sheetShowingThis) {
            this.closeUserSheet();
        } else {
            this.openUserSheet(kind);
        }
    }

    // Attach menu: ChatGPT-style rows (icon + title + description).
    // Built once — the same DOM node is re-appended on every render so
    // listeners survive.
    buildAttachSheet() {
        if (this._attachSheetContent) return this._attachSheetContent;
        const menu = document.createElement('div');
        menu.className = 'sheet-menu';

        const mkItem = (id, icon, title, desc) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'sheet-item';
            btn.id = id;
            btn.innerHTML =
                `<span class="sheet-item-icon">${icon}</span>` +
                `<span class="sheet-item-text">` +
                `<span class="sheet-item-title">${title}</span>` +
                `<span class="sheet-item-desc">${desc}</span>` +
                `</span>`;
            return btn;
        };

        const fileIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>';
        const folderIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>';

        const storeIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 2L3 6v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6l-3-4z"/><line x1="3" y1="6" x2="21" y2="6"/><path d="M16 10a4 4 0 0 1-8 0"/></svg>';

        menu.appendChild(mkItem('attach-file-btn', fileIcon,
            'Photos & files', 'Upload files from your device'));
        menu.appendChild(mkItem('attach-folder-btn', folderIcon,
            'Folder', 'Attach a whole project folder'));
        menu.appendChild(mkItem('attach-marketplace-btn', storeIcon,
            'Marketplace', 'Browse and install models'));

        menu.querySelector('#attach-marketplace-btn').addEventListener('click', () => {
            this.closeUserSheet();
            if (typeof marketplacePanel !== 'undefined' && marketplacePanel.open) {
                marketplacePanel.open();
            }
        });

        menu.querySelector('#attach-file-btn').addEventListener('click', () => {
            this.closeUserSheet();
            this.handleFileUpload();
        });
        menu.querySelector('#attach-folder-btn').addEventListener('click', () => {
            this.closeUserSheet();
            this.handleFolderUpload();
        });

        this._attachSheetContent = menu;
        return menu;
    }

    // Tools sheet: two collapsible categories — built-in tool groups and
    // MCP connectors. Each category head carries a master toggle that
    // enables/disables everything inside, even while collapsed.
    // State lives in the backend (tool_prefs.json / connector.enabled)
    // and applies at inference time — no restart.
    buildToolsSheet() {
        if (!this._toolsSheetEl) {
            const wrap = document.createElement('div');
            wrap.className = 'tools-sheet';
            wrap.innerHTML = `
                <div class="tools-cat" data-cat="tools">
                    <div class="tool-group-row tools-cat-head" data-cat-head="tools">
                        <div class="tool-group-text">
                            <span class="sheet-item-title" data-i18n>Tools</span>
                            <span class="sheet-item-desc" data-i18n>Built-in capabilities the assistant can use</span>
                        </div>
                        <span class="tools-cat-chevron" aria-hidden="true">›</span>
                        <label class="sheet-toggle tools-cat-toggle">
                            <input type="checkbox">
                            <span class="sheet-toggle-slider"></span>
                        </label>
                    </div>
                    <div class="tools-cat-body" data-cat-body="tools"></div>
                </div>
                <div class="tools-cat" data-cat="mcp">
                    <div class="tool-group-row tools-cat-head" data-cat-head="mcp">
                        <div class="tool-group-text">
                            <span class="sheet-item-title" data-i18n>MCP connectors</span>
                            <span class="sheet-item-desc" data-i18n>External tool servers</span>
                        </div>
                        <span class="tools-cat-chevron" aria-hidden="true">›</span>
                        <label class="sheet-toggle tools-cat-toggle">
                            <input type="checkbox">
                            <span class="sheet-toggle-slider"></span>
                        </label>
                    </div>
                    <div class="tools-cat-body" data-cat-body="mcp"></div>
                </div>`;
            applyStaticI18n(wrap);
            this._toolsCatsOpen = { tools: false, mcp: false };
            wrap.querySelectorAll('[data-cat-head]').forEach(head => {
                const cat = head.dataset.catHead;
                head.addEventListener('click', (e) => {
                    if (e.target.closest('.sheet-toggle')) return;
                    this._toolsCatsOpen[cat] = !this._toolsCatsOpen[cat];
                    this._applyToolsCatState(cat);
                });
            });
            wrap.querySelectorAll('.tools-cat-toggle input').forEach(input => {
                input.addEventListener('change', () => {
                    const cat = input.closest('.tools-cat').dataset.cat;
                    this._setToolsCatAll(cat, input.checked);
                });
            });
            this._toolsSheetEl = wrap;
            this._toolsSheetLoaded = false;
        }
        if (!this._toolsSheetLoaded) {
            this._toolsSheetLoaded = true;
            this.refreshToolsSheet();
        }
        return this._toolsSheetEl;
    }

    _applyToolsCatState(cat) {
        const wrap = this._toolsSheetEl;
        if (!wrap) return;
        const open = !!(this._toolsCatsOpen && this._toolsCatsOpen[cat]);
        const catEl = wrap.querySelector(`.tools-cat[data-cat="${cat}"]`);
        if (!catEl) return;
        catEl.classList.toggle('open', open);
        catEl.querySelector('.tools-cat-body')?.classList.toggle('hidden', !open);
    }

    // Master toggle state: checked when every child is on, indeterminate
    // on a mix, disabled when the category is empty.
    _syncToolsCatMaster(cat) {
        const wrap = this._toolsSheetEl;
        if (!wrap) return;
        const catEl = wrap.querySelector(`.tools-cat[data-cat="${cat}"]`);
        const input = catEl?.querySelector('.tools-cat-toggle input');
        const body = catEl?.querySelector('.tools-cat-body');
        if (!input || !body) return;
        const boxes = [...body.querySelectorAll('input[type="checkbox"]')];
        input.disabled = boxes.length === 0;
        const on = boxes.filter(b => b.checked).length;
        input.checked = boxes.length > 0 && on === boxes.length;
        input.indeterminate = on > 0 && on < boxes.length;
    }

    // Enable/disable every tool group or every MCP connector at once.
    // Locked groups (memory, system) are always on and skipped.
    async _setToolsCatAll(cat, on) {
        const ids = (cat === 'tools' ? (this._toolGroupIds || []) : (this._mcpConnectorIds || []))
            .filter(id => !(cat === 'tools' && TOOL_GROUPS_LOCKED.has(id)));
        const body = this._toolsSheetEl
            ?.querySelector(`.tools-cat[data-cat="${cat}"] .tools-cat-body`);
        await Promise.all(ids.map(id => (cat === 'tools'
            ? tauriClient.setToolGroupEnabled(id, on)
            : tauriClient.setMcpConnectorEnabled(id, on)
        ).catch(e => console.warn('[Tools] Bulk toggle failed:', e))));
        // Locked rows keep their disabled checkbox — only touch the rest.
        body?.querySelectorAll('input[type="checkbox"]:not(:disabled)')
            .forEach(b => { b.checked = on; });
        this._syncToolsCatMaster(cat);
    }

    async refreshToolsSheet() {
        const wrap = this._toolsSheetEl;
        if (!wrap) return;
        const groupsEl = wrap.querySelector('[data-cat-body="tools"]');
        const mcpEl = wrap.querySelector('[data-cat-body="mcp"]');
        if (!groupsEl) return;
        try {
            const [groups, connectors] = await Promise.all([
                tauriClient.getToolGroups(),
                tauriClient.getMcpConnectors().catch(() => []),
            ]);
            // Sheet may have closed or re-rendered while requests flew.
            if (!wrap.isConnected) return;

            // Most useful groups first — the order is the recommendation.
            const groupMeta = {
                files_read: ['Read files', 'Browse and read project files'],
                files_write: ['Write & edit files', 'Create, modify and delete files'],
                terminal: ['Terminal', 'Run commands, builds and tests'],
                web: ['Web access', 'Search and read web pages'],
                memory: ['Project memory', 'Recall past conversations'],
                paste: ['Paste vault', 'Read large pasted documents'],
                skills: ['Skills', 'Load skill instructions'],
                mcp: ['MCP tools', 'Discover and call MCP tools'],
                system: ['System', 'System info and questions'],
            };
            groupsEl.innerHTML = '';
            const ordered = [...(groups || [])].sort((a, b) => {
                const order = Object.keys(groupMeta);
                return order.indexOf(a.id) - order.indexOf(b.id);
            });
            this._toolGroupIds = ordered.map(g => g.id);
            for (const g of ordered) {
                const meta = groupMeta[g.id] || [g.id, ''];
                const locked = TOOL_GROUPS_LOCKED.has(g.id);
                groupsEl.appendChild(this._toolToggleRow(
                    `tool-group-${g.id}`,
                    t(meta[0]),
                    t(meta[1]) + (locked ? ' — ' + t('always on') : ''),
                    g.enabled !== false,
                    async (on) => {
                        await tauriClient.setToolGroupEnabled(g.id, on);
                    },
                    locked
                ));
            }

            if (mcpEl) {
                mcpEl.innerHTML = '';
                const list = connectors || [];
                this._mcpConnectorIds = list.map(c => c.id);
                for (const c of list) {
                    mcpEl.appendChild(this._toolToggleRow(
                        `mcp-connector-${c.id}`,
                        c.name || c.id,
                        '',
                        c.enabled !== false,
                        async (on) => {
                            await tauriClient.setMcpConnectorEnabled(c.id, on);
                        }
                    ));
                }
            }

            this._syncToolsCatMaster('tools');
            this._syncToolsCatMaster('mcp');
            this._applyToolsCatState('tools');
            this._applyToolsCatState('mcp');
        } catch (e) {
            console.warn('[Tools] Failed to load tool preferences:', e);
        }
    }

    _toolToggleRow(id, label, desc, enabled, onToggle, locked = false) {
        const row = document.createElement('div');
        row.className = 'tool-group-row';
        row.dataset.toolRow = id;
        const text = document.createElement('div');
        text.className = 'tool-group-text';
        const title = document.createElement('span');
        title.className = 'sheet-item-title';
        title.textContent = label;
        text.appendChild(title);
        if (desc) {
            const d = document.createElement('span');
            d.className = 'sheet-item-desc';
            d.textContent = desc;
            text.appendChild(d);
        }
        const toggle = document.createElement('label');
        toggle.className = 'sheet-toggle';
        const input = document.createElement('input');
        input.type = 'checkbox';
        input.checked = locked ? true : !!enabled;
        if (locked) input.disabled = true;
        const slider = document.createElement('span');
        slider.className = 'sheet-toggle-slider';
        toggle.appendChild(input);
        toggle.appendChild(slider);
        if (locked) row.classList.add('is-locked');
        const apply = async () => {
            input.disabled = true;
            try {
                await onToggle(input.checked);
            } catch (e) {
                input.checked = !input.checked;
                console.warn('[Tools] Toggle failed:', e);
            } finally {
                input.disabled = locked;
                // Row clicks bypass the native 'change' event — refresh the
                // category master toggle (all / none / mixed) either way.
                const body = row.closest('[data-cat-body]');
                if (body) this._syncToolsCatMaster(body.dataset.catBody);
            }
        };
        input.addEventListener('change', apply);
        row.addEventListener('click', (e) => {
            if (locked || e.target === input || e.target === slider) return;
            input.checked = !input.checked;
            apply();
        });
        row.appendChild(text);
        row.appendChild(toggle);
        return row;
    }

    // Autonomy sheet: Smart / Ask / Bypass — the icon-only button to the
    // right of send. Reuses the .permission-level option styles.
    buildAutonomySheet() {
        // Mark the selection on THIS menu's buttons: the sheet node is
        // detached between renders, so the global applyPermissionLevelUI()
        // query finds nothing and the current mode would never show.
        const markSelection = (menu) => {
            menu.querySelectorAll('.permission-level').forEach(el => {
                el.classList.toggle('selected', el.dataset.level === this.permissionLevel);
            });
        };
        this.applyPermissionLevelUI();
        if (this._autonomySheetContent) {
            markSelection(this._autonomySheetContent);
            return this._autonomySheetContent;
        }
        const menu = document.createElement('div');
        menu.className = 'sheet-menu';
        menu.innerHTML = `
            <div class="permission-level-header" data-i18n>Autonomy</div>
            <div class="permission-level-list">
                <button type="button" class="permission-level" data-level="standard">
                    <span class="permission-level-name" data-i18n>Smart</span>
                    <span class="permission-level-desc" data-i18n>Acts on its own, asks only for sensitive actions</span>
                </button>
                <button type="button" class="permission-level" data-level="ask">
                    <span class="permission-level-name" data-i18n>Ask</span>
                    <span class="permission-level-desc" data-i18n>Asks before everything except reading files</span>
                </button>
                <button type="button" class="permission-level" data-level="bypass">
                    <span class="permission-level-name" data-i18n>Bypass</span>
                    <span class="permission-level-desc" data-i18n>Full autonomy — never asks</span>
                </button>
            </div>
            <div class="permission-level-note" data-i18n>Controls how much the assistant can do without asking. Applies from the next message.</div>`;
        applyStaticI18n(menu);
        markSelection(menu);
        menu.querySelectorAll('.permission-level').forEach(btn => {
            btn.addEventListener('click', () => {
                this.selectPermissionLevel(btn.dataset.level);
                markSelection(menu);
                this.closeUserSheet();
                document.getElementById('autonomy-trigger')
                    ?.setAttribute('aria-expanded', 'false');
            });
        });
        this._autonomySheetContent = menu;
        return menu;
    }

    // Kept for the post-upload call sites.
    toggleAttachSheet() { this.toggleUserSheet('attach'); }
    closeAttachSheet() {
        if (this._composerKind === 'attach') this.closeUserSheet();
    }

    lastAssistantContentDiv() {
        const messagesContent = document.getElementById('messages-content')
            || document.getElementById('messages-container');
        if (!messagesContent) return null;
        let contentDiv = messagesContent.querySelector(
            '.message.assistant:last-child .message-content'
        );
        if (!contentDiv) {
            this.addMessageToUI('assistant', '');
            contentDiv = messagesContent.querySelector(
                '.message.assistant:last-child .message-content'
            );
        }
        return contentDiv;
    }

    // (Re)build the sheet: pending widgets first (mandatory), then the
    // user-opened menu, then the embedded pickers. Hides when empty.
}
