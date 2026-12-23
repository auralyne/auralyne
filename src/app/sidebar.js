// AuralyneApp — Custom scrollbar and sidebar navigation.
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
export class SidebarMethods {
    initCustomScrollbar() {
        const messagesContainer = document.getElementById('messages-container');
        const customScrollbar = document.getElementById('custom-scrollbar');
        const customScrollbarThumb = document.getElementById('custom-scrollbar-thumb');
        
        if (!messagesContainer || !customScrollbar || !customScrollbarThumb) {
            return;
        }
        
        // Track if user is manually scrolling
        let isUserScrolling = false;
        let userScrollTimeout = null;
        // The thumb auto-hides: only shown while hovering the messages area
        // or actively scrolling, so it never sits as a permanent strip over
        // the botanical leaves at the window's right edge.
        let messagesHovered = false;
        
        // Update thumb height and position based on scroll
        const updateScrollbar = () => {
            const containerHeight = messagesContainer.clientHeight;
            const scrollHeight = messagesContainer.scrollHeight;
            const scrollTop = messagesContainer.scrollTop;
            
            // Calculate thumb height (proportional to visible content)
            const thumbHeight = Math.max(30, (containerHeight / scrollHeight) * customScrollbar.clientHeight);
            customScrollbarThumb.style.height = thumbHeight + 'px';
            
            // Calculate thumb position
            const scrollRatio = scrollTop / (scrollHeight - containerHeight);
            const maxThumbTop = customScrollbar.clientHeight - thumbHeight;
            const thumbTop = scrollRatio * maxThumbTop;
            customScrollbarThumb.style.top = thumbTop + 'px';
            
            // Show/hide thumb: only when scrollable AND (hovering messages
            // or recently scrolling) - keeps the right edge clean.
            const isScrollable = scrollHeight > containerHeight;
            const thumbVisible = isScrollable && (messagesHovered || isUserScrolling);
            customScrollbarThumb.style.opacity = thumbVisible ? '1' : '0';
            customScrollbar.style.pointerEvents = isScrollable ? 'auto' : 'none';
        };
        
        // Initial update
        updateScrollbar();
        
        // Hover on the messages area reveals the thumb
        messagesContainer.addEventListener('mouseenter', () => {
            messagesHovered = true;
            updateScrollbar();
        });
        messagesContainer.addEventListener('mouseleave', () => {
            messagesHovered = false;
            updateScrollbar();
        });
        
        // Update on scroll
        messagesContainer.addEventListener('scroll', () => {
            isUserScrolling = true;
            clearTimeout(userScrollTimeout);
            userScrollTimeout = setTimeout(() => {
                isUserScrolling = false;
                updateScrollbar();
            }, 400);
            updateScrollbar();
        });
        
        // Update on resize
        window.addEventListener('resize', updateScrollbar);
        
        // Enable thumb dragging
        let isDragging = false;
        let startY = 0;
        let startScrollTop = 0;
        
        customScrollbarThumb.addEventListener('mousedown', (e) => {
            isDragging = true;
            startY = e.clientY;
            startScrollTop = messagesContainer.scrollTop;
            customScrollbarThumb.style.transition = 'none';
            e.preventDefault();
        });
        
        document.addEventListener('mousemove', (e) => {
            if (!isDragging) return;
            
            const deltaY = e.clientY - startY;
            const scrollableHeight = messagesContainer.scrollHeight - messagesContainer.clientHeight;
            const thumbMaxTop = customScrollbar.clientHeight - customScrollbarThumb.clientHeight;
            
            const scrollDelta = (deltaY / thumbMaxTop) * scrollableHeight;
            const nextScrollTop = startScrollTop + scrollDelta;
            if (Math.abs(nextScrollTop - messagesContainer.scrollTop) > 1) {
                this._lastUserScrollIntentAt = Date.now();
                this.suspendStreamScroll();
            }
            messagesContainer.scrollTop = nextScrollTop;
        });
        
        document.addEventListener('mouseup', () => {
            if (isDragging) {
                isDragging = false;
                customScrollbarThumb.style.transition = 'background 0.2s ease';
            }
        });
        
        // Click on scrollbar track to jump to position
        customScrollbar.addEventListener('click', (e) => {
            if (e.target === customScrollbarThumb) return;
            
            const clickY = e.clientY;
            const scrollableHeight = messagesContainer.scrollHeight - messagesContainer.clientHeight;
            const thumbMaxTop = customScrollbar.clientHeight - customScrollbarThumb.clientHeight;
            
            const scrollRatio = clickY / customScrollbar.clientHeight;
            const nextScrollTop = scrollRatio * scrollableHeight;
            if (Math.abs(nextScrollTop - messagesContainer.scrollTop) > 1) {
                this._lastUserScrollIntentAt = Date.now();
                this.suspendStreamScroll();
            }
            messagesContainer.scrollTop = nextScrollTop;
        });
        
        // Expose method to check if user is near bottom
        this.isNearBottom = () => {
            const containerHeight = messagesContainer.clientHeight;
            const scrollHeight = messagesContainer.scrollHeight;
            const scrollTop = messagesContainer.scrollTop;
            const threshold = 100;
            return (scrollHeight - scrollTop - containerHeight) < threshold;
        };
        
        // Expose method to scroll to bottom if near bottom
        this.scrollToBottomIfNear = () => {
            if (this.autoScrollEnabled) {
                requestAnimationFrame(() => {
                    this._programmaticScrollTarget = messagesContainer.scrollHeight - messagesContainer.clientHeight;
                    messagesContainer.scrollTop = messagesContainer.scrollHeight;
                });
            }
        };
        
        // Expose method to force update scrollbar
        this.updateCustomScrollbar = updateScrollbar;
    }

    // Recent chat text handed to Auralyne Flow as context when the agent is
    // launched from an open conversation: last messages, bounded so the
    // task prompt stays small. Returns null when there is nothing to send.
    flowChatContext() {
        // Flow recaps ("free fall: …", "**Auralyne Flow session**" run
        // blocks) are the agent's own output — feeding them back as chat
        // context makes the brain see its previous runs as conversation
        // and confuses task boundaries. Only real user/assistant chat
        // text goes to the brain.
        const isFlowOutput = (m) => {
            const c = String(m.content || '');
            return c.startsWith('free fall:')
                || c.includes('**Auralyne Flow session**')
                || c.includes('<summary>Auralyne Flow run');
        };
        const msgs = (this.messages || []).filter(m =>
            (m.role === 'user' || m.role === 'assistant')
            && (m.content || '').trim()
            && !isFlowOutput(m)
        );
        if (!msgs.length) return null;
        const tail = msgs.slice(-12);
        const lines = [];
        let budget = 3500;
        for (let i = tail.length - 1; i >= 0 && budget > 0; i--) {
            const m = tail[i];
            const who = m.role === 'user' ? 'User' : 'Assistant';
            let text = String(m.content).replace(/\s+/g, ' ').trim();
            if (text.length > 500) text = text.slice(0, 500) + '…';
            const line = `${who}: ${text}`;
            if (line.length > budget) break;
            lines.unshift(line);
            budget -= line.length;
        }
        return lines.length ? lines.join('\n') : null;
    }

    // Sidebar navigation
    initSidebarNavigation() {
        // The composer button only exists once the extension payload is
        // actually installed — before that there is nothing to launch,
        // and the Marketplace Extensions card is the install path.
        // Polled lightly so install/uninstall reflects without a restart.
        const ffBtn = document.getElementById('freefall-button');
        const refreshFreefall = async () => {
            if (!ffBtn) return;
            try {
                const st = await tauriClient.freefallStatus();
                ffBtn.classList.toggle('hidden', !(st && st.installed));
            } catch (e) {
                ffBtn.classList.add('hidden');
            }
        };
        const armFreefall = () => {
            refreshFreefall();
            window.setInterval(refreshFreefall, 15000);
        };
        tauriClient.invoke('os_name').then(os => {
            if (os !== 'windows') { ffBtn?.classList.add('hidden'); return; }
            armFreefall();
        }).catch(() => {
            if (/Windows/i.test(navigator.userAgent)) armFreefall();
            else ffBtn?.classList.add('hidden');
        });

        // Auralyne Flow composer button: opens the agent overlay when the
        // extension is installed, otherwise deep-links to the Marketplace
        // Extensions view where the payload can be downloaded.
        document.getElementById('freefall-button')?.addEventListener('click', async () => {
            try {
                const st = await tauriClient.freefallStatus();
                if (st && st.installed) {
                    if (['provisioning', 'starting', 'running', 'paused', 'stopping'].includes(st.phase)) {
                        await tauriClient.freefallOpenOverlay();
                    } else {
                        // Opened from a chat: Flow continues THAT conversation
                        // (recap lands in it) and gets the recent messages as
                        // context so it knows what the user was discussing.
                        const convId = this.currentConversationId || null;
                        const context = convId ? this.flowChatContext() : null;
                        this._flowLaunchConvId = convId;
                        await tauriClient.freefallStart(null, convId, context);
                    }
                    return;
                }
            } catch (e) { /* fall through to marketplace */ }
            this.enterOverlayNavMode();
            marketplacePanel.openPlugins();
        });

        document.querySelectorAll('.nav-item[data-action]').forEach(btn => {
            btn.addEventListener('click', () => {
                this.handleNavAction(btn.dataset.action);
            });
        });

        // Input sheet (composer panel): one floating panel above the input
        // bar shared by the "+", model and mode buttons, plus ask_user and
        // approval widgets. See openUserSheet()/renderComposerPanel().
        const attachButton = document.getElementById('attach-button');
        attachButton?.addEventListener('click', (e) => {
            e.stopPropagation();
            this.toggleUserSheet('attach');
        });

        // Clicking outside closes the user sheet (pending ask_user /
        // approval widgets always stay visible — they need an answer).
        document.addEventListener('click', (e) => {
            const panel = this.composerPanelEl();
            if (!panel || panel.classList.contains('hidden')) return;
            if (panel.contains(e.target)) return;
            const triggers = ['attach-button', 'model-picker-trigger', 'thinking-effort-trigger', 'tools-trigger', 'autonomy-trigger'];
            if (triggers.some(id => {
                const t = document.getElementById(id);
                return t && (t === e.target || t.contains(e.target));
            })) return;
            this.closeUserSheet();
        });

        // Escape closes the user sheet; widgets requiring an answer stay.
        document.addEventListener('keydown', (e) => {
            if (e.key !== 'Escape') return;
            const panel = this.composerPanelEl();
            if (panel && !panel.classList.contains('hidden')) {
                this.closeUserSheet();
            }
        });

        // Keyboard navigation inside the sheet: ArrowUp/Down cycles the
        // visible items, Enter activates the focused one (div-based rows
        // like model/mode options are not natively clickable).
        document.addEventListener('keydown', (e) => {
            const panel = this.composerPanelEl();
            if (!panel || panel.classList.contains('hidden')) return;
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                const items = [...panel.querySelectorAll(
                    '.sheet-item, .permission-level, .model-picker-item, .tool-group-row, .mcp-connector-row'
                )].filter(el => el.offsetParent !== null);
                if (!items.length) return;
                e.preventDefault();
                const cur = items.indexOf(document.activeElement);
                const dir = e.key === 'ArrowDown' ? 1 : -1;
                const next = items[(cur + dir + items.length) % items.length];
                next.setAttribute('tabindex', '-1');
                next.focus();
            } else if (e.key === 'Enter') {
                const el = document.activeElement;
                if (el && el.closest('#composer-panel')
                    && (el.classList.contains('model-picker-item')
                        || el.classList.contains('permission-level')
                        || el.classList.contains('tool-group-row')
                        || el.classList.contains('mcp-connector-row'))) {
                    e.preventDefault();
                    el.click();
                }
            }
        });

        // Model Picker
        const modelPickerTrigger = document.getElementById('model-picker-trigger');
        const modelPickerPopover = document.getElementById('model-picker-popover');
        const currentModelName = document.getElementById('current-model-name');
        
        if (modelPickerTrigger && modelPickerPopover) {
            // Open the unified input sheet with the model list embedded.
            modelPickerTrigger.addEventListener('click', async (event) => {
                event.stopPropagation();
                if (this._composerKind === 'model') {
                    this.closeUserSheet();
                    modelPickerTrigger.setAttribute('aria-expanded', 'false');
                    return;
                }
                // Load models before opening the sheet
                await this.loadModelsForPicker();
                this.openUserSheet('model');
                modelPickerTrigger.setAttribute('aria-expanded', 'true');
            });
        }

        // Thinking effort picker — only rendered for models advertising
        // multiple reasoning_effort levels while thinking is enabled.
        const effortTrigger = document.getElementById('thinking-effort-trigger');
        if (effortTrigger) {
            effortTrigger.addEventListener('click', (event) => {
                event.stopPropagation();
                if (this._composerKind === 'thinking') {
                    this.closeUserSheet();
                    effortTrigger.setAttribute('aria-expanded', 'false');
                } else {
                    this.openUserSheet('thinking');
                    effortTrigger.setAttribute('aria-expanded', 'true');
                }
            });
            const effortList = document.getElementById('thinking-effort-list');
            effortList?.addEventListener('click', (e) => {
                const opt = e.target.closest('.thinking-effort-option');
                if (opt) this.selectThinkingEffort(opt.dataset.level);
            });
        }

        // Tools sheet — per-group builtin toggles + per-connector MCP
        // enable/disable, all applied at inference time.
        const toolsTrigger = document.getElementById('tools-trigger');
        if (toolsTrigger) {
            toolsTrigger.addEventListener('click', (event) => {
                event.stopPropagation();
                if (this._composerKind === 'tools') {
                    this.closeUserSheet();
                    toolsTrigger.setAttribute('aria-expanded', 'false');
                } else {
                    this.openUserSheet('tools');
                    toolsTrigger.setAttribute('aria-expanded', 'true');
                }
            });
        }

        // Autonomy sheet (Smart / Ask / Bypass) — icon-only button right
        // of the send button.
        const autonomyTrigger = document.getElementById('autonomy-trigger');
        if (autonomyTrigger) {
            autonomyTrigger.addEventListener('click', (event) => {
                event.stopPropagation();
                if (this._composerKind === 'autonomy') {
                    this.closeUserSheet();
                    autonomyTrigger.setAttribute('aria-expanded', 'false');
                } else {
                    this.openUserSheet('autonomy');
                    autonomyTrigger.setAttribute('aria-expanded', 'true');
                }
            });
        }
    }

}
