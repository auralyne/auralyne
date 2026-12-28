// AuralyneApp — Welcome screen, greeting, markdown/highlight setup.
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
export class WelcomeMethods {
    updateWelcomeScreen() {
        console.log('[FLOW] ENTER updateWelcomeScreen');
        
        const welcomeScreen = document.getElementById('welcome-screen');
        const conversationLayout = document.getElementById('conversation-layout');
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        const welcomeInputContainer = document.querySelector('.welcome-input-container');
        const conversationInputContainer = document.querySelector('.conversation-input-container');
        
        // Decision variables
        const hasActiveConversation = this.currentConversationId !== null;
        const messagesCount = this.messages.length;
        const isEmptyConversation = hasActiveConversation && messagesCount === 0;
        
        console.log('[STATE DECISION] updateWelcomeScreen');
        console.log('  currentConversationId:', this.currentConversationId);
        console.log('  messages.length:', messagesCount);
        console.log('  hasActiveConversation:', hasActiveConversation);
        console.log('  isEmptyConversation:', isEmptyConversation);
        console.log('  condition: !this.currentConversationId || this.messages.length === 0');
        console.log('  condition result:', !this.currentConversationId || this.messages.length === 0);
        
        this.debugChatState('updateWelcomeScreen BEFORE');
        
        // Show welcome screen when no conversation OR when conversation is empty
        if (!this.currentConversationId || this.messages.length === 0) {
            console.log('[STATE DECISION] → WELCOME BRANCH');
            
            if (chatArea) {
                console.log('[CLASS MUTATION] chat-area BEFORE:', chatArea.className);
                chatArea.classList.remove('conversation-state');
                chatArea.classList.add('welcome-state');
                console.log('[CLASS MUTATION] chat-area AFTER:', chatArea.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            if (welcomeScreen) {
                console.log('[CLASS MUTATION] welcome-screen BEFORE:', welcomeScreen.className);
                // Remove fading-out: its animation ends at opacity 0 (forwards)
                // and would keep the welcome screen invisible on next use.
                welcomeScreen.classList.remove('fading-out');
                welcomeScreen.classList.add('active');
                console.log('[CLASS MUTATION] welcome-screen AFTER:', welcomeScreen.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            if (conversationLayout) {
                console.log('[CLASS MUTATION] conversation-layout BEFORE:', conversationLayout.className);
                conversationLayout.classList.remove('active');
                console.log('[CLASS MUTATION] conversation-layout AFTER:', conversationLayout.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            // Move input bar to welcome screen ONLY if not already there
            if (welcomeInputContainer && inputBar && conversationInputContainer) {
                if (inputBar.parentElement !== welcomeInputContainer) {
                    console.log('[DOM MUTATION] function: updateWelcomeScreen');
                    console.log('  element: input-bar');
                    console.log('  operation: appendChild');
                    console.log('  oldParent:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                    console.log('  newParent: welcome-input-container');
                    welcomeInputContainer.appendChild(inputBar);
                    
                    console.log('[INPUT PARENT] BEFORE:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                    console.log('[INPUT PARENT] AFTER: welcome-input-container');
                    console.log('[INPUT PARENT] caller: updateWelcomeScreen()');
                } else {
                    console.log('[DOM MUTATION] input-bar already in welcome-input-container, skipping');
                }
            }
            this.applyWelcomeNavMode(true);
        } else {
            console.log('[STATE DECISION] → CONVERSATION BRANCH');
            
            if (chatArea) {
                console.log('[CLASS MUTATION] chat-area BEFORE:', chatArea.className);
                chatArea.classList.remove('welcome-state');
                chatArea.classList.add('conversation-state');
                console.log('[CLASS MUTATION] chat-area AFTER:', chatArea.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            if (welcomeScreen) {
                console.log('[CLASS MUTATION] welcome-screen BEFORE:', welcomeScreen.className);
                welcomeScreen.classList.remove('active');
                console.log('[CLASS MUTATION] welcome-screen AFTER:', welcomeScreen.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            if (conversationLayout) {
                console.log('[CLASS MUTATION] conversation-layout BEFORE:', conversationLayout.className);
                conversationLayout.classList.add('active');
                console.log('[CLASS MUTATION] conversation-layout AFTER:', conversationLayout.className);
                console.log('[CLASS MUTATION] caller: updateWelcomeScreen()');
            }
            // Move input bar to conversation layout ONLY if not already there
            if (conversationInputContainer && inputBar && welcomeInputContainer) {
                if (inputBar.parentElement !== conversationInputContainer) {
                    console.log('[DOM MUTATION] function: updateWelcomeScreen');
                    console.log('  element: input-bar');
                    console.log('  operation: appendChild');
                    console.log('  oldParent:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                    console.log('  newParent: conversation-input-container');
                    conversationInputContainer.appendChild(inputBar);
                    
                    console.log('[INPUT PARENT] BEFORE:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                    console.log('[INPUT PARENT] AFTER: conversation-input-container');
                    console.log('[INPUT PARENT] caller: updateWelcomeScreen()');
                } else {
                    console.log('[DOM MUTATION] input-bar already in conversation-input-container, skipping');
                }
            }
            this.applyWelcomeNavMode(false);
        }
        
        this.debugChatState('updateWelcomeScreen AFTER');
        console.log('[FLOW] EXIT updateWelcomeScreen');
    }

    initWelcomeScreen() {
        this.updateWelcomeGreeting();
        this.initWelcomeChips();
    }

    updateWelcomeGreeting() {
        const greeting = document.getElementById('welcome-greeting');
        if (!greeting) return;
        const hour = new Date().getHours();
        const part = (hour < 5 || hour >= 18) ? 'evening' : (hour < 12 ? 'morning' : 'afternoon');
        const nickname = (this.userNickname || '').trim();
        const name = nickname ? nickname.charAt(0).toUpperCase() + nickname.slice(1) : '';
        const key = name ? `Good ${part} {name}.` : `Good ${part}.`;
        greeting.textContent = t(key, name ? { name } : undefined);
    }

    // The sidebar keeps the same width on every screen: the welcome page no
    // longer switches it to the slim icon rail, it uses the normal expanded
    // (or user-collapsed) mode like the chat view.
    applyWelcomeNavMode(isWelcome) {
        const sidebar = document.getElementById('sidebar');
        if (!sidebar) return;
        sidebar.classList.remove('rail', 'panel-open', 'panel-animated');
        // Folded is the default; only an explicit 'false' keeps it open.
        if (localStorage.getItem('sidebarCollapsed') !== 'false') {
            sidebar.classList.add('collapsed');
        } else {
            sidebar.classList.remove('collapsed');
        }
    }

    initWelcomeChips() {
        document.querySelectorAll('.welcome-chip').forEach(chip => {
            chip.addEventListener('click', () => {
                const input = document.getElementById('message-input');
                if (!input) return;
                input.value = chip.dataset.prompt || '';
                input.dispatchEvent(new Event('input', { bubbles: true }));
                input.focus();
            });
        });
    }

    configureMarked() {
        // Configure marked with highlight.js
        marked.setOptions({
            highlight: function(code, lang) {
                if (lang && hljs.getLanguage(lang)) {
                    try {
                        return hljs.highlight(code, { language: lang }).value;
                    } catch (err) {
                        console.error('Highlight.js error:', err);
                        return code;
                    }
                }
                return hljs.highlightAuto(code).value;
            },
            langPrefix: 'language-',
            breaks: false,  // Disable breaks to prevent excessive spacing from single line breaks
            gfm: true
        });
        
        console.log('[MARKED] Highlight.js configured');
    }

    getHighlightColor(className) {
        const colors = {
            'hljs-comment': '#8b949e',
            'hljs-punctuation': '#8b949e',
            'hljs-tag': '#8b949e',
            'hljs-name': '#ffa657',
            'hljs-strong': '#ffa657',
            'hljs-quote': '#ffa657',
            'hljs-template-variable': '#ffa657',
            'hljs-variable': '#ffa657',
            'hljs-title': '#79c0ff',
            'hljs-type': '#79c0ff',
            'hljs-symbol': '#79c0ff',
            'hljs-bullet': '#79c0ff',
            'hljs-subst': '#79c0ff',
            'hljs-literal': '#79c0ff',
            'hljs-number': '#79c0ff',
            'hljs-keyword': '#ff7b72',
            'hljs-selector-tag': '#ff7b72',
            'hljs-built_in': '#ff7b72',
            'hljs-string': '#a5d6ff',
            'hljs-doctag': '#a5d6ff',
            'hljs-attr': '#ffa657',
            'hljs-selector-attr': '#ffa657',
            'hljs-selector-pseudo': '#ffa657',
            'hljs-selector-id': '#79c0ff',
            'hljs-class': '#ffa657',
            'hljs-selector-class': '#ffa657',
            'hljs-regexp': '#a5d6ff',
            'hljs-link': '#a5d6ff',
            'hljs-meta': '#79c0ff',
            'hljs-function': '#d2a8ff',
            'hljs-params': '#c9d1d9'
        };
        return colors[className] || null;
    }

    // Resolve the highlight.js language for a code block: explicit
    // `language-xxx` class first, then content heuristics, then aliases.
    // Pure function of (code, rawLang) so it can be cached during
    // streaming — `rawLang` is the class suffix WITHOUT 'language-'.
    _resolveCodeLang(code, rawLang) {
        let lang = rawLang || null;

        if (!lang) {
            if (code.includes('def ') || code.includes('import ') || code.includes('print(') || code.includes('class ')) {
                lang = 'python';
            } else if (code.includes('function ') || code.includes('const ') || code.includes('let ') || code.includes('=>')) {
                lang = 'javascript';
            } else if (code.includes('fn ') || code.includes('impl ') || code.includes('struct ')) {
                lang = 'rust';
            } else if (code.includes('<!DOCTYPE') || code.includes('<html') || code.includes('<div')) {
                lang = 'xml';
            } else {
                lang = 'plaintext';
            }
        }

        const langMap = {
            'js': 'javascript',
            'ts': 'typescript',
            'py': 'python',
            'rs': 'rust',
            'c': 'c',
            'cpp': 'cpp',
            'sh': 'bash',
            'shell': 'bash',
            'yaml': 'yaml',
            'yml': 'yaml',
            'xml': 'xml',
            'html': 'xml',
            'svg': 'xml'
        };

        return langMap[lang] || lang;
    }

    // Highlight `code` text for `lang`; returns HTML or null on failure.
    _highlightCodeHtml(code, lang) {
        if (hljs.getLanguage(lang)) {
            return hljs.highlight(code, { language: lang }).value;
        }
        // Unknown/auto language: highlightAuto is the DOM-free
        // equivalent of hljs.highlightElement's detection path.
        try {
            return hljs.highlightAuto(code).value;
        } catch (_) {
            return null;
        }
    }

    highlightCodeElement(block) {
        try {
            const code = block.textContent;
            const langClass = Array.from(block.classList).find(cls => cls.startsWith('language-'));
            const lang = this._resolveCodeLang(code, langClass ? langClass.replace('language-', '') : null);

            // Add the language class
            block.className = `language-${lang}`;

            const html = this._highlightCodeHtml(code, lang);
            if (html !== null) {
                block.innerHTML = html;
            }
            block.dataset.hljsDone = '1';
        } catch (err) {
            console.error('[HIGHLIGHT] Error:', err);
        }
    }

    // Live highlighting while a message streams. The markdown DOM is
    // rebuilt on every flush so `hljsDone` flags cannot persist — instead
    // we cache highlighted HTML keyed by (lang, code text) on the
    // container: unchanged blocks cost only a Map lookup, and only the
    // still-growing last block is re-parsed. Throttled to ~8/s and
    // capped at 64KB of code so huge streams defer to the final pass.
    highlightStreamingBlocks(container) {
        const now = performance.now();
        if (now - (container._hljsStreamAt || 0) < 120) return;
        container._hljsStreamAt = now;

        const blocks = container.querySelectorAll('pre code');
        if (!blocks.length) return;

        let cache = container._hljsStreamCache;
        if (!cache) cache = container._hljsStreamCache = new Map();

        let total = 0;
        for (const block of blocks) {
            const code = block.textContent || '';
            total += code.length;
            if (total > 65536) {
                container._hljsStreamCache = null;
                return;
            }
            const langClass = Array.from(block.classList).find(cls => cls.startsWith('language-'));
            const lang = this._resolveCodeLang(code, langClass ? langClass.replace('language-', '') : null);
            const key = lang + '' + code;
            let html = cache.get(key);
            if (html === undefined) {
                html = this._highlightCodeHtml(code, lang);
                if (cache.size > 256) cache.clear();
                cache.set(key, html);
            }
            if (html !== null) {
                block.className = `language-${lang}`;
                block.innerHTML = html;
                block.dataset.hljsDone = '1';
            }
        }
    }

    applySyntaxHighlighting(container) {
        container.querySelectorAll('pre code').forEach((block) => {
            if (!block.dataset.hljsDone) {
                this.highlightCodeElement(block);
            }
        });
    }

    // Wrap each <pre> in a .code-block container with a header bar showing
    // the language and a copy button. Idempotent: already-wrapped blocks and
    // already-highlighted code are skipped. `highlight=false` is used during
    // streaming (the DOM is rebuilt per chunk anyway; highlighting runs once
    // when generation completes).
    enhanceCodeBlocks(container, highlight = true) {
        container.querySelectorAll('pre').forEach((pre) => {
            const codeEl = pre.querySelector('code');
            // Highlight BEFORE the already-wrapped early return: streaming
            // wraps <pre> in .code-block on every chunk without highlighting,
            // so the generation-end pass must still reach those blocks or
            // streamed code would never get syntax colors.
            if (highlight && codeEl && !codeEl.dataset.hljsDone) {
                this.highlightCodeElement(codeEl);
            }
            if (pre.parentElement && pre.parentElement.classList.contains('code-block')) return;

            const langClass = codeEl
                ? Array.from(codeEl.classList).find(cls => cls.startsWith('language-'))
                : null;
            const lang = langClass ? langClass.replace('language-', '') : '';

            const wrap = document.createElement('div');
            wrap.className = 'code-block';

            const header = document.createElement('div');
            header.className = 'code-block-header';

            const langLabel = document.createElement('span');
            langLabel.className = 'code-lang';
            langLabel.textContent = lang || 'text';

            const copyBtn = document.createElement('button');
            copyBtn.className = 'code-copy-btn';
            copyBtn.type = 'button';
            copyBtn.textContent = t('Copy');
            copyBtn.title = t('Copy code');
            copyBtn.addEventListener('click', () => {
                const text = codeEl ? codeEl.textContent : pre.textContent;
                navigator.clipboard.writeText(text).then(() => {
                    copyBtn.textContent = t('Copied');
                    setTimeout(() => { copyBtn.textContent = t('Copy'); }, 1500);
                });
            });

            header.appendChild(langLabel);
            header.appendChild(copyBtn);

            pre.parentNode.insertBefore(wrap, pre);
            wrap.appendChild(header);
            wrap.appendChild(pre);
        });
    }
    
}
