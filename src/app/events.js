// AuralyneApp — Global event bindings.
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
export class EventsMethods {
    bindEvents() {
        console.log('bindEvents() called');

        // #message-input is a contenteditable div (was a textarea) so
        // active skills render as green inline mentions inside the text
        // flow. Install the textarea-API shim before any listener runs.
        this._installMessageInputShim();

        // Sidebar toggle
        const sidebarToggle = document.getElementById('sidebar-toggle');
        const sidebar = document.getElementById('sidebar');
        if (sidebarToggle && sidebar) {
            sidebarToggle.addEventListener('click', () => {
                if (sidebar.classList.contains('rail')) {
                    const opening = !sidebar.classList.contains('panel-open');
                    sidebar.classList.toggle('panel-open');
                    localStorage.setItem('sidebarRailOpen', opening ? 'true' : 'false');
                    return;
                }
                sidebar.classList.toggle('collapsed');
                localStorage.setItem('sidebarCollapsed', sidebar.classList.contains('collapsed'));
            });
        }

        // Initialize sidebar navigation
        this.initSidebarNavigation();

        // Initialize message controls
        this.initMessageControls();

        // Input event listener to update send button state
        const messageInput = document.getElementById('message-input');
        if (messageInput) {
            messageInput.addEventListener('input', () => {
                this.updateSendButtonState();
                this.autoResizeMessageInput();
            });
            messageInput.addEventListener('paste', (e) => this.handleComposerPaste(e));
        }
        this.loadUserPreferences();
        // Settings panel pushes a refresh so the welcome greeting picks up
        // a newly saved nickname without an app restart.
        window.addEventListener('auralyne:settings-changed', () => {
            this.loadUserPreferences();
            this.purgeExpiredChats();
        });
        // Settings "Delete all chats" (and any bulk change) refreshes the sidebar.
        window.addEventListener('auralyne:conversations-changed', async () => {
            await this.loadConversations();
            if (this.currentConversationId && !this.conversations.some(c => c.id === this.currentConversationId)) {
                this.currentConversationId = null;
                this.messages = [];
                this.attachedFiles = [];
                this.attachedFolders = [];
                this.renderAttachedFiles();
                this.renderMessages();
                this.updateWelcomeScreen();
                this.updateWelcomeGreeting();
            }
            this.renderConversationList();
        });

        // Settings danger zone: bulk model/workspace deletion refreshes
        // the model picker and the workspace sidebar.
        window.addEventListener('auralyne:models-changed', async () => {
            modelService.discover()
                .then(ms => { this.availableModels = ms || []; })
                .catch(() => {});
            await this.loadModelsForPicker();
        });
        window.addEventListener('auralyne:workspaces-changed', async () => {
            await this.loadWorkspaces();
            this.renderConversationList();
        });

        // Background channel sync finished (startup sync or manual
        // resync): drop cached catalogs so the "/" skill menu and the
        // model lists pick up what just landed — no page reload needed.
        if (window.__TAURI__?.event?.listen) {
            window.__TAURI__.event.listen('auralyne-content-sync', (e) => {
                const ch = e.payload?.channel;
                if (ch === 'skills') {
                    this._skillCatalog = null;
                } else if (ch === 'models') {
                    modelService.discover()
                        .then(ms => { this.availableModels = ms || []; })
                        .catch(() => {});
                    this.loadModelsForPicker();
                }
            }).catch(() => {});
        }

        const messagesContainer = document.getElementById('messages-container');
        const bottomSpacerEl = document.getElementById('bottom-spacer');

        // Enable scrolling in margins
        const chatContainer = document.querySelector('.chat-container');
        if (chatContainer && messagesContainer) {
            chatContainer.addEventListener('wheel', (e) => {
                if (e.target !== messagesContainer && !messagesContainer.contains(e.target)) {
                    // Floating sheets (tools/autonomy/model pickers), the
                    // skill menu and the multiline input scroll themselves —
                    // don't hijack their wheel into the message viewport.
                    if (e.target.closest && e.target.closest('.composer-panel, .skill-menu, .message-input')) return;
                    if (e.deltaY !== 0) {
                        this.suspendStreamScroll();
                        // Wheel deltas can arrive in lines/pages on some
                        // platforms — normalize to pixels.
                        const px = e.deltaMode === 1 ? e.deltaY * 33
                            : e.deltaMode === 2 ? e.deltaY * messagesContainer.clientHeight
                            : e.deltaY;
                        this._smoothWheelScroll(messagesContainer, px);
                        this._lastUserScrollIntentAt = Date.now();
                    }
                    e.preventDefault();
                }
            }, { passive: false });
        }

        // Floating "scroll to bottom" button: visible whenever the view is
        // parked away from the end of the conversation.
        const scrollBottomBtn = document.getElementById('scroll-bottom-btn');
        if (scrollBottomBtn) {
            scrollBottomBtn.title = t('Scroll to bottom');
            scrollBottomBtn.addEventListener('click', () => {
                this.scrollToBottom();
                scrollBottomBtn.classList.add('hidden');
            });
        }

        // Content growth while parked mid-history must also reveal the
        // button — scroll events alone do not fire when only scrollHeight
        // changes (streaming, spacer updates, collapses).
        const messagesContentEl = document.getElementById('messages-content');
        if (scrollBottomBtn && messagesContainer && messagesContentEl && 'ResizeObserver' in window) {
            new ResizeObserver(() => {
                const d = messagesContainer.scrollHeight - messagesContainer.scrollTop - messagesContainer.clientHeight;
                scrollBottomBtn.classList.toggle('hidden', d <= messagesContainer.clientHeight);
            }).observe(messagesContentEl);
        }

        // Detect manual scroll on messages container
        if (messagesContainer) {
            messagesContainer.addEventListener('scroll', () => {
                const scrollTop = messagesContainer.scrollTop;
                const prevScrollTop = this._lastScrollTop;
                this._lastScrollTop = scrollTop;

                // Scrolls we triggered ourselves (stream corrections can now
                // move in both directions, anchoring) must not be mistaken
                // for manual input.
                const isProgrammatic = this._programmaticScrollTarget !== null
                    && Math.abs(scrollTop - this._programmaticScrollTarget) <= 2;
                if (isProgrammatic) this._programmaticScrollTarget = null;
                else {
                    // A scroll we did not trigger (native scrollbar drag,
                    // custom thumb, touch, scroll anchoring) — kill any
                    // in-flight margin-wheel ease-out so it cannot drag
                    // scrollTop back toward its stale target.
                    this._cancelSmoothWheel && this._cancelSmoothWheel();
                }

                const distanceToBottom = messagesContainer.scrollHeight - scrollTop - messagesContainer.clientHeight;
                this.userIsScrolling = distanceToBottom > 50;
                if (scrollBottomBtn) {
                    scrollBottomBtn.classList.toggle('hidden', distanceToBottom <= messagesContainer.clientHeight);
                }

                // Resume auto-scroll ONLY on a genuine downward scroll that
                // lands at the bottom. Two traps made the old check fire on
                // non-user events:
                //  - programmatic corrections also end near the bottom (the
                //    spacer keeps distanceToBottom ~8px);
                //  - when streamed content shrinks (working indicator hidden,
                //    thinking block collapsed), the browser clamps scrollTop
                //    DOWN, which looks like arriving at the bottom but is
                //    actually the view jumping up over the history.
                // A real "back to bottom" always means scrollTop increased.
                const movedDown = scrollTop > prevScrollTop + 1;
                // The upward-recovery latch may ONLY arm on genuine user
                // scroll intent (wheel/keys/scrollbar/touch within the last
                // ~600ms). Phantom scroll events - browser clamps when the
                // spacer shrinks, scroll anchoring, sub-pixel adjustments -
                // can also produce a small downward move landing at
                // distanceToBottom<=10 (the spacer floor keeps maxScroll at
                // scrollTop+8 all generation long), which used to arm the
                // latch and yank the view to the top of the history.
                const hasUserIntent = (Date.now() - (this._lastUserScrollIntentAt || 0)) < 600;
                // DEBUG: catch non-programmatic upward moves (browser clamp,
                // scroll anchoring) and latch arming events.
                if (!isProgrammatic && scrollTop < prevScrollTop - 1) {
                    console.log('[SCROLL-DBG] external scroll UP', {
                        from: Math.round(prevScrollTop), to: Math.round(scrollTop),
                        distBottom: Math.round(distanceToBottom),
                        generating: this.isGenerating, latch: this._streamUpRecovery
                    });
                }
                if (distanceToBottom <= 10 && movedDown && !isProgrammatic && hasUserIntent) {
                    this.autoScrollEnabled = true;
                    this.streamScrollEnabled = true;
                    // Hold the frontier on the 75% line from now on: enables
                    // the upward recovery branch in correctStreamScroll.
                    if (!this._streamUpRecovery) console.log('[SCROLL-DBG] latch ARMED', { scrollTop: Math.round(scrollTop), distBottom: Math.round(distanceToBottom) });
                    this._streamUpRecovery = true;
                } else if (distanceToBottom > 10) {
                    // Only a genuine user scroll disarms the follow. Phantom
                    // events - browser clamps when scrollHeight shrinks,
                    // scroll anchoring, our own scrollTop writes that land a
                    // few px off the recorded target - must NOT kill the
                    // auto-scroll mid-generation (that was the source of the
                    // stop/go jumping during tool phases).
                    if (!isProgrammatic && hasUserIntent) {
                        this.autoScrollEnabled = false;
                        if (scrollTop < prevScrollTop - 1) {
                            this.streamScrollEnabled = false;
                            this._streamUpRecovery = false;
                        }
                    }
                }
            });

            // Any manual wheel scroll during generation suspends the follow:
            // corrections now move in both directions and must not fight the
            // user. Resuming requires scrolling back to the bottom.
            messagesContainer.addEventListener('wheel', (e) => {
                if (e.deltaY !== 0) {
                    this._lastUserScrollIntentAt = Date.now();
                    this.suspendStreamScroll();
                    // Native scroll wins over any in-flight margin-wheel
                    // ease-out — otherwise the stale rAF target keeps
                    // dragging scrollTop back every frame.
                    this._cancelSmoothWheel && this._cancelSmoothWheel();
                }
            }, { passive: true });

            // Touch scrolling counts as user intent too.
            messagesContainer.addEventListener('touchmove', () => {
                this._lastUserScrollIntentAt = Date.now();
                this.suspendStreamScroll();
                this._cancelSmoothWheel && this._cancelSmoothWheel();
            }, { passive: true });

            // Keyboard scrolling (PageUp/PageDown, arrows, Home/End) also
            // suspends. Listened at document level since the scroll container
            // is not focusable; ignored while typing in an editable element.
            document.addEventListener('keydown', (e) => {
                if (!['PageUp', 'PageDown', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) return;
                const t = e.target;
                if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
                this._lastUserScrollIntentAt = Date.now();
                this.suspendStreamScroll();
                this._cancelSmoothWheel && this._cancelSmoothWheel();
            });

            // Native scrollbar drags (Firefox keeps one even though the
            // webkit scrollbar is hidden) emit scroll events with no wheel/
            // touch/keyboard intent. Treat presses in the right-edge strip
            // as scroll intent so the follow still yields to the user.
            messagesContainer.addEventListener('pointerdown', (e) => {
                const rect = messagesContainer.getBoundingClientRect();
                if (e.clientX >= rect.right - 20) {
                    // Record intent only: a plain click in the margin must not
                    // kill the follow - the scroll events of a real drag will.
                    this._lastUserScrollIntentAt = Date.now();
                }
            });

            // Re-plan stream scroll corrections when content height changes
            // (markdown re-render, code blocks, tables, images, KaTeX).
            const messagesContentEl = document.getElementById('messages-content');
            if (messagesContentEl && typeof ResizeObserver !== 'undefined') {
                this._streamResizeObserver = new ResizeObserver(() => {
                    this.requestStreamScroll();
                });
                this._streamResizeObserver.observe(messagesContentEl);
            }
            window.addEventListener('resize', () => {
                this.requestStreamScroll();
            });

            // Links in message content must open in the external browser,
            // never inside the app webview.
            messagesContainer.addEventListener('click', (e) => {
                const anchor = e.target.closest('a[href]');
                if (!anchor) return;
                const href = anchor.getAttribute('href') || '';
                if (!/^https?:\/\//i.test(href)) return;
                e.preventDefault();
                e.stopPropagation();
                tauriClient.openExternalUrl(href).catch(err => {
                    console.error('[LINK] Failed to open external URL:', err);
                });
            });

            // Focus input when clicking on empty areas of chat
            messagesContainer.addEventListener('click', (e) => {
                // Only focus if clicking directly on the container (not on a message or other interactive element)
                if (e.target === messagesContainer) {
                    const input = document.getElementById('message-input');
                    if (input) {
                        input.focus();
                    }
                }
            });
        }



        // Drag and drop for file attachments
        this.setupDragAndDrop();

        // Initialize other UI components
        this.initCustomScrollbar();
    }

}
