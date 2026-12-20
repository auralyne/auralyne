// Auralyne Chatbot - Simplified Frontend with Tauri Commands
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

// Tool groups that can never be disabled (mirrors ALWAYS_ENABLED in
// src-tauri/src/tool_prefs.rs): project memory and system info are core
// assistant capabilities.
const TOOL_GROUPS_LOCKED = new Set(['memory', 'system']);
hljs.registerLanguage('xml', xml);
hljs.registerLanguage('html', xml);
hljs.registerLanguage('javascript', javascript);
hljs.registerLanguage('js', javascript);
hljs.registerLanguage('typescript', javascript);
hljs.registerLanguage('python', python);
hljs.registerLanguage('py', python);
hljs.registerLanguage('rust', rust);
hljs.registerLanguage('rs', rust);
hljs.registerLanguage('css', css);
hljs.registerLanguage('bash', bash);
hljs.registerLanguage('sh', bash);
hljs.registerLanguage('shell', bash);
hljs.registerLanguage('json', json);
import { renderMarkdown, fitTables } from '../utils/markdown.js';
import { notifications } from '../ui/components/notifications/index.js';
import { formatModelDisplayName } from '../utils/modelName.js';

class AuralyneApp {
    constructor() {
        window.__auralyneApp = this; // debug/testing handle
        this.currentConversationId = null;
        this.currentModel = ''; // No default - will be loaded from backend
        this.workspaces = []; // Workspace entities (logical projects)
        this.expandedWorkspaces = new Set(); // workspace ids shown expanded
        this.editingWorkspaceId = null; // workspace being edited in the modal
        this.baseModel = ''; // No default - will be loaded from backend
        this.thinkingMode = false;
        this.savedThinkingMode = false; // Saved preference, will be validated
        this.thinkingValidationCounter = 0; // To prevent race conditions
        // Reasoning effort for models whose template supports
        // reasoning_effort. 'auto' = "standard": the backend omits the
        // kwarg and the chat template applies its own default.
        this.thinkingEffort = 'auto';
        this.thinkingEffortLevels = [];
        // False for effort-only templates (gpt-oss harmony): reasoning
        // cannot be toggled off, only its effort tuned — the effort picker
        // must stay visible even when thinkingMode is off.
        this.modelHasEnableThinking = true;
        // Picker "Vision" toggle: when false, models spawn without --mmproj
        // (text-only). Default on; persisted backend-side in user_settings.
        this.visionEnabled = localStorage.getItem('visionEnabled') !== 'false';
        // Picker "MTP" toggle: when true (default) and the loaded GGUF has
        // a NextN draft head, the server spawns with draft-mtp speculative
        // decoding. Persisted backend-side in user_settings.
        this.mtpEnabled = localStorage.getItem('mtpEnabled') !== 'false';
        this.messages = [];
        this.maxInputHeight = 400;
        this.setGenerating(false);
        // Conversation that owns the active generation. Stream events keep
        // arriving while the user browses other chats: they are buffered in
        // _genEventQueue and replayed when the user comes back, so the other
        // conversation is never polluted and nothing is lost.
        this.generationConversationId = null;
        this._genEventQueue = null;
        // Monotonic generation id: a stopped-then-resent message makes the
        // previous generation's promise resolve AFTER the new one started.
        // Its cleanup must not reset isGenerating/_genEventQueue or every
        // stream chunk of the live generation would be dropped.
        this._genSeq = 0;
        this.isSwitchingModel = false;
        this.pendingModelQueue = []; // Messages sent while the model is loading
        this.pendingAskUsers = new Map(); // ask_user request_id -> pending question
        this._composerKind = null; // 'attach' | 'model' | 'tools' | 'autonomy' | 'thinking' | null
        this.abortController = null;
        this.creatingConversation = false;

        // Model status
        this.modelStatus = 'loading'; // loading, ready, error

        // Health check interval
        this.healthCheckInterval = null;

        // Reasoning ("thinking") streams into a live tail-preview block
        // (max ~10 lines, autoscroll-locked) via thinking_chunk events;
        // reasoning_content also stays in the DB for potential future use.
        this.userIsScrolling = false;
        this.autoScrollEnabled = true; // Auto-scroll is enabled by default

        // Generation statistics
        this.generationTokens = 0;
        this.generationStartTime = null;
        this.generationEndTime = null;

        // Mode — unified "Agent": full tool access, gated by the autonomy
        // level (Smart/Ask/Bypass) picked next to the send button.
        this.currentMode = 'code';

        // Tool calls state
        this.toolCalls = []; // Kept for cleanToolResultArtifacts on reload

        // Tool timeline state (live rendering of tool calls)
        this.activeToolCalls = new Map(); // tool_call id -> { line, record }
        this.currentToolGroup = null;     // .tool-timeline element of the open phase
        this._toolGroupOpen = false;      // false once thinking/content resumes after tools

        // Attached files state
        this.attachedFiles = []; // Array of { id, name, path, size, extension, type: 'file' | 'folder', children: [] }
        this.attachedFolders = []; // Array of folder structures

        // Paste Vault state — documents saved from large pastes. The backend
        // (SQLite + data/pastes) is the source of truth; this array mirrors
        // what list_pastes returns for the current conversation.
        this.pasteDocs = [];
        this.pasteThreshold = 2000;
        this._pasteSaveInFlight = false;

        // Skills state — skills explicitly activated for the current
        // conversation via the "/" menu. Backend (conversation_skills
        // table) is the source of truth; this mirrors list_active.
        this.activeSkills = [];
        this._skillMenuIndex = -1;
        this._skillMenuQuery = '';

        // Anchor scrolling state
        this.anchorMode = false;
        this.lastUserMessageElement = null;

        // Stream auto-scroll state: keeps the generation frontier (~75% of the
        // visible height) in view without touching the bottom spacer.
        this.streamScrollEnabled = false;
        this.streamScrollRatio = 0.75;
        this.streamMarker = null;
        this.streamMarkerParent = null;
        // Live thinking preview: { episode, el, body, raw, raf, lastRender }
        // for the reasoning block currently streaming in the last message.
        this._thinkingBlock = null;
        this._streamScrollRaf = null;
        this._streamResizeObserver = null;
        this._lastScrollTop = 0;
        this._programmaticScrollTarget = null;
        this._streamUpRecovery = false;
        // Stabilizer: highest scrollHeight seen during the current follow
        // window, used to pad transient shrinks (see updateStreamSpacer).
        this._streamMaxScrollH = 0;

        // Mode — unified agent (see constructor note)
        this.currentMode = 'code';

        this.modelPopoverController = null; // AbortController for popover click handler

        this.init();
    }

    debugChatLayout(label) {
        console.log('===== CHAT LAYOUT DEBUG:', label, '=====');
        
        const elements = {
            'chat-container': document.querySelector('.chat-container'),
            'chat-area': document.querySelector('.chat-area'),
            'welcome-screen': document.getElementById('welcome-screen'),
            'welcome-content': document.querySelector('.welcome-content'),
            'welcome-input-container': document.querySelector('.welcome-input-container'),
            'conversation-layout': document.getElementById('conversation-layout'),
            'conversation-input-container': document.querySelector('.conversation-input-container'),
            'input-bar': document.querySelector('.input-bar'),
            'messages-container': document.getElementById('messages-container')
        };

        for (const [name, element] of Object.entries(elements)) {
            if (!element) {
                console.log(`[${name}] exists: false`);
                continue;
            }

            const style = getComputedStyle(element);
            const rect = element.getBoundingClientRect();

            console.log(`[${name}]`, {
                exists: true,
                parent: element.parentElement?.className || element.parentElement?.tagName || null,
                className: element.className,
                display: style.display,
                visibility: style.visibility,
                opacity: style.opacity,
                position: style.position,
                width: style.width,
                height: style.height,
                left: style.left,
                right: style.right,
                top: style.top,
                bottom: style.bottom,
                marginLeft: style.marginLeft,
                marginRight: style.marginRight,
                marginTop: style.marginTop,
                marginBottom: style.marginBottom,
                paddingLeft: style.paddingLeft,
                paddingRight: style.paddingRight,
                flex: style.flex,
                flexDirection: style.flexDirection,
                flexGrow: style.flexGrow,
                flexShrink: style.flexShrink,
                alignItems: style.alignItems,
                justifyContent: style.justifyContent,
                overflow: style.overflow,
                zIndex: style.zIndex,
                rect: {
                    x: Math.round(rect.x),
                    y: Math.round(rect.y),
                    width: Math.round(rect.width),
                    height: Math.round(rect.height),
                    left: Math.round(rect.left),
                    right: Math.round(rect.right),
                    top: Math.round(rect.top),
                    bottom: Math.round(rect.bottom)
                }
            });
        }

        // Trace input parent chain
        const inputBar = elements['input-bar'];
        if (inputBar) {
            console.log('[LAYOUT] input parent:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
            
            const chain = [];
            let current = inputBar;
            while (current && current !== document.body) {
                chain.push(current.className || current.tagName);
                current = current.parentElement;
            }
            console.log('[LAYOUT] input parent chain:', chain.join(' → '));
        }

        // Check for duplicates
        console.log('[LAYOUT] Duplicate elements:', {
            inputBar: document.querySelectorAll('.input-bar').length,
            welcomeScreen: document.querySelectorAll('.welcome-screen').length,
            conversationLayout: document.querySelectorAll('.conversation-layout').length
        });
    }

    debugChatState(label) {
        console.log('===== CHAT STATE:', label, '=====');
        
        const chatArea = document.querySelector('.chat-area');
        const welcomeScreen = document.getElementById('welcome-screen');
        const conversationLayout = document.getElementById('conversation-layout');
        const inputBar = document.querySelector('.input-bar');
        
        const welcomeScreenStyle = welcomeScreen ? getComputedStyle(welcomeScreen) : null;
        const conversationLayoutStyle = conversationLayout ? getComputedStyle(conversationLayout) : null;
        
        console.log('currentConversationId:', this.currentConversationId);
        console.log('messages.length:', this.messages.length);
        console.log('chatArea.className:', chatArea?.className);
        console.log('welcomeScreen.className:', welcomeScreen?.className);
        console.log('welcomeScreen.display:', welcomeScreenStyle?.display);
        console.log('conversationLayout.className:', conversationLayout?.className);
        console.log('conversationLayout.display:', conversationLayoutStyle?.display);
        console.log('inputBar.parentElement?.className:', inputBar?.parentElement?.className);
        console.log('inputBar.className:', inputBar?.className);
        console.log('==================');
    }
    
    async init() {
        console.log('[INIT] ===== INIT START =====');

        // Boot hold release: index.html freezes the backdrop reveal behind
        // .auralyne-leaves-held because the window starts hidden (launcher
        // splash). Release it once the window is actually shown so the
        // entrance plays on first paint.
        this.releaseLeafHold();

        // Global floating notifications: mount once on document.body so
        // they survive page/panel switches and never touch the layout.
        try {
            notifications.init();
        } catch (e) {
            console.error('[INIT] notifications init failed:', e);
        }

        // Borderless window: wire the custom min/max/close buttons, and
        // reconcile an auto-detected theme with the real Windows mode
        // (WebView2's prefers-color-scheme can disagree with the OS).
        initWindowChrome();
        initUpdatePrompt();
        initWhatsNew();
        await Promise.race([
            syncThemeWithOs(),
            new Promise(r => setTimeout(r, 3000)),
        ]);

        // UI language: saved choice > OS language > English. Static DOM
        // marked with data-i18n is translated once the lang is known.
        await Promise.race([
            initI18n(),
            new Promise(r => setTimeout(r, 3000)),
        ]);
        applyStaticI18n(document);
        window.addEventListener('auralyne:lang-changed', () => applyStaticI18n(document));

        // ===== Phase 1: UI first =====
        // Everything the user sees and can click is wired synchronously,
        // before a single backend call. The input bar moves into the welcome
        // screen and the sidebar settles here — never blocked by I/O.
        const uiSteps = [
            ['configureMarked', () => this.configureMarked()],
            ['bindEvents', () => this.bindEvents()],
            ['setupStreaming', () => this.setupStreaming()],
            ['loadModeSettings', () => this.loadModeSettings()],
            ['restoreSidebarState', () => this.restoreSidebarState()],
            ['setupInputMutationObserver', () => this.setupInputMutationObserver()],
            ['updateWelcomeScreen', () => this.updateWelcomeScreen()],
            ['initWelcomeScreen', () => this.initWelcomeScreen()],
            // Ambient pixel fauna: dedicated canvas layer above the ambient
            // field. Self-pauses when the layer is hidden.
            ['mountWildlife', () => { this._wildlife = mountWildlife(document.querySelector('.wildlife-layer')); }],
            // First-run setup wizard (runtime + first model). Runs in the
            // background: it only shows when no model is installed and the
            // backend is reachable, and never blocks the UI.
            ['initOnboarding', () => onboardingPanel.init(this.completeFirstRunSetup.bind(this))],
        ];
        for (const [name, fn] of uiSteps) {
            try {
                fn();
            } catch (error) {
                console.error(`[INIT] ERROR in ${name}():`, error);
            }
        }
        try {
            this.loadSystemInfo();
        } catch (error) {
            console.error('[INIT] ERROR in loadSystemInfo():', error);
        }

        // ===== Phase 2: backend data, all in parallel =====
        // Each loader updates the UI itself when its data lands, so the app
        // is fully interactive while models/conversations/settings load.
        // Workspaces MUST load before conversations for sidebar grouping.
        await this.loadWorkspaces();
        const results = await Promise.allSettled([
            this.loadAvailableModels(),
            this.loadModelSettings(),
            this.loadConversations(),
            settingsPanel.init(),
            // Marketplace loads in background, doesn't block UI
            marketplacePanel.init(),
            skillsPanel.init(),
        ]);
        results.forEach((r, i) => {
            if (r.status === 'rejected') {
                console.error(`[INIT] background load ${i} failed:`, r.reason);
            }
        });

        // The nickname may have arrived with the settings — refresh the
        // greeting, then run the one-shot checks that need loaded data.
        try {
            this.updateWelcomeGreeting();
        } catch (e) { /* non-fatal */ }
        try {
            this.checkNoModelsNotification();
        } catch (error) {
            console.error('[INIT] ERROR in checkNoModelsNotification():', error);
        }
        // Retention policy: drop chats idle for longer than the configured
        // number of days. Runs in background; the open chat is spared.
        this.purgeExpiredChats();
        try {
            this.debugChatLayout('INIT');
        } catch (error) {
            console.error('[INIT] ERROR in debugChatLayout():', error);
        }

        console.log('[INIT] ===== INIT COMPLETE =====');
    }

    // First-run wizard completion: enable Vision + Thinking, then load
    // the downloaded model automatically before the app is revealed.
    async completeFirstRunSetup(modelName) {
        try {
            // Vision first: persisted in user_settings, so the model spawn
            // below picks up --mmproj automatically.
            await tauriClient.setVisionEnabled(true);
            this.visionEnabled = true;
            localStorage.setItem('visionEnabled', 'true');
            const visionToggle = document.getElementById('vision-mode-toggle-picker');
            if (visionToggle) visionToggle.checked = true;
            this._visionCapable = null;

            // Thinking preference persisted BEFORE loadAvailableModels()
            // revalidates it (updateThinkingModeForModel restores the
            // per-model localStorage value).
            this.thinkingMode = true;
            this.savedThinkingMode = true;
            localStorage.setItem('thinkingMode', 'true');
            if (modelName) localStorage.setItem(`thinkingMode_${modelName}`, 'true');
            const thinkingToggle = document.getElementById('thinking-mode-toggle-picker');
            if (thinkingToggle) thinkingToggle.checked = true;
            try { await messageService.setThinkingMode(true); } catch (e) { /* backend may be busy */ }

            if (modelName) {
                // No usable runtime (offline / skipped / failed download):
                // loading the model would only produce a llama-server spawn
                // error — leave it for the user to retry from Settings.
                try {
                    const rt = await tauriClient.runtimeGetStatus();
                    // source 'none' means no usable llama-server exists even
                    // if the state string looks ready (stale UP_TO_DATE) —
                    // loading would only produce a spawn error.
                    if (rt && (rt.source === 'none' || !['ACTIVE', 'UP_TO_DATE'].includes(rt.state))) {
                        console.warn('[ONBOARDING] runtime not ready, skipping auto model load:', rt.state, rt.source);
                    } else {
                        // Select + switch: persists last_model.json and prepares the
                        // lazy server start with the freshly activated runtime path.
                        await modelService.select(modelName, 'auralyne');
                        await modelService.switch(modelName);
                    }
                } catch (e) {
                    console.warn('[ONBOARDING] auto model load failed:', e);
                }
            }

            // Refresh picker name, status and health check from backend —
            // runs even when the auto-load was skipped/failed so the UI
            // never shows a stale empty model list after setup.
            await this.loadAvailableModels();
            console.log('[ONBOARDING] first-run setup complete, model:', modelName);
        } catch (error) {
            console.error('[ONBOARDING] first-run setup failed:', error);
            notifications.error({
                title: t('Model not loaded automatically'),
                description: t('Open the model picker to load it manually.'),
            });
        }
    }

    checkNoModelsNotification() {
        // The first-run wizard owns the "no model" story — don't stack a
        // persistent notification on top of it.
        if (onboardingPanel.isActive) return;
        const installed = marketplacePanel.installedModels || [];
        if (installed.length > 0) return;

        notifications.show({
            type: 'info',
            title: t('No model installed'),
            description: t('Auralyne needs a local model to generate responses. Install one from the marketplace to get started.'),
            duration: 15000,
            key: 'no-model-installed',
            actions: [
                { label: t('Install a model'), primary: true, onClick: () => marketplacePanel.open() },
                { label: t('Later') },
            ],
        });
    }

    // Removes the .auralyne-leaves-held boot class so the backdrop reveal
    // starts playing. Triggered by the launcher when it reveals the main
    // window; visibilitychange covers the legacy startup path and any
    // missed event; the timeout is a last resort so the reveal can never
    // stay hidden forever.
    releaseLeafHold() {
        const release = () => {
            document.documentElement.classList.remove('auralyne-leaves-held');
        };
        let released = false;
        const once = () => {
            if (released) return;
            released = true;
            release();
        };
        if (window.__TAURI__?.event?.listen) {
            window.__TAURI__.event.listen('auralyne-window-shown', once);
        }
        document.addEventListener('visibilitychange', () => {
            if (document.visibilityState === 'visible') {
                // Small delay lets the window finish its reveal transition.
                setTimeout(once, 350);
            }
        });
        setTimeout(once, 20000);
    }

    setupInputMutationObserver() {
        const inputBar = document.querySelector('.input-bar');
        if (!inputBar) {
            console.log('[MUTATION OBSERVER] Input bar not found, skipping observer setup');
            return;
        }

        let previousParent = inputBar.parentElement;

        const observer = new MutationObserver((mutations) => {
            mutations.forEach((mutation) => {
                if (mutation.type === 'attributes') {
                    if (mutation.attributeName === 'class') {
                        console.log('[INPUT MUTATION] class changed:', inputBar.className);
                    }
                    if (mutation.attributeName === 'style') {
                        console.log('[INPUT MUTATION] style changed:', inputBar.style.cssText);
                    }
                }
            });

            // Check for parent changes
            const currentParent = inputBar.parentElement;
            if (currentParent !== previousParent) {
                console.log('[INPUT DOM] parent changed:');
                console.log('  FROM:', previousParent?.className || previousParent?.tagName);
                console.log('  TO:', currentParent?.className || currentParent?.tagName);
                previousParent = currentParent;
            }
        });

        observer.observe(inputBar, {
            attributes: true,
            attributeFilter: ['class', 'style'],
            childList: false,
            subtree: false
        });
    }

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

    highlightCodeElement(block) {
        try {
            const code = block.textContent;

            // Get language from class
            const langClass = Array.from(block.classList).find(cls => cls.startsWith('language-'));
            let lang = langClass ? langClass.replace('language-', '') : null;

            // If no language specified, try to detect
            if (!lang) {
                // Check for Python patterns
                if (code.includes('def ') || code.includes('import ') || code.includes('print(') || code.includes('class ')) {
                    lang = 'python';
                } else if (code.includes('function ') || code.includes('const ') || code.includes('let ') || code.includes('=>')) {
                    lang = 'javascript';
                } else if (code.includes('fn ') || code.includes('impl ') || code.includes('struct ')) {
                    lang = 'rust';
                } else if (code.includes('<!DOCTYPE') || code.includes('<html') || code.includes('<div')) {
                    lang = 'xml';
                } else {
                    lang = 'plaintext'; // Default
                }
            }

            // Map common language aliases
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

            lang = langMap[lang] || lang;

            // Add the language class
            block.className = `language-${lang}`;

            // Apply highlight.js highlighting
            if (hljs.getLanguage(lang)) {
                block.innerHTML = hljs.highlight(code, { language: lang }).value;
            } else {
                hljs.highlightElement(block);
            }
            block.dataset.hljsDone = '1';
        } catch (err) {
            console.error('[HIGHLIGHT] Error:', err);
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

                const distanceToBottom = messagesContainer.scrollHeight - scrollTop - messagesContainer.clientHeight;
                this.userIsScrolling = distanceToBottom > 50;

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
                }
            }, { passive: true });

            // Touch scrolling counts as user intent too.
            messagesContainer.addEventListener('touchmove', () => {
                this._lastUserScrollIntentAt = Date.now();
                this.suspendStreamScroll();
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

    setupDragAndDrop() {
        const messagesContainer = document.getElementById('messages-container');

        // Tauri-native OS drag & drop: HTML5 dataTransfer.files carries no
        // real paths inside the webview, so Tauri intercepts OS drops and
        // emits window events with absolute path strings instead.
        if (window.__TAURI__?.event) {
            window.__TAURI__.event.listen('tauri://file-drop-hover', () => {
                this.showDropZone();
            });
            window.__TAURI__.event.listen('tauri://file-drop-cancelled', () => {
                this.hideDropZone();
            });
            window.__TAURI__.event.listen('tauri://file-drop', async (event) => {
                this.hideDropZone();
                const paths = Array.isArray(event.payload) ? event.payload : [];
                console.log('[DROP] Tauri file-drop paths:', paths);
                for (const p of paths) {
                    try {
                        await this.handleDroppedPath(String(p));
                    } catch (e) {
                        console.error('[DROP] Failed to handle dropped path:', p, e);
                    }
                }
            });
        }

        if (!messagesContainer) return;

        // Prevent default drag behaviors
        ['dragenter', 'dragover', 'dragleave', 'drop'].forEach(eventName => {
            messagesContainer.addEventListener(eventName, (e) => {
                e.preventDefault();
                e.stopPropagation();
            }, false);
        });

        // Only react to drags that actually carry files: selecting text and
        // moving the mouse fires dragenter/dragover with text types, which
        // must never open the drop zone.
        const dragHasFiles = (e) => {
            const types = e.dataTransfer ? Array.from(e.dataTransfer.types || []) : [];
            return types.includes('Files');
        };

        // Highlight drop zone when dragging files
        messagesContainer.addEventListener('dragenter', (e) => {
            if (!dragHasFiles(e)) return;
            messagesContainer.classList.add('drag-over');
            this.showDropZone();
        });

        messagesContainer.addEventListener('dragover', (e) => {
            if (dragHasFiles(e)) this.showDropZone();
        });

        messagesContainer.addEventListener('dragleave', (e) => {
            if (e.target === messagesContainer) {
                messagesContainer.classList.remove('drag-over');
                this.hideDropZone();
            }
        });

        // Safety net: a drag that ends anywhere (drop outside, Esc, mouse
        // released off-window) must never leave the overlay stuck open.
        document.addEventListener('dragend', () => {
            messagesContainer.classList.remove('drag-over');
            this.hideDropZone();
        });
        document.addEventListener('drop', (e) => {
            if (e.target !== messagesContainer) {
                messagesContainer.classList.remove('drag-over');
                this.hideDropZone();
            }
        });

        // Handle file drop
        messagesContainer.addEventListener('drop', (e) => {
            messagesContainer.classList.remove('drag-over');
            this.hideDropZone();
            
            const files = e.dataTransfer.files;
            if (files.length > 0) {
                this.handleDroppedFiles(files);
            }
        });
    }

    showDropZone() {
        let dropZone = document.getElementById('drop-zone');
        if (!dropZone) {
            dropZone = document.createElement('div');
            dropZone.id = 'drop-zone';
            dropZone.className = 'drop-zone';
            dropZone.innerHTML = `
                <svg class="drop-zone-frame" aria-hidden="true"></svg>
                <div class="drop-zone-content">
                    <img class="drop-zone-icon" src="${workspaceIcon}" alt="" width="56" height="56">
                    <div class="drop-zone-text">Drop your files or folders here</div>
                    <div class="drop-zone-subtext">Release to add files and folders to your workspace</div>
                </div>
            `;
            document.body.appendChild(dropZone);
            this._dropZoneResizeHandler = () => this.updateDropZoneFrame();
            window.addEventListener('resize', this._dropZoneResizeHandler);
        }
        this.updateDropZoneFrame();
        dropZone.style.display = 'flex';
    }

    // Premium dashed frame: individual rounded pill segments distributed
    // uniformly along a rounded-rect path (4 straight sides + 4 corner
    // arcs). Each segment gets an integer number of pills with equal
    // spacing, so every side is mirror-symmetric and corners stay clean.
    updateDropZoneFrame() {
        const dropZone = document.getElementById('drop-zone');
        const svg = dropZone && dropZone.querySelector('.drop-zone-frame');
        if (!svg || dropZone.style.display === 'none') return;

        const W = window.innerWidth;
        const H = window.innerHeight;
        const INSET = 24;
        const R = 28;          // corner radius
        const DASH = 24;       // pill length along the path
        const PITCH = 68;      // target center-to-center spacing
        const MIN_GAP = 8;

        svg.setAttribute('viewBox', `0 0 ${W} ${H}`);
        svg.replaceChildren();

        const NS = 'http://www.w3.org/2000/svg';
        const x0 = INSET, y0 = INSET, x1 = W - INSET, y1 = H - INSET;
        const straightW = x1 - x0 - 2 * R;
        const straightH = y1 - y0 - 2 * R;

        const addPill = (ax, ay, bx, by) => {
            const line = document.createElementNS(NS, 'line');
            line.setAttribute('x1', ax); line.setAttribute('y1', ay);
            line.setAttribute('x2', bx); line.setAttribute('y2', by);
            line.setAttribute('class', 'drop-zone-pill');
            svg.appendChild(line);
        };

        // Evenly spaced pill centers on a segment of length `len`.
        // Returns count; positions are (i + 0.5) * len / n -> symmetric.
        const pillCount = (len) => {
            let n = Math.max(1, Math.round(len / PITCH));
            while (n > 1 && len / n - DASH < MIN_GAP) n--;
            return n;
        };

        // Straight segment: from (sx, sy) along unit dir (dx, dy), length len.
        const pillsOnLine = (sx, sy, dx, dy, len) => {
            const n = pillCount(len);
            const pitch = len / n;
            for (let i = 0; i < n; i++) {
                const c = (i + 0.5) * pitch;
                const half = Math.min(DASH, pitch - MIN_GAP) / 2;
                addPill(
                    sx + dx * (c - half), sy + dy * (c - half),
                    sx + dx * (c + half), sy + dy * (c + half)
                );
            }
        };

        // Corner: one continuous quarter-arc path (no individual pills).
        const addCorner = (sx, sy, ex, ey) => {
            const path = document.createElementNS(NS, 'path');
            path.setAttribute('d', `M ${sx} ${sy} A ${R} ${R} 0 0 1 ${ex} ${ey}`);
            path.setAttribute('class', 'drop-zone-corner');
            svg.appendChild(path);
        };

        // Top side: left -> right
        pillsOnLine(x0 + R, y0, 1, 0, straightW);
        // Top-right corner
        addCorner(x1 - R, y0, x1, y0 + R);
        // Right side: top -> bottom
        pillsOnLine(x1, y0 + R, 0, 1, straightH);
        // Bottom-right corner
        addCorner(x1, y1 - R, x1 - R, y1);
        // Bottom side: right -> left
        pillsOnLine(x1 - R, y1, -1, 0, straightW);
        // Bottom-left corner
        addCorner(x0 + R, y1, x0, y1 - R);
        // Left side: bottom -> top
        pillsOnLine(x0, y1 - R, 0, -1, straightH);
        // Top-left corner
        addCorner(x0, y0 + R, x0 + R, y0);
    }

    hideDropZone() {
        const dropZone = document.getElementById('drop-zone');
        if (dropZone) {
            dropZone.style.display = 'none';
        }
    }

    async handleDroppedFiles(files) {
        for (const file of files) {
            await this.handleFileAttachment(file);
        }
    }

    // Tauri drop path: payload is an absolute path string. Resolve whether it
    // is a file (attachment) or a directory (project) via the backend.
    async handleDroppedPath(pathString) {
        const meta = await tauriClient.pathMetadata(pathString);
        console.log('[DROP] pathMetadata:', meta);
        if (meta.is_dir) {
            await this.attachFolderPath(meta.path);
        } else if (meta.is_file) {
            // Same shape as the HTML5 File objects handleFileAttachment
            // expects: { name, path, size, extension }.
            await this.handleFileAttachment(meta);
        }
    }

    // Attach a folder as a project (shared by the folder button dialog and
    // drag & drop).
    async attachFolderPath(folderPath) {
        // Same folder already pinned: attaching it twice would duplicate
        // the project in the chat for zero benefit.
        const norm = (p) => String(p || '').toLowerCase();
        if (this.attachedFolders.some(f => norm(f.path) === norm(folderPath))) {
            notifications.info({
                title: t('Already attached'),
                description: `${folderPath.split(/[\\/]/).filter(Boolean).pop() || folderPath} is already attached to this chat.`,
                duration: 3000,
            });
            return;
        }

        // Persisted projects need a conversation id: dropping a folder on
        // the welcome screen must create one first (same as files).
        if (!this.currentConversationId) {
            await this.newConversation();
        }
        if (!this.currentConversationId) return;

        // Optimistic badge: show the folder instantly, create + scan the
        // project in the background and patch the item when done.
        const folderName = folderPath.split(/[\\/]/).filter(Boolean).pop() || folderPath;
        const item = {
            id: `pending_folder_${Date.now()}_${Math.random().toString(36).slice(2, 9)}`,
            name: folderName,
            path: folderPath,
            type: 'folder',
            fileCount: 0,
            pending: true
        };
        this.attachedFolders.push(item);
        this.renderAttachedFiles();

        (async () => {
            try {
                const projectInfo = await tauriClient.createProject(folderPath, this.currentConversationId);
                console.log('[Project Upload] Project created:', projectInfo);
                const fileCount = await tauriClient.scanProject(projectInfo.id);
                console.log('[Project Upload] Project scanned, files found:', fileCount);
                item.id = projectInfo.id;
                item.name = projectInfo.name || folderName;
                item.fileCount = fileCount;
                item.pending = false;
            } catch (error) {
                console.error('[Project Upload] Failed:', error);
                const idx = this.attachedFolders.indexOf(item);
                if (idx !== -1) this.attachedFolders.splice(idx, 1);
                notifications.error({
                    title: t('Project failed'),
                    description: `${folderName}: ${error?.message || error}`,
                    duration: 8000,
                });
            }
            this.renderAttachedFiles();
            this.loadConversations();
        })();

        this.closeAttachSheet();
    }

    async handleFileAttachment(file) {
        const mediaKind = this.mediaKindOfFile(file);
        const isMedia = mediaKind !== null;
        const mediaNoun = { image: 'an image', video: 'a video', audio: 'an audio file' }[mediaKind] || 'media';

        if (isMedia) {
            // Media goes through the mtmd path — only when the loaded
            // model's GGUF metadata confirms (or leaves open) support for
            // THIS modality AND the picker Vision toggle is on.
            const refusal = await this.mediaRefusalKind(mediaKind);
            if (refusal) {
                if (refusal === 'disabled') {
                    notifications.warning({
                        title: t('Vision disabled'),
                        description: t('This model supports multimodal input but it is disabled. Enable it to send images, videos and audio.'),
                        duration: 0,
                        persistent: true,
                        actions: [
                            { label: t('Enable vision'), primary: true, onClick: () => this.enableVision() },
                        ],
                    });
                } else {
                    this.showMediaRefusedMessage(mediaKind);
                    notifications.warning({
                        title: t('Multimodal not supported'),
                        description: `${file.name || 'This file'} is ${mediaNoun} — the current model does not support ${mediaKind} analysis.`,
                        duration: 6000,
                    });
                }
                return;
            }
        } else if (!this.isSupportedFileType(file)) {
            this.showUnsupportedFileMessage(file.name);
            notifications.warning({
                title: t('Unsupported file type'),
                description: `${file.name || 'This file'} cannot be attached. Supported: text, code, PDF, Office docs, spreadsheets, databases.`,
                duration: 6000,
            });
            return;
        }

        // Same file already pinned: attaching it twice would send the
        // image twice to the model for zero benefit. Case-insensitive —
        // Windows paths are case-insensitive.
        const normPath = (p) => String(p || '').toLowerCase();
        if (this.attachedFiles.some(f => normPath(f.path) === normPath(file.path))) {
            notifications.info({
                title: t('Already attached'),
                description: `${file.name || 'This file'} is already attached to this chat.`,
                duration: 3000,
            });
            return;
        }

        try {
            // Persisted attachments need a conversation id: dropping a file
            // on the welcome screen must create one first (same as folders).
            if (!this.currentConversationId) {
                await this.newConversation();
            }
            if (!this.currentConversationId) {
                notifications.error({
                    title: t('Attachment failed'),
                    description: t('Could not create a conversation for the attachment.'),
                    duration: 8000,
                });
                return;
            }

            // Optimistic chip: render instantly, persist in background and
            // patch the DB id once attachmentService.add resolves.
            const localId = `local_${Date.now()}_${Math.random().toString(36).slice(2, 9)}`;
            this.attachedFiles.push({
                id: localId,
                name: file.name,
                path: file.path,
                size: file.size,
                extension: file.extension,
                type: 'file',
                pending: true
            });
            this.renderAttachedFiles();

            (async () => {
                try {
                    const result = await attachmentService.add(this.currentConversationId, file.path);
                    console.log('Attachment added:', result);
                    const item = this.attachedFiles.find(f => f.id === localId);
                    if (item) {
                        item.id = result;
                        item.pending = false;
                    }
                } catch (error) {
                    console.error('Failed to add attachment:', error);
                    const idx = this.attachedFiles.findIndex(f => f.id === localId);
                    if (idx !== -1) this.attachedFiles.splice(idx, 1);
                    this.showAttachmentError(error.message);
                    notifications.error({
                        title: t('Attachment failed'),
                        description: `${file.name || 'file'}: ${error && error.message ? error.message : error}`,
                        duration: 8000,
                    });
                }
                this.renderAttachedFiles();
                this.loadAttachments();
                this.loadConversations();
            })();
        } catch (error) {
            console.error('Failed to add attachment:', error);
            this.showAttachmentError(error.message);
            notifications.error({
                title: t('Attachment failed'),
                description: `${file.name || 'file'}: ${error && error.message ? error.message : error}`,
                duration: 8000,
            });
        }
    }

    isImageFile(file) {
        const imageExtensions = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tiff', 'tif', 'svg', 'ico'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return imageExtensions.includes(extension);
    }

    isVideoFile(file) {
        const videoExtensions = ['mp4', 'mov', 'm4v', 'mkv', 'webm', 'avi', 'wmv', 'flv', 'mpg', 'mpeg', '3gp', '3g2', 'ts', 'mts', 'm2ts'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return videoExtensions.includes(extension);
    }

    isAudioFile(file) {
        // Mirrors vision/audio.rs — miniaudio-decodable containers only.
        const audioExtensions = ['mp3', 'wav', 'flac', 'ogg', 'oga'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return audioExtensions.includes(extension);
    }

    // 'image' | 'video' | 'audio' | null — the mtmd modality a file maps to.
    mediaKindOfFile(file) {
        if (this.isImageFile(file)) return 'image';
        if (this.isVideoFile(file)) return 'video';
        if (this.isAudioFile(file)) return 'audio';
        return null;
    }

    // Whether the loaded model's GGUF metadata confirms (or leaves open)
    // vision support — INDEPENDENT of the picker Vision toggle. Cached
    // per model name; 'Unknown' counts as capable because the backend
    // re-validates authoritatively at send time.
    async modelSupportsVision() {
        const model = this.currentModel || 'default';
        if (this._visionCapable && this._visionCapable.model === model) {
            return this._visionCapable.ok;
        }
        let ok = false;
        try {
            // File-based detection: /props would report Unsupported while
            // the server runs without --mmproj (Vision toggle off), which
            // is exactly the case this check must see through.
            const caps = await tauriClient.getModelVisionCapability();
            const status = caps?.status;
            ok = status === 'Supported' || status === 'Unknown';
            console.log('[VISION] file capabilities:', caps);
        } catch (e) {
            console.warn('[VISION] capability check failed:', e);
            ok = false;
        }
        this._visionCapable = { model, ok };
        return ok;
    }

    // Per-modality media capability of the loaded model, from the
    // backend's GGUF/mmproj detection (clip.has_*_encoder keys).
    // 'Supported' and 'Unknown' both count as capable — the backend
    // re-validates authoritatively at send time. Cached per model.
    async modelSupportsMedia(kind) {
        const model = this.currentModel || 'default';
        if (!this._mediaCaps || this._mediaCaps.model !== model) {
            let modalities = null;
            try {
                const caps = await tauriClient.getModelVisionCapability();
                modalities = caps?.modalities || null;
                console.log('[MEDIA] file capabilities:', caps);
            } catch (e) {
                console.warn('[MEDIA] capability check failed:', e);
            }
            this._mediaCaps = { model, modalities };
        }
        const m = this._mediaCaps.modalities;
        if (!m) {
            // Older backend without per-modality fields: image/video
            // fall back to the legacy vision verdict, audio is unknown.
            if (kind === 'audio') return false;
            return this.modelSupportsVision();
        }
        const s = m[kind];
        return s === 'Supported' || s === 'Unknown';
    }

    // Image attach gate: model must support vision AND the picker Vision
    // toggle must be on (otherwise the server spawns without --mmproj).
    async isVisionCapable() {
        if (!this.visionEnabled) return false;
        return this.modelSupportsVision();
    }

    // Re-enable the picker Vision toggle from a notification action.
    async enableVision() {
        this.visionEnabled = true;
        localStorage.setItem('visionEnabled', 'true');
        const toggle = document.getElementById('vision-mode-toggle-picker');
        if (toggle) toggle.checked = true;
        this._visionCapable = null;
        this._mediaCaps = null;
        try {
            await tauriClient.setVisionEnabled(true);
        } catch (error) {
            console.error('[VISION] Failed to enable vision:', error);
        }
    }

    // Vision refusal for an image attachment: returns 'disabled' when the
    // model supports vision but the toggle is off (recoverable), 'unsupported'
    // when the model itself cannot do vision, null when attach may proceed.
    async visionRefusalKind() {
        return this.mediaRefusalKind('image');
    }

    // Same gate per modality: 'image' | 'video' | 'audio'.
    async mediaRefusalKind(kind) {
        if (await this.modelSupportsMedia(kind)) {
            return this.visionEnabled ? null : 'disabled';
        }
        return 'unsupported';
    }

    // Some models emit reasoning as literal <think>…</think> markup inside
    // the content stream instead of the reasoning channel. Strip those
    // blocks from what is displayed; an unclosed trailing block means the
    // model is still thinking (caller shows the working indicator).
    _stripThinkMarkup(text) {
        if (!text || !text.includes('<')) return { visible: text || '', inThink: false };
        const re = /<\/?(?:think|thinking)\s*>/gi;
        let out = '';
        let last = 0;
        let inThink = false;
        let m;
        while ((m = re.exec(text)) !== null) {
            if (!inThink) out += text.slice(last, m.index);
            inThink = m[0][1] !== '/';
            last = re.lastIndex;
        }
        if (!inThink) out += text.slice(last);
        return { visible: out, inThink };
    }

    isSupportedFileType(file) {
        const supportedExtensions = [
            // Text
            'txt', 'md', 'markdown', 'csv', 'tsv', 'json', 'jsonl', 'xml', 'yaml', 'yml', 'toml', 'ini', 'cfg', 'log',
            // Code
            'ts', 'tsx', 'js', 'jsx', 'mjs', 'c', 'h', 'cpp', 'hpp', 'rs', 'py', 'java', 'go', 'rb', 'php', 'swift', 'kt', 'kts', 'sh', 'bash', 'ps1', 'sql', 'html', 'css', 'scss', 'vue', 'svelte',
            // Documents
            'pdf', 'docx', 'docm', 'dotx', 'pptx', 'ppsx', 'potx', 'xlsx', 'xlsm', 'xltx', 'xls', 'xlsb', 'epub', 'html', 'eml',
            // LibreOffice / OpenDocument
            'odt', 'ods', 'odp', 'odg',
            // Rich text / Apple iWork / databases
            'rtf', 'pages', 'numbers', 'key', 'sqlite', 'sqlite3', 'db', 'db3'
        ];
        const extension = file.name.split('.').pop().toLowerCase();
        return supportedExtensions.includes(extension);
    }

    showMediaRefusedMessage(kind) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        const noun = { image: 'image', video: 'video', audio: 'audio' }[kind] || 'media';

        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">⚠️</div>
            <div class="error-text">${t('The current model does not support {kind} analysis.', { kind: noun })}</div>
            <div class="error-subtext">${t('Select a multimodal model (e.g. Qwen2.5-VL, Qwen3-Omni, Voxtral) to attach media files.')}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    showUnsupportedFileMessage(fileName) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        
        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">⚠️</div>
            <div class="error-text">${t('The file "{name}" is not supported.', { name: fileName })}</div>
            <div class="error-subtext">${t('Supported formats: PDF, TXT, MD, DOCX, JSON, TS, RS, PY...')}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    showAttachmentError(error) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        
        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">❌</div>
            <div class="error-text">Erreur lors de l'ajout du fichier</div>
            <div class="error-subtext">${error}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    async loadAttachments() {
        if (!this.currentConversationId) return;

        try {
            const attachments = await attachmentService.list(this.currentConversationId);
            this.renderAttachments(attachments);
        } catch (error) {
            console.error('Failed to load attachments:', error);
        }
    }

    renderAttachments(attachments) {
        const attachmentsContainer = document.getElementById('attachments-container');
        if (!attachmentsContainer) return;

        attachmentsContainer.innerHTML = '';

        attachments.forEach(attachment => {
            const card = this.createAttachmentCard(attachment);
            attachmentsContainer.appendChild(card);
        });
    }

    createAttachmentCard(attachment) {
        const card = document.createElement('div');
        card.className = 'attachment-card';
        card.dataset.attachmentId = attachment.id;

        const icon = this.getFileIcon(attachment.extension);
        const size = this.formatFileSize(attachment.size_bytes);
        const status = this.getExtractionStatus(attachment.extraction_status);

        card.innerHTML = `
            <div class="attachment-icon">${icon}</div>
            <div class="attachment-info">
                <div class="attachment-name">${attachment.original_name}</div>
                <div class="attachment-meta">${attachment.mime_type || attachment.extension.toUpperCase()} · ${size}</div>
                <div class="attachment-status">${status}</div>
            </div>
            <button class="attachment-delete" title="${t('Delete')}">×</button>
        `;

        card.querySelector('.attachment-delete').addEventListener('click', () => {
            this.deleteAttachment(attachment.id);
        });

        return card;
    }

    getFileIcon(extension) {
        const iconMap = {
            'pdf': '📄',
            'docx': '📝',
            'xlsx': '📊',
            'pptx': '📽️',
            'txt': '📃',
            'md': '📝',
            'json': '🔧',
            'rs': '🦀',
            'py': '🐍',
            'js': '📜',
            'ts': '📘',
            'html': '🌐',
            'css': '🎨'
        };
        return iconMap[extension.toLowerCase()] || '📎';
    }

    formatFileSize(bytes) {
        if (bytes < 1024) return bytes + ' B';
        if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
        return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
    }

    getExtractionStatus(status) {
        const statusMap = {
            'pending': '⏳ ' + t('Analyzing...'),
            'processing': '⏳ ' + t('Analyzing...'),
            'ready': '✓ ' + t('Ready'),
            'error': '⚠️ ' + t('Analysis error'),
            'unsupported': '⚠️ ' + t('Not supported')
        };
        return statusMap[status] || status;
    }

    async deleteAttachment(attachmentId) {
        const ok = await this.showConfirmDialog({
            title: t('Delete file?'),
            message: t('Are you sure you want to delete this file?'),
            confirmLabel: t('Delete'),
        });
        if (!ok) return;

        try {
            await attachmentService.delete(attachmentId);
            this.loadAttachments();
        } catch (error) {
            console.error('Failed to delete attachment:', error);
            this.showAttachmentError(error.message);
        }
    }

    // Custom scrollbar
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

    // Sidebar navigation
    initSidebarNavigation() {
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

    async loadModelsForPicker() {
        const modelPickerList = document.getElementById('model-picker-list');
        if (!modelPickerList) return;

        console.log('Loading models for picker...');
        // Skeleton rows while discovery runs — the popover opens empty
        // otherwise and feels broken on first use.
        modelPickerList.innerHTML = [0, 1, 2, 3].map(() => `
            <div class="aur-skel-row model-picker-skel">
                <div class="aur-skel aur-skel-dot" style="width:22px;height:22px;border-radius:6px"></div>
                <div class="aur-skel-lines" style="flex:1">
                    <div class="aur-skel aur-skel-line" style="width:70%;margin:4px 0"></div>
                </div>
            </div>`).join('');
        try {
            const [models, apiModels, engineStatus] = await Promise.all([
                modelService.discover(),
                providerService.models().catch(() => []),
                providerService.engineStatus().catch(() => null),
            ]);
            console.log('Models received:', models, '| API models:', apiModels?.length);
            this.apiModels = Array.isArray(apiModels) ? apiModels : [];
            this.engineStatus = engineStatus;
            this.engineKind = engineStatus?.kind || 'local';
            this.renderModelPickerList(models);
        } catch (error) {
            console.error('Failed to load models for picker:', error);
            modelPickerList.innerHTML = `
                <div class="model-picker-empty">
                    <div>${t('Models unavailable.')}</div>
                    <button type="button" class="conv-load-retry" id="model-picker-retry">${t('Retry')}</button>
                </div>`;
            document.getElementById('model-picker-retry')
                ?.addEventListener('click', () => this.loadModelsForPicker());
        }
    }

    renderModelPickerList(models) {
        const modelPickerList = document.getElementById('model-picker-list');
        if (!modelPickerList) return;

        const localModels = models || [];
        this._pickerLocalModels = localModels;
        // Non-chat endpoints (embeddings, tts, image-gen…) can never serve
        // a chat completion — hide them unconditionally, then apply the
        // user's capability/pricing filter chips (AND semantics).
        const allApiModels = this.apiModels || [];
        const f = this.apiModelFilters || {};
        const anyFilter = Object.values(f).some(Boolean);
        const apiModels = allApiModels.filter(m => {
            const c = m.capabilities || {};
            if (c.non_chat) return false;
            if (!anyFilter) return true;
            // `:free` suffix fallback covers caches fetched before pricing
            // metadata existed (is_free === null until the next refresh).
            const knownFree = c.is_free === true || String(m.model_id || '').endsWith(':free');
            if (f.free && !knownFree) return false;
            if (f.paid && knownFree) return false;
            if (f.vision && c.vision !== 'Supported') return false;
            if (f.tools && c.tools !== 'Supported') return false;
            if (f.thinking && c.thinking !== 'Supported') return false;
            return true;
        });
        this._pickerFilteredApiCount = apiModels.length;
        if (localModels.length === 0 && allApiModels.length === 0) {
            modelPickerList.innerHTML = '<div class="model-picker-empty">No models available</div>';
            return;
        }

        const esc = (s) => String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
        const checkSvg = `
                    <svg class="check-icon" width="14" height="14" viewBox="0 0 16 16" fill="none">
                        <path d="M3 8L6 11L13 4" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
                    </svg>`;
        const localGlyph = `<span class="model-picker-glyph"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg></span>`;
        const apiGlyph = `<span class="model-picker-glyph"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a15 15 0 0 1 0 18M12 3a15 15 0 0 0 0 18"/></svg></span>`;

        const currentDisplayName = formatModelDisplayName(this.currentModel);
        const engineApiActive = this.engineStatus?.kind === 'api';

        // Pin the active selection at the top of the list — it must stay
        // visible even when the capability filters would hide it, so the
        // user never has to re-apply a filter just to find their model.
        const pinnedLocal = !engineApiActive && currentDisplayName
            ? localModels.find(m => formatModelDisplayName(m.name) === currentDisplayName) || null
            : null;
        const pinnedApi = engineApiActive
            ? allApiModels.find(m => this.engineStatus?.provider_id === m.provider_id
                && this.engineStatus?.model_id === m.model_id) || null
            : null;

        let html = '';
        if (pinnedLocal || pinnedApi) {
            html += `<div class="model-picker-section">${t('Current')}</div>`;
            if (pinnedLocal) {
                const label = esc(formatModelDisplayName(pinnedLocal.name));
                html += `
                <div class="model-picker-item active" data-kind="local" data-model="${esc(pinnedLocal.name)}" data-provider="auralyne" title="${label}">
                    ${localGlyph}
                    <span class="model-name">${label}</span>
                    ${checkSvg}
                </div>`;
            }
            if (pinnedApi) {
                const providerName = pinnedApi.provider_name || pinnedApi.provider_id;
                const label = esc(pinnedApi.display_name || pinnedApi.model_id);
                html += `
                <div class="model-picker-item active" data-kind="api" data-model="${esc(pinnedApi.model_id)}" data-provider="${esc(pinnedApi.provider_id)}" data-label="${esc(pinnedApi.display_name || pinnedApi.model_id)}" title="${esc(`${providerName} · ${pinnedApi.model_id}`)}">
                    ${apiGlyph}
                    <span class="model-name">${label}</span>
                    <span class="model-picker-badge">${esc(providerName)}</span>
                    ${checkSvg}
                </div>`;
            }
        }

        // ---- Section 1: local models (llama.cpp) ----
        if (localModels.length > 0) {
            html += `<div class="model-picker-section">${t('Local models')}</div>`;
            localModels.forEach(model => {
                if (pinnedLocal && model === pinnedLocal) return;
                const displayName = formatModelDisplayName(model.name);
                const isActive = !engineApiActive && displayName === currentDisplayName;
                const label = esc(displayName);
                html += `
                <div class="model-picker-item ${isActive ? 'active' : ''}" data-kind="local" data-model="${esc(model.name)}" data-provider="auralyne" title="${label}">
                    ${localGlyph}
                    <span class="model-name">${label}</span>
                    ${checkSvg}
                </div>`;
            });
        }

        // ---- Section 2: API models (BYOK providers) ----
        if (allApiModels.length > 0) {
            const hiddenCount = allApiModels.length - apiModels.length;
            const apiHeader = hiddenCount > 0
                ? `${t('API models')} (${apiModels.length}/${allApiModels.length})`
                : t('API models');
            html += `<div class="model-picker-section">${apiHeader}</div>`;
            if (apiModels.length === 0) {
                html += `<div class="model-picker-empty">${t('No API model matches the active filters.')}</div>`;
            }
            // Group by provider for readability when several providers
            // expose similarly-named models.
            const byProvider = new Map();
            apiModels.forEach(m => {
                const key = m.provider_name || m.provider_id;
                if (!byProvider.has(key)) byProvider.set(key, []);
                byProvider.get(key).push(m);
            });
            for (const [providerName, models] of byProvider) {
                html += `<div class="model-picker-provider">${esc(providerName)}</div>`;
                models.forEach(m => {
                    if (pinnedApi && m === pinnedApi) return;
                    const isActive = engineApiActive
                        && this.engineStatus?.provider_id === m.provider_id
                        && this.engineStatus?.model_id === m.model_id;
                    const label = esc(m.display_name || m.model_id);
                    const title = `${providerName} · ${m.model_id}`;
                    html += `
                <div class="model-picker-item ${isActive ? 'active' : ''}" data-kind="api" data-model="${esc(m.model_id)}" data-provider="${esc(m.provider_id)}" data-label="${esc(m.display_name || m.model_id)}" title="${esc(title)}">
                    ${apiGlyph}
                    <span class="model-name">${label}</span>
                    <span class="model-picker-badge">${esc(providerName)}</span>
                    ${checkSvg}
                </div>`;
                });
            }
        }

        modelPickerList.innerHTML = html;

        // Capability/pricing filter chips — only relevant when API models
        // exist. Toggles are AND-combined; non-chat models are always
        // hidden (they cannot serve chat completions).
        if (allApiModels.length > 0) {
            if (!this.apiModelFilters) this.apiModelFilters = {};
            const chips = [
                ['free', t('Free')],
                ['paid', t('Paid')],
                ['vision', t('Vision')],
                ['tools', t('Tools')],
                ['thinking', t('Thinking')],
            ];
            const bar = document.createElement('div');
            bar.className = 'model-picker-filters';
            bar.innerHTML = chips.map(([key, label]) =>
                `<button type="button" class="model-picker-chip${this.apiModelFilters[key] ? ' active' : ''}" data-filter="${key}">${label}</button>`
            ).join('');
            bar.querySelectorAll('.model-picker-chip').forEach(chip => {
                chip.addEventListener('click', (e) => {
                    e.stopPropagation();
                    const key = chip.dataset.filter;
                    this.apiModelFilters[key] = !this.apiModelFilters[key];
                    this.renderModelPickerList(this._pickerLocalModels || []);
                });
            });
            modelPickerList.prepend(bar);
        }

        // Search filter once the list is long enough to need it.
        if (modelPickerList.querySelectorAll('.model-picker-item').length > 8) {
            const searchWrap = document.createElement('div');
            searchWrap.className = 'model-picker-search';
            searchWrap.innerHTML = `<input type="text" class="model-picker-search-input" placeholder="${t('Search models…')}" autocomplete="off">`;
            modelPickerList.prepend(searchWrap);
            const searchInput = searchWrap.querySelector('input');
            searchInput.addEventListener('input', () => {
                const q = searchInput.value.trim().toLowerCase();
                modelPickerList.querySelectorAll('.model-picker-item').forEach(it => {
                    it.style.display = !q || it.textContent.toLowerCase().includes(q) ? '' : 'none';
                });
            });
            searchInput.addEventListener('click', (e) => e.stopPropagation());
        }

        // Add click handlers for model items
        modelPickerList.querySelectorAll('.model-picker-item').forEach(item => {
            item.addEventListener('click', async (e) => {
                e.stopPropagation();
                const modelName = item.dataset.model;
                const provider = item.dataset.provider;
                const kind = item.dataset.kind || 'local';
                const apiLabel = item.dataset.label || modelName;

                // Close the sheet immediately: selectModel blocks until the
                // new model finishes loading, which can take tens of seconds.
                const modelPickerTrigger = document.getElementById('model-picker-trigger');
                this.closeUserSheet();
                if (modelPickerTrigger) {
                    modelPickerTrigger.setAttribute('aria-expanded', 'false');
                }

                if (kind === 'api') {
                    await this.selectApiModelEntry(provider, modelName, apiLabel);
                } else {
                    await this.selectModel(modelName, modelName, provider);
                }
                if (this.modelStatus === 'ready') {
                    await this.clearCurrentConversationModelPin();
                }
            });
        });

        // Initialize thinking mode toggle state
        const thinkingToggle = document.getElementById('thinking-mode-toggle-picker');
        if (thinkingToggle) {
            thinkingToggle.checked = this.thinkingMode;

            // Add change handler - allow thinking activation even if /props reports Unsupported
            // because some models use reasoning via system prompts (e.g., "Reasoning: high")
            thinkingToggle.addEventListener('change', async (e) => {
                const newMode = e.target.checked;

                // Allow activation regardless of /props status
                console.log('[Frontend] Thinking toggle changed to:', newMode);
                this.thinkingMode = newMode;
                this.savedThinkingMode = newMode;
                console.log('[Frontend] Thinking mode toggled:', this.thinkingMode);
                // Save to localStorage
                localStorage.setItem('thinkingMode', String(this.thinkingMode));
                // Save per-model preference
                localStorage.setItem(`thinkingMode_${this.currentModel}`, String(this.thinkingMode));
                console.log('[Frontend] Thinking mode saved to localStorage');
                // Immediately update backend state
                try {
                    await messageService.setThinkingMode(this.thinkingMode);
                    console.log('[Frontend] Backend state updated successfully');
                } catch (error) {
                    console.error('[Frontend] Failed to update backend thinking mode:', error);
                }
                this.updateThinkingEffortUI();
            });
        }

        // Vision toggle (mmproj on/off at spawn). Backend persists the
        // choice in user_settings; the running server keeps its current
        // projector until the next model load.
        const visionToggle = document.getElementById('vision-mode-toggle-picker');
        if (visionToggle) {
            visionToggle.checked = this.visionEnabled;
            visionToggle.addEventListener('change', async (e) => {
                this.visionEnabled = e.target.checked;
                localStorage.setItem('visionEnabled', String(this.visionEnabled));
                this._visionCapable = null; // capability gate depends on it
                try {
                    await tauriClient.setVisionEnabled(this.visionEnabled);
                } catch (error) {
                    console.error('[Frontend] Failed to update vision mode:', error);
                }
            });
            // Backend user_settings is authoritative: sync the checkbox
            // (and localStorage) with the persisted value on startup.
            tauriClient.getUserSettings()
                .then((us) => {
                    if (us && typeof us.vision_enabled === 'boolean') {
                        this.visionEnabled = us.vision_enabled;
                        localStorage.setItem('visionEnabled', String(this.visionEnabled));
                        visionToggle.checked = this.visionEnabled;
                        this._visionCapable = null;
                    }
                })
                .catch(() => {});
        }

        // MTP toggle (speculative decoding on/off at spawn). Backend
        // persists the choice in user_settings; the running server is
        // restarted in the background only when the loaded model has a
        // NextN head.
        const mtpToggle = document.getElementById('mtp-mode-toggle-picker');
        if (mtpToggle) {
            mtpToggle.checked = this.mtpEnabled;
            mtpToggle.addEventListener('change', async (e) => {
                this.mtpEnabled = e.target.checked;
                localStorage.setItem('mtpEnabled', String(this.mtpEnabled));
                try {
                    await tauriClient.setMtpEnabled(this.mtpEnabled);
                } catch (error) {
                    console.error('[Frontend] Failed to update MTP mode:', error);
                }
            });
            // Backend user_settings is authoritative: sync the checkbox
            // (and localStorage) with the persisted value on startup.
            tauriClient.getUserSettings()
                .then((us) => {
                    if (us && typeof us.mtp_enabled === 'boolean') {
                        this.mtpEnabled = us.mtp_enabled;
                        localStorage.setItem('mtpEnabled', String(this.mtpEnabled));
                        mtpToggle.checked = this.mtpEnabled;
                    }
                })
                .catch(() => {});
        }

        // Model-picker header: click toggles the feature legend
        // (thinking / vision / MTP descriptions).
        const pickerHeader = document.getElementById('model-picker-header');
        const pickerLegend = document.getElementById('model-picker-legend');
        if (pickerHeader && pickerLegend) {
            pickerHeader.addEventListener('click', () => {
                pickerLegend.classList.toggle('hidden');
            });
        }
    }

    updateCurrentModelDisplay() {
        const currentModelName = document.getElementById('current-model-name');
        if (!currentModelName) return;
        // A conversation may pin its own model (workspace default or manual
        // pick); sendMessage switches to it, so the bar must show the pin
        // immediately — not wait for the first message.
        const conv = this.conversations?.find(c => c.id === this.currentConversationId);
        const rawModel = conv?.model || this.currentModel;
        const displayModel = rawModel && rawModel !== 'None' ? rawModel : '';
        if (displayModel) {
            // Don't truncate - let CSS handle overflow
            currentModelName.textContent = formatModelDisplayName(displayModel);
        } else {
            currentModelName.textContent = t('No model');
        }
    }

    // ---- Autonomy level (Smart / Ask / Bypass) — unified agent mode ----

    loadPermissionLevel() {
        let level = 'standard';
        try {
            const saved = JSON.parse(localStorage.getItem('auralyne_permission_level') || '{}');
            if (['ask', 'standard', 'bypass'].includes(saved.level)) {
                level = saved.level;
            }
        } catch (e) { /* corrupted */ }
        this.permissionLevel = level;
        this.syncPermissionLevelFromBackend();
        this.applyPermissionLevelUI();
    }

    // The backend store is authoritative for enforcement — adopt it if it
    // differs from the localStorage cache.
    async syncPermissionLevelFromBackend() {
        try {
            const mode = await tauriClient.getPermissionMode();
            if (mode && ['ask', 'standard', 'bypass'].includes(mode) && mode !== this.permissionLevel) {
                this.permissionLevel = mode;
                localStorage.setItem('auralyne_permission_level', JSON.stringify({ level: mode }));
                this.applyPermissionLevelUI();
            }
        } catch (e) {
            // Backend unreachable — keep the localStorage value.
        }
    }

    selectPermissionLevel(level) {
        if (!['ask', 'standard', 'bypass'].includes(level)) return;
        this.permissionLevel = level;
        localStorage.setItem('auralyne_permission_level', JSON.stringify({ level }));
        tauriClient.setPermissionMode(level).catch(err => {
            console.error('[PERMISSIONS] Failed to set permission level:', err);
        });
        this.applyPermissionLevelUI();
    }

    applyPermissionLevelUI() {
        document.querySelectorAll('.permission-level').forEach(el => {
            el.classList.toggle('selected', el.dataset.level === this.permissionLevel);
        });
    }

    loadModeSettings() {
        // Unified agent mode: there is no Ask/Code picker anymore — every
        // conversation runs with the full toolset and the autonomy level
        // (Smart/Ask/Bypass) controls approvals instead.
        this.currentMode = 'code';
        this.loadPermissionLevel();
    }

    // Auto-grow the message textarea with its content, capped by the CSS
    // max-height (~5 visible lines); beyond that it scrolls internally.
    // ------------------------------------------------------------------
    // Composer input shim
    //
    // #message-input is a <div contenteditable> (replaced the textarea so
    // skill mentions can sit inline in the text flow). Everything else in
    // the app still uses the textarea API, so this installs compatible
    // .value / .selectionStart / .selectionEnd / .setSelectionRange on the
    // element. Mention islands (.skill-mention, contenteditable=false)
    // are excluded from the serialized value — they are UI, not prompt.
    // ------------------------------------------------------------------
    _installMessageInputShim() {
        const input = document.getElementById('message-input');
        if (!input || input.__ceShimInstalled) return;
        input.__ceShimInstalled = true;

        const BLOCK_TAGS = new Set([
            'DIV', 'P', 'LI', 'BLOCKQUOTE', 'PRE',
            'H1', 'H2', 'H3', 'H4', 'H5', 'H6',
            'UL', 'OL', 'TABLE', 'THEAD', 'TBODY', 'TR',
            'SECTION', 'ARTICLE', 'HEADER', 'FOOTER', 'HR',
        ]);
        const isMention = (n) =>
            !!n && n.nodeType === Node.ELEMENT_NODE
            && n.classList && n.classList.contains('skill-mention');

        // Serialized text of a node — mentions contribute nothing.
        const nodeText = (node) => {
            if (node.nodeType === Node.TEXT_NODE) return node.data;
            if (node.nodeType !== Node.ELEMENT_NODE || isMention(node)) return '';
            if (node.tagName === 'BR') return '\n';
            let s = '';
            node.childNodes.forEach(ch => { s += nodeText(ch); });
            if (BLOCK_TAGS.has(node.tagName)) s += '\n';
            return s;
        };
        const serialize = () => {
            let s = '';
            input.childNodes.forEach(ch => { s += nodeText(ch); });
            return s;
        };
        // Serialized length of a node (same rules as nodeText).
        const nodeLen = (node) => nodeText(node).length;

        // Serialized offset of a DOM position (node, offset).
        const offsetOfPosition = (node, offset) => {
            if (node === input) {
                let len = 0;
                const kids = input.childNodes;
                for (let i = 0; i < offset && i < kids.length; i++) {
                    len += nodeLen(kids[i]);
                }
                return len;
            }
            let len = 0;
            let found = false;
            const visit = (n) => {
                if (found) return;
                if (n === node) {
                    if (n.nodeType === Node.TEXT_NODE) {
                        len += Math.min(offset, n.data.length);
                    } else if (n.nodeType === Node.ELEMENT_NODE) {
                        for (let i = 0; i < offset && i < n.childNodes.length; i++) {
                            len += nodeLen(n.childNodes[i]);
                        }
                    }
                    found = true;
                    return;
                }
                if (n.nodeType === Node.TEXT_NODE) { len += n.data.length; return; }
                if (n.nodeType !== Node.ELEMENT_NODE || isMention(n)) return;
                if (n.tagName === 'BR') { len += 1; return; }
                for (const ch of n.childNodes) { visit(ch); if (found) return; }
                if (BLOCK_TAGS.has(n.tagName)) len += 1;
            };
            for (const ch of input.childNodes) { visit(ch); if (found) break; }
            return found ? len : serialize().length;
        };

        // Last editable text position — fallback caret target.
        const lastTextPosition = () => {
            const walker = document.createTreeWalker(input, NodeFilter.SHOW_TEXT);
            let last = null, n;
            while ((n = walker.nextNode())) {
                if (!n.parentElement || !n.parentElement.closest('.skill-mention')) last = n;
            }
            return last ? [last, last.data.length] : [input, input.childNodes.length];
        };

        // DOM position (node, offset) for a serialized offset.
        const positionAtOffset = (target) => {
            let remaining = Math.max(0, target);
            let result = null;
            const visit = (n) => {
                if (result) return;
                if (n.nodeType === Node.TEXT_NODE) {
                    const l = n.data.length;
                    if (remaining <= l) { result = [n, remaining]; return; }
                    remaining -= l;
                    return;
                }
                if (n.nodeType !== Node.ELEMENT_NODE || isMention(n)) return;
                if (n.tagName === 'BR') {
                    if (remaining === 0) {
                        const parent = n.parentNode;
                        result = [parent, [...parent.childNodes].indexOf(n)];
                    } else {
                        remaining -= 1;
                    }
                    return;
                }
                for (const ch of n.childNodes) { visit(ch); if (result) return; }
                if (BLOCK_TAGS.has(n.tagName)) {
                    if (remaining === 0) {
                        // Caret just before this block's trailing newline:
                        // put it at the end of the block's content.
                        const last = n.lastChild;
                        result = (last && last.nodeType === Node.TEXT_NODE)
                            ? [last, last.data.length]
                            : [n, n.childNodes.length];
                    } else {
                        remaining -= 1;
                    }
                }
            };
            for (const ch of input.childNodes) { visit(ch); if (result) break; }
            return result || lastTextPosition();
        };

        Object.defineProperty(input, 'value', {
            get: serialize,
            set(v) {
                // Keep skill mentions: they belong to the conversation,
                // not to the draft (same as the old chip row, which
                // survived value='' clears after a send).
                const mentions = [...input.childNodes].filter(isMention);
                input.textContent = '';
                const text = String(v ?? '');
                if (text) {
                    const frag = document.createDocumentFragment();
                    text.split('\n').forEach((line, i) => {
                        if (i > 0) frag.appendChild(document.createElement('br'));
                        frag.appendChild(document.createTextNode(line));
                    });
                    input.appendChild(frag);
                }
                const ref = input.firstChild;
                mentions.forEach(m => input.insertBefore(m, ref));
                syncEmptyClass();
                // Keep the caret usable: mentions are zero-width in the
                // serialized text, so the end of the value is the position
                // right after the last mention — never before it. Callers
                // that need a different caret override it right after.
                if (document.activeElement === input) {
                    const end = serialize().length;
                    input.setSelectionRange(end, end);
                }
            },
            configurable: true,
        });

        const selOffset = (which) => {
            const sel = window.getSelection();
            if (!sel || !sel.rangeCount) return serialize().length;
            const node = which === 'start' ? sel.anchorNode : sel.focusNode;
            const off = which === 'start' ? sel.anchorOffset : sel.focusOffset;
            if (!node || (node !== input && !input.contains(node))) return serialize().length;
            return offsetOfPosition(node, off);
        };
        Object.defineProperty(input, 'selectionStart', {
            get: () => Math.min(selOffset('start'), selOffset('end')),
            set(v) { input.setSelectionRange(v, v); },
            configurable: true,
        });
        Object.defineProperty(input, 'selectionEnd', {
            get: () => Math.max(selOffset('start'), selOffset('end')),
            set(v) { input.setSelectionRange(input.selectionStart, v); },
            configurable: true,
        });
        input.setSelectionRange = (start, end = start) => {
            input.focus();
            const sel = window.getSelection();
            const [sn, so] = positionAtOffset(start);
            const [en, eo] = positionAtOffset(end);
            try {
                sel.setBaseAndExtent(sn, so, en, eo);
            } catch (_) {
                const r = document.createRange();
                r.setStart(sn, so);
                r.setEnd(en, eo);
                sel.removeAllRanges();
                sel.addRange(r);
            }
        };

        // Placeholder state: contenteditable leaves stray <br>/<div>
        // behind when emptied, so :empty alone is unreliable — mirror
        // the serialized text emptiness into a class.
        const syncEmptyClass = () => {
            // Mentions count as visible content — no placeholder over them.
            const empty = serialize().trim() === ''
                && !input.querySelector('.skill-mention');
            input.classList.toggle('is-empty', empty);
        };
        input.addEventListener('input', syncEmptyClass);
        input.__syncEmptyClass = syncEmptyClass;
        syncEmptyClass();

        // Skill-mention sync: mentions are contenteditable=false islands —
        // if the user deletes one, deactivate the skill instead of leaving
        // an invisible active skill; if a mention is missing while its
        // skill is still active, restore it.
        input.addEventListener('input', () => {
            const present = new Set(
                [...input.querySelectorAll('.skill-mention')]
                    .map(m => m.dataset.skillId)
            );
            let changed = false;
            for (const s of [...(this.activeSkills || [])]) {
                if (!present.has(s.id)) {
                    changed = true;
                    this.deactivateSkill(s.id);
                }
            }
            if (!changed) {
                const missing = (this.activeSkills || [])
                    .filter(s => !present.has(s.id));
                if (missing.length) this.renderSkillChips();
            }
        });
    }

    autoResizeMessageInput() {
        const input = document.getElementById('message-input');
        if (!input) return;
        input.style.height = 'auto';
        const maxH = 120;
        const target = Math.min(input.scrollHeight, maxH);
        input.style.height = target + 'px';
        input.style.overflowY = input.scrollHeight > maxH ? 'auto' : 'hidden';
    }

    updateSendButtonState() {
        const sendBtn = document.getElementById('send-btn');
        if (!sendBtn) return;

        // Remove all states
        sendBtn.classList.remove('disabled', 'generating', 'switching', 'ready');
        sendBtn.removeAttribute('title');

        // Reset icon
        const sendIcon = sendBtn.querySelector('.send-icon');
        const stopIcon = sendBtn.querySelector('.stop-icon');
        if (sendIcon) sendIcon.classList.remove('hidden');
        if (stopIcon) stopIcon.classList.add('hidden');

        // An edited message awaiting resend turns the button back into a
        // send action: clicking it interrupts the running generation.
        const editResend = this.isGenerating && this._pendingMessageEdit;

        if (this.isGenerating && !editResend) {
            // Generating state - show stop button
            sendBtn.classList.add('generating');
            sendBtn.title = t('Stop generation');
            if (sendIcon) sendIcon.classList.add('hidden');
            if (stopIcon) stopIcon.classList.remove('hidden');
        } else if (this.isSwitchingModel || this.modelStatus === 'loading') {
            // Model is loading: sending stays possible, the message is queued
            // and dispatched automatically once the model is ready.
            sendBtn.classList.remove('disabled');
            sendBtn.classList.add('switching');
            sendBtn.title = t('Loading model - your message will be sent automatically');
        } else {
            // Normal state - check if input has content AND model is ready
            const input = document.getElementById('message-input');
            const hasContent = input && input.value.trim().length > 0;
            const modelReady = this.modelStatus === 'ready';

            if (!hasContent || !modelReady) {
                sendBtn.classList.add('disabled');
                sendBtn.title = modelReady ? t('Type a message') : t('Loading model...');
            } else {
                // Ready to send - with content and model ready
                sendBtn.classList.add('ready');
                sendBtn.title = t('Send');
            }
        }
    }

    stopGeneration() {
        console.log('[GENERATION] Stopping generation');
        // Tell the backend to cancel: generate_stream drops the HTTP connection
        // and llama-server stops decoding within ~1s (no process kill).
        tauriClient.cancelGeneration().catch(err => {
            console.warn('[GENERATION] cancel_generation failed:', err);
        });
        if (this.abortController) {
            this.abortController.abort();
            this.abortController = null;
        }
        const viewingGen = this._isViewingGeneration();
        this.setGenerating(false);
        this._genEventQueue = null;
        this.generationConversationId = null;
        this.endStreamScroll();
        this.updateSendButtonState();
        if (viewingGen) {
            this.hideWorkingIndicator();
            this.finalizeToolTimeline('cancelled');
            this.markGenerationInterrupted();

            // Finalize whatever code blocks were streamed before the stop.
            const stopMessagesContent = document.getElementById('messages-content');
            const stopLastMessage = stopMessagesContent?.querySelector('.message.assistant:last-child');
            if (stopLastMessage) this.enhanceCodeBlocks(stopLastMessage);

            // Remove the loading indicator from the last assistant message
            const messagesContent = document.getElementById('messages-content');
            if (messagesContent) {
                const lastMessage = messagesContent.lastElementChild;
                if (lastMessage && lastMessage.classList.contains('message') && lastMessage.classList.contains('assistant')) {
                    const loadingIndicator = lastMessage.querySelector('.loading-indicator');
                    if (loadingIndicator) {
                        loadingIndicator.remove();
                    }
                }
            }
        } else {
            this.resetToolTimeline();
        }
    }

    markGenerationInterrupted() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage || lastMessage.querySelector('.generation-interrupted')) return;
        const note = document.createElement('div');
        note.className = 'generation-interrupted';
        note.textContent = t('Generation interrupted');
        lastMessage.appendChild(note);
    }

    initMessageControls() {
        console.log('Initializing message controls...');
        
        // Send button
        const sendBtn = document.getElementById('send-btn');
        if (sendBtn) {
            sendBtn.addEventListener('click', () => {
                // While an edited message is pending resend, the button acts
                // as "send" (interrupt + resend) instead of "stop".
                if (this.isGenerating && !this._pendingMessageEdit) {
                    this.stopGeneration();
                } else {
                    this.sendMessage();
                }
            });
        }
        
        // Settings modal
        const settingsClose = document.getElementById('settings-close');
        if (settingsClose) {
            settingsClose.addEventListener('click', () => this.closeSettingsModal());
        }

        // Reset installation button
        const resetBtn = document.getElementById('reset-installation-btn');
        if (resetBtn) {
            resetBtn.addEventListener('click', () => this.handleResetInstallation());
        }
        
        // Delete all conversations button
        const deleteAllBtn = document.getElementById('delete-all-conversations-btn');
        if (deleteAllBtn) {
            deleteAllBtn.addEventListener('click', () => this.deleteAllConversations());
        }
        
        // Workspace modal
        document.getElementById('ws-modal-cancel')?.addEventListener('click', () => this.closeWorkspaceModal());
        document.getElementById('ws-modal-save')?.addEventListener('click', () => this.saveWorkspaceModal());
        document.getElementById('ws-modal-archive')?.addEventListener('click', async () => {
            if (!this.editingWorkspaceId) return;
            const ws = this.workspaces.find(w => w.id === this.editingWorkspaceId);
            await this.archiveWorkspace(this.editingWorkspaceId, !ws?.archived_at);
            this.closeWorkspaceModal();
        });
        document.getElementById('ws-modal-delete')?.addEventListener('click', async () => {
            if (!this.editingWorkspaceId) return;
            const id = this.editingWorkspaceId;
            this.closeWorkspaceModal();
            await this.deleteWorkspace(id);
        });
        document.getElementById('ws-folder-browse')?.addEventListener('click', () => this.browseWorkspaceFolder());
        document.getElementById('ws-file-attach')?.addEventListener('click', () => this.attachWorkspaceFiles());
        document.getElementById('ws-export-json')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'json'));
        document.getElementById('ws-export-md')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'markdown'));
        document.getElementById('ws-export-pdf')?.addEventListener('click', () => this.exportWorkspaceAs(this.editingWorkspaceId, 'pdf'));
        document.getElementById('ws-import')?.addEventListener('click', () => this.importWorkspaceFile());
        const wsModal = document.getElementById('workspace-modal');
        wsModal?.addEventListener('click', (e) => {
            if (e.target === wsModal) this.closeWorkspaceModal();
        });
        document.getElementById('ws-name')?.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') this.saveWorkspaceModal();
        });

        // Close modal on overlay click
        const settingsModal = document.getElementById('settings-modal');
        if (settingsModal) {
            settingsModal.addEventListener('click', (e) => {
                if (e.target === settingsModal) {
                    this.closeSettingsModal();
                }
            });
        }

        // Initialize current model display
        this.updateCurrentModelDisplay();
        
        // Message input
        const messageInput = document.getElementById('message-input');
        if (messageInput) {
            messageInput.addEventListener('keydown', (e) => {
                // The "/" skill menu captures navigation/selection keys
                // before they can trigger send or newline behavior.
                if (this.skillMenuKeydown(e)) return;
                if (e.key === 'Enter' && !e.shiftKey) {
                    e.preventDefault();
                    this.sendMessage();
                }
            });

            messageInput.addEventListener('input', () => {
                // Clearing the input cancels the pending edit-resend intent:
                // a later send must not silently interrupt a generation.
                if (!messageInput.value.trim()) {
                    this._pendingMessageEdit = false;
                }
                this.updateSendButtonState();
                this.updateSkillMenu();
            });

            messageInput.addEventListener('click', () => this.updateSkillMenu());
            messageInput.addEventListener('keyup', (e) => {
                if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) {
                    this.updateSkillMenu();
                }
            });
        }

        // Clicking anywhere outside the composer closes the "/" menu.
        document.addEventListener('mousedown', (e) => {
            const menu = document.getElementById('skill-menu');
            const input = document.getElementById('message-input');
            if (!menu || menu.classList.contains('hidden')) return;
            if (menu.contains(e.target) || input?.contains(e.target)) return;
            this.hideSkillMenu();
        });
        
        // Search input
        const searchInput = document.getElementById('search-input');
        if (searchInput) {
            searchInput.addEventListener('input', (e) => {
                this.filterConversations(e.target.value);
            });
        }
    }
    
    filterConversations(query) {
        const conversationList = document.getElementById('history-list');
        if (!conversationList) return;
        
        const items = conversationList.querySelectorAll('.history-item');
        items.forEach(item => {
            const title = item.querySelector('.conversation-title');
            if (title) {
                const text = title.textContent.toLowerCase();
                const matches = text.includes(query.toLowerCase());
                item.style.display = matches ? 'flex' : 'none';
            }
        });
    }

    updateCurrentModelDisplay() {
        const currentModelName = document.getElementById('current-model-name');
        if (!currentModelName) return;
        // A conversation may pin its own model (workspace default or manual
        // pick); sendMessage switches to it, so the bar must show the pin
        // immediately — not wait for the first message.
        const conv = this.conversations?.find(c => c.id === this.currentConversationId);
        const rawModel = conv?.model || this.currentModel;
        const displayModel = rawModel && rawModel !== 'None' ? rawModel : '';
        if (displayModel) {
            // Don't truncate - let CSS handle overflow
            currentModelName.textContent = formatModelDisplayName(displayModel);
        } else {
            currentModelName.textContent = t('No model');
        }
    }

    // Auto-fit confirmation: shown when a model does not fit the GPU at
    // the requested inference settings. Accepting lets Auralyne reduce
    // the context (down to 4096) and maximize GPU offload itself;
    // declining loads the model with llama.cpp defaults instead.
    _promptModelFit(fit, onAccept, onDecline) {
        const fmtGB = (b) => (b / 1024 ** 3).toFixed(1);
        const total = (fit.weights_bytes || 0) + (fit.mmproj_bytes || 0);
        const parts = [];
        if (fit.ctx_reduced) {
            parts.push(t('context reduced from {from} to {to} tokens (min 4096)', { from: fit.requested_ctx, to: fit.ctx_size }));
        }
        if (fit.n_cpu_moe > 0) {
            parts.push(t('MoE model: experts of the first {n} layers stay in RAM, the rest on GPU', { n: fit.n_cpu_moe }));
        } else if (fit.partial_offload) {
            parts.push(t('part of the weights will stay in RAM — the GPU will still compute at maximum'));
        } else if (!fit.fits_on_gpu) {
            parts.push(t('the model does not fully fit in VRAM'));
        }
        if (fit.ctx_size === fit.requested_ctx && fit.fits_on_gpu) {
            parts.push(t('inference parameters adjusted automatically'));
        }
        notifications.confirmation({
            title: t('Model too large for GPU'),
            description: t('Total weights: {gb} GB (GGUF{mmproj}). {parts} Do you want Auralyne to automatically adjust the inference parameters?', {
                gb: fmtGB(total),
                mmproj: fit.mmproj_bytes ? ' + mmproj' : '',
                parts: parts.join('. '),
            }),
            persistent: true,
            actions: [
                { label: t('Yes, auto-fit'), onClick: onAccept, primary: true },
                { label: t('No, load as-is'), onClick: onDecline },
            ],
        });
    }

    // Handles a `needs_fit` switch_model response: restores the previous
    // model display and shows the auto-fit confirmation. Returns true
    // when the switch was aborted pending user choice.
    async _handleNeedsFit(res, modelId, displayName, provider, previousModel) {
        if (!res || res.status !== 'needs_fit' || !res.fit) return false;
        this.currentModel = previousModel;
        this.baseModel = previousModel;
        // The aborted switch never touched the server: restore 'ready'
        // only when llama-server actually answers, otherwise stay
        // 'loading' so the health poll does not fire a bogus
        // "llama.cpp unreachable" popup while it is simply off.
        let serverUp = false;
        try {
            serverUp = (await fetch('http://127.0.0.1:8080/health')).ok;
        } catch (e) { /* server not running */ }
        this.modelStatus = serverUp ? 'ready' : 'loading';
        this.isSwitchingModel = false;
        this.updateCurrentModelDisplay();
        this.updateSendButtonState();
        this._promptModelFit(
            res.fit,
            () => this.selectModel(modelId, displayName, provider, true),
            () => this.selectModel(modelId, displayName, provider, false),
        );
        return true;
    }

    async selectModel(modelId, displayName, provider, autoFit) {
        const previousModel = this.currentModel;
        try {
            // Auto-fit gate: when the target model does not fit the GPU at
            // the requested settings, ask once before switching. autoFit
            // undefined = ask, true = accepted, false = declined.
            if (autoFit === undefined) {
                const virtualMap = {
                    'Fast': 'Qwen3-1.7B.gguf',
                    'Balanced': 'Qwen3-4B.gguf',
                    'Code': 'Qwen2.5-Coder-7B.gguf'
                };
                const fitTarget = provider === 'virtual' ? virtualMap[modelId] : modelId;
                if (fitTarget) {
                    try {
                        const fit = await modelService.checkFit(fitTarget);
                        if (fit && fit.needs_fit && fit.fit) {
                            this._promptModelFit(
                                fit.fit,
                                () => this.selectModel(modelId, displayName, provider, true),
                                () => this.selectModel(modelId, displayName, provider, false),
                            );
                            return;
                        }
                    } catch (e) {
                        console.warn('[FIT] check_model_fit failed, proceeding without gate:', e);
                    }
                }
            }

            // Update UI immediately
            this.currentModel = displayName;
            this.baseModel = displayName;
            this._visionCapable = null; // vision support is per-model
            this.modelStatus = 'loading';
            this.isSwitchingModel = true;
            this.updateCurrentModelDisplay();
            this.updateSendButtonState();

            // switch_model reports whether llama-server actually booted
            // (false = lazy start, model selected but not loaded yet).
            let switchResult = null;

            if (provider === 'virtual') {
                // Map virtual models to actual model files
                const virtualToActual = {
                    'Fast': 'Qwen3-1.7B.gguf',
                    'Balanced': 'Qwen3-4B.gguf',
                    'Code': 'Qwen2.5-Coder-7B.gguf'
                };
                const actualModel = virtualToActual[modelId];
                if (actualModel) {
                    // Try to switch to the actual model
                    try {
                        const res = await modelService.switch(actualModel, autoFit);
                        switchResult = res;
                        if (await this._handleNeedsFit(res, modelId, displayName, provider, previousModel)) {
                            return;
                        }
                    } catch (error) {
                        console.error('Failed to switch model:', error);
                        notifications.error({
                            title: `Model ${displayName} unavailable`,
                            description: t('This model is not available locally. Please download it first.'),
                        });
                        this.modelStatus = 'error';
                        this.isSwitchingModel = false;
                        this.updateSendButtonState();
                        return;
                    }
                }
            } else {
                // Local model - use switch to reload llama.cpp with the new model
                try {
                    const res = await modelService.switch(modelId, autoFit);
                    switchResult = res;
                    if (await this._handleNeedsFit(res, modelId, displayName, provider, previousModel)) {
                        return;
                    }
                    console.log('Model switched successfully to:', modelId);
                    if (res && res.fit && res.fit.needs_fit) {
                        const f = res.fit;
                        notifications.info({
                            title: t('Inference settings adjusted'),
                            description: f.ctx_reduced
                                ? t('Context reduced to {ctx} tokens{partial}.', { ctx: f.ctx_size, partial: f.partial_offload ? ' — ' + t('partial GPU/RAM offload') : '' })
                                : f.n_cpu_moe > 0
                                    ? t('MoE experts of the first {n} layers in RAM, rest on GPU.', { n: f.n_cpu_moe })
                                    : t('GPU offload optimized automatically.'),
                        });
                    }
                } catch (error) {
                    console.error('Failed to switch model:', error);
                    notifications.error({
                        title: `Failed to load ${displayName}`,
                        description: String(error && error.message ? error.message : error),
                        duration: 10000,
                    });
                    this.modelStatus = 'error';
                    this.isSwitchingModel = false;
                    this.updateSendButtonState();
                    return;
                }
            }

            // Model is now ready — unless the backend reports the server
            // was NOT running and stays lazy: then the model is selected
            // but llama-server has not booted. Keep 'loading' so the health
            // poll does not fire a bogus "llama.cpp unreachable" popup;
            // sending still works (the first message spawns the server).
            this.modelStatus = (switchResult && switchResult.server_running === false) ? 'loading' : 'ready';
            this.isSwitchingModel = false;
            this.engineKind = 'local';
            this.updateSendButtonState();
            this.updateEngineCapabilityToggles(this._lastCapabilities);

            // The health check may have fired while isSwitchingModel was still
            // true and skipped the queue; dispatch pending messages now.
            this.flushModelQueue();

            // Check model capabilities and update thinking mode accordingly
            // Load model-specific thinking preference before validation
            const modelSpecificThinkingMode = localStorage.getItem(`thinkingMode_${displayName}`);
            if (modelSpecificThinkingMode !== null) {
                this.savedThinkingMode = modelSpecificThinkingMode === 'true';
            }
            await this.updateThinkingModeForModel();

            // Refresh the model list to show updated active state
            this.loadModelsForPicker();

        } catch (error) {
            console.error('Failed to select model:', error);
            this.modelStatus = 'error';
            this.isSwitchingModel = false;
            this.updateSendButtonState();
        }
    }
    
    // Select an API (BYOK) model. The backend stops llama.cpp, persists the
    // engine selection, and switches the generation path — no local server
    // boot is needed, so the model is usable immediately.
    async selectApiModelEntry(providerId, modelId, displayName) {
        const entry = (this.apiModels || []).find(m => m.provider_id === providerId && m.model_id === modelId);
        const providerName = entry?.provider_name || providerId;
        const fullLabel = `${providerName} / ${displayName}`;
        try {
            this.currentModel = fullLabel;
            this.baseModel = fullLabel;
            this._visionCapable = null;
            this.engineKind = 'api';
            this.modelStatus = 'loading';
            this.isSwitchingModel = true;
            this.updateCurrentModelDisplay();
            this.updateSendButtonState();

            await providerService.selectApi(providerId, modelId);

            this.modelStatus = 'ready';
            this.isSwitchingModel = false;
            this.updateSendButtonState();
            this.flushModelQueue();
            // Reflect the engine switch in the picker toggles immediately;
            // updateThinkingModeForModel refines them once caps arrive.
            this.updateEngineCapabilityToggles(this._lastCapabilities);
            await this.updateThinkingModeForModel();
            this.loadModelsForPicker();
        } catch (error) {
            console.error('Failed to select API model:', error);
            notifications.error({
                title: t('Failed to select model'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
            this.modelStatus = 'error';
            this.isSwitchingModel = false;
            this.updateSendButtonState();
        }
    }

    async selectRecommendedModel(profile) {
        try {
            await modelService.enableAutomaticRouting();

            // Update the display based on profile
            const modeDisplay = document.getElementById('model-mode-display');
            if (modeDisplay) {
                const profileNames = {
                    'Fast': 'Fast',
                    'Intelligent': 'Balanced',
                    'Code': 'Code'
                };
                modeDisplay.textContent = profileNames[profile] || profile;
            }

            // Close the popover
            const modelPopover = document.getElementById('model-popover');
            if (modelPopover) {
                modelPopover.classList.remove('open');
            }

            // Check model capabilities and update thinking mode
            await this.updateThinkingModeForModel();

        } catch (error) {
            console.error('Failed to select recommended model:', error);
        }
    }

    // Settings and Marketplace are full-page overlays; the sidebar stays
    // visible and acts as the way back to the chat.
    closeOverlayPanels() {
        const wasOpen = settingsPanel.isOpen || marketplacePanel.isOpen || skillsPanel.isOpen;
        if (settingsPanel.isOpen) settingsPanel.close();
        if (marketplacePanel.isOpen) marketplacePanel.close();
        if (skillsPanel.isOpen) {
            skillsPanel.close();
            this._skillCatalog = null; // skills may have been added/removed
        }
        if (wasOpen) this.restoreNavAfterOverlay();
    }

    // Overlay pages keep the sidebar exactly as the user left it: collapsed
    // stays collapsed, closed rail stays a 64px icon strip, open panel stays
    // open. The .overlay-open class (set by the panels) already raises the
    // sidebar above the page — nothing else to do here.
    enterOverlayNavMode() {
    }

    restoreNavAfterOverlay() {
        const welcomeActive = !!document.getElementById('welcome-screen')
            ?.classList.contains('active');
        this.applyWelcomeNavMode(welcomeActive);
    }

    handleNavAction(action) {
        // The marketplace overlay hosts TWO sidebar entries: 'marketplace'
        // (model library) and 'skills' (extensions/plugins deep-link).
        // libraryPage tells them apart — clicking 'marketplace' while the
        // plugins view is open must NOT early-return, it switches to home.
        const onPluginsView = marketplacePanel.isOpen
            && marketplacePanel.libraryPage === 'plugins';
        // Clicking the tab you're already on must not reload the page.
        if ((action === 'settings' && settingsPanel.isOpen)
            || (action === 'marketplace' && marketplacePanel.isOpen && !onPluginsView)
            || (action === 'skills' && onPluginsView)) {
            return;
        }
        // Switching between the two overlays keeps the sidebar in overlay
        // mode — restoring then re-entering it would flicker for nothing.
        const overlayWasOpen = settingsPanel.isOpen || marketplacePanel.isOpen || skillsPanel.isOpen;
        const isOverlayAction = action === 'settings' || action === 'marketplace' || action === 'skills';
        if (settingsPanel.isOpen) settingsPanel.close();
        if (marketplacePanel.isOpen) marketplacePanel.close();
        if (skillsPanel.isOpen) {
            skillsPanel.close();
            this._skillCatalog = null;
        }
        if (!overlayWasOpen || !isOverlayAction) {
            this.restoreNavAfterOverlay();
        }
        switch(action) {
            case 'new-chat':
                this.newConversation();
                break;
            case 'new-workspace':
                this.openWorkspaceModal(null);
                break;
            case 'marketplace':
                this.enterOverlayNavMode();
                marketplacePanel.open();
                break;
            case 'skills':
                // Extensions (skills/tools/packs/MCP) live inside the
                // marketplace now — the sidebar entry deep-links there.
                this.enterOverlayNavMode();
                marketplacePanel.openPlugins();
                break;
            case 'settings':
                this.enterOverlayNavMode();
                this.openSettingsModal();
                break;
        }
    }

    async handleFileUpload() {
        try {
            const selectedFiles = await tauriClient.openFileDialog();
            console.log('[File Upload] Selected files:', selectedFiles);

            if (selectedFiles && selectedFiles.length > 0) {
                // Persisted attachments need a conversation id.
                if (!this.currentConversationId) {
                    await this.newConversation();
                }
                if (!this.currentConversationId) return;

                // Optimistic pass: every chip appears immediately, then all
                // files persist in parallel and get their DB id patched in.
                const pending = [];
                const normPath = (p) => String(p || '').toLowerCase();
                for (const file of selectedFiles) {
                    // Skip files already pinned to this chat.
                    if (this.attachedFiles.some(f => normPath(f.path) === normPath(file.path))) {
                        continue;
                    }
                    // Same media gate as drag & drop: images, videos and
                    // audio require a multimodal model with Vision on.
                    const fileMediaKind = this.mediaKindOfFile(file);
                    if (fileMediaKind) {
                        const refusal = await this.mediaRefusalKind(fileMediaKind);
                        if (refusal) {
                            const noun = { image: 'an image', video: 'a video', audio: 'an audio file' }[fileMediaKind] || 'media';
                            if (refusal === 'disabled') {
                                notifications.warning({
                                    title: t('Vision disabled'),
                                    description: t('This model supports multimodal input but it is disabled. Enable it to send images, videos and audio.'),
                                    duration: 0,
                                    persistent: true,
                                    actions: [
                                        { label: t('Enable vision'), primary: true, onClick: () => this.enableVision() },
                                    ],
                                });
                            } else {
                                notifications.warning({
                                    title: t('Multimodal not supported'),
                                    description: `${file.name || 'This file'} is ${noun} — the current model does not support ${fileMediaKind} analysis.`,
                                    duration: 6000,
                                });
                            }
                            continue;
                        }
                    }
                    const localId = `local_${Date.now()}_${Math.random().toString(36).slice(2, 9)}`;
                    this.attachedFiles.push({
                        id: localId,
                        name: file.name,
                        path: file.path,
                        size: file.size,
                        extension: file.extension,
                        type: 'file',
                        pending: true
                    });
                    pending.push({ file, localId });
                }
                this.renderAttachedFiles();

                await Promise.all(pending.map(async ({ file, localId }) => {
                    try {
                        const dbId = await attachmentService.add(this.currentConversationId, file.path);
                        const item = this.attachedFiles.find(f => f.id === localId);
                        if (item) {
                            item.id = dbId;
                            item.pending = false;
                        }
                    } catch (e) {
                        console.warn('[File Upload] Failed to persist attachment:', e);
                        // Keep the chip usable for this session even if the
                        // DB write failed — same fallback as before.
                        const item = this.attachedFiles.find(f => f.id === localId);
                        if (item) item.pending = false;
                    }
                }));

                // Update UI
                this.renderAttachedFiles();
                this.loadAttachments();
                this.loadConversations();

                this.closeAttachSheet();
            }
        } catch (error) {
            console.error('[File Upload] Error:', error);
            notifications.error({
                title: t('File selection failed'),
                description: String(error?.message || error),
            });
        }
    }

    async handleFolderUpload() {
        try {
            const folderPath = await tauriClient.openProjectDialog();
            console.log('[Project Upload] Selected folder path:', folderPath);

            if (folderPath) {
                await this.attachFolderPath(folderPath);
            }
        } catch (error) {
            console.error('[Project Upload] Error:', error);
            const errorMessage = error?.message || error?.toString() || 'Erreur inconnue';
            notifications.error({
                title: t('Project creation failed'),
                description: errorMessage,
            });
        }
    }

    renderAttachedFiles() {
        const attachmentTray = document.getElementById('attachment-tray');
        if (!attachmentTray) return;

        attachmentTray.innerHTML = '';

        // Combine regular files and folder structures
        const allAttachments = [
            ...this.attachedFiles.filter(f => f.type !== 'folder'),
            ...this.attachedFolders
        ];

        if (allAttachments.length === 0) {
            attachmentTray.classList.add('empty');
            return;
        }

        attachmentTray.classList.remove('empty');

        allAttachments.forEach(item => {
            if (item.type === 'folder') {
                // Render folder badge
                const folderBadge = document.createElement('div');
                folderBadge.className = 'attached-folder-badge';
                folderBadge.dataset.id = item.id;

                folderBadge.innerHTML = `
                    <div class="folder-icon">
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
                        </svg>
                    </div>
                    <div class="folder-name" title="${item.name}">${item.name}<span class="folder-count">${item.pending ? '…' : `· ${item.fileCount || 0} fichiers`}</span></div>
                    <button class="folder-remove-btn" data-id="${item.id}" title="${t('Remove folder')}">
                        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                `;

                attachmentTray.appendChild(folderBadge);

                // Add remove button event listener
                folderBadge.querySelector('.folder-remove-btn').addEventListener('click', (e) => {
                    e.stopPropagation();
                    this.removeAttachment(item.id);
                });
            } else {
                // Render file card
                const fileCard = document.createElement('div');
                fileCard.className = 'attached-file-card';
                fileCard.dataset.id = item.id;

                // Get file icon based on type
                const iconSvg = this.getFileIcon(item.extension);

                fileCard.innerHTML = `
                    <div class="file-icon">
                        ${iconSvg}
                    </div>
                    <div class="file-name" title="${item.name}">${item.name}</div>
                    <button class="file-remove-btn" data-id="${item.id}" title="${t('Remove file')}" aria-label="${t('Remove {name}', { name: item.name })}">
                        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                `;

                // Images get a real thumbnail (data-URL cached per path);
                // the generic icon stays as fallback while it loads.
                if (this.isImageFile({ name: item.name }) && item.path) {
                    const iconWrap = fileCard.querySelector('.file-icon');
                    const img = document.createElement('img');
                    img.className = 'attached-thumb';
                    img.alt = '';
                    this._loadImagePreview(item.path).then(url => {
                        if (url && fileCard.isConnected) {
                            iconWrap.innerHTML = '';
                            iconWrap.appendChild(img);
                            img.src = url;
                        }
                    });
                }

                attachmentTray.appendChild(fileCard);

                // Add remove button event listener
                fileCard.querySelector('.file-remove-btn').addEventListener('click', (e) => {
                    e.stopPropagation();
                    this.removeAttachment(item.id);
                });
            }
        });
    }

    // Data-URL thumbnail for an image path, cached so re-renders (and
    // conversation switches) don't re-read the file.
    async _loadImagePreview(path) {
        try {
            if (!this._imagePreviewCache) this._imagePreviewCache = new Map();
            let url = this._imagePreviewCache.get(path);
            if (!url) {
                url = await tauriClient.getImageDataUrl(path);
                this._imagePreviewCache.set(path, url);
            }
            return url;
        } catch (e) {
            return null;
        }
    }

    getFileIcon(extension) {
        const ext = extension.toLowerCase();

        // PDF
        if (ext === 'pdf') {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <text x="8" y="16" font-size="7" fill="currentColor" font-weight="bold">PDF</text>
            </svg>`;
        }

        // Code files
        const codeExtensions = ['js', 'ts', 'jsx', 'tsx', 'py', 'java', 'cpp', 'c', 'h', 'cs', 'go', 'rs', 'rb', 'php', 'swift', 'kt', 'scala', 'rust', 'sql', 'sh', 'bash', 'ps1'];
        if (codeExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polyline points="16 18 22 12 16 6"/>
                <polyline points="8 6 2 12 8 18"/>
            </svg>`;
        }

        // Document files
        const docExtensions = ['doc', 'docx', 'txt', 'rtf', 'odt', 'md'];
        if (docExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <line x1="16" y1="13" x2="8" y2="13"/>
                <line x1="16" y1="17" x2="8" y2="17"/>
                <line x1="10" y1="9" x2="8" y2="9"/>
            </svg>`;
        }

        // Spreadsheet
        const sheetExtensions = ['xls', 'xlsx', 'csv', 'ods'];
        if (sheetExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <rect x="8" y="13" width="8" height="6" rx="1"/>
            </svg>`;
        }

        // Images (vision attachments)
        const imageExtensions = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tiff', 'tif', 'svg', 'ico'];
        if (imageExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="3" y="3" width="18" height="18" rx="2" ry="2"/>
                <circle cx="8.5" cy="8.5" r="1.5"/>
                <polyline points="21 15 16 10 5 21"/>
            </svg>`;
        }

        // Videos (mtmd video input)
        const videoExtensions = ['mp4', 'mov', 'm4v', 'mkv', 'webm', 'avi', 'wmv', 'flv', 'mpg', 'mpeg', '3gp', '3g2', 'ts', 'mts', 'm2ts'];
        if (videoExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polygon points="23 7 16 12 23 17 23 7"/>
                <rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>
            </svg>`;
        }

        // Archive
        const archiveExtensions = ['zip', 'rar', '7z', 'tar', 'gz'];
        if (archiveExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M21 8v13H3V8"/>
                <rect x="1" y="3" width="22" height="5"/>
                <line x1="10" y1="12" x2="14" y2="12"/>
            </svg>`;
        }

        // Generic file icon
        return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
            <polyline points="14 2 14 8 20 8"/>
        </svg>`;
    }

    async removeAttachment(itemId) {
        const item =
            this.attachedFolders.find(f => f.id === itemId) ||
            this.attachedFiles.find(f => f.id === itemId);

        // Persist the removal server-side so the item does not come back
        // when the conversation is reopened.
        try {
            if (item?.type === 'folder') {
                await tauriClient.detachProjectFromConversation(this.currentConversationId, item.id);
            } else {
                await attachmentService.delete(String(itemId));
            }
        } catch (e) {
            console.warn('[ATTACH] Failed to persist removal:', e);
        }

        this.attachedFiles = this.attachedFiles.filter(f => f.id !== itemId);
        this.attachedFolders = this.attachedFolders.filter(f => f.id !== itemId);
        this.renderAttachedFiles();
        this.loadConversations(); // refresh sidebar counts
    }

    clearAttachments() {
        // Attachments stay pinned to the chat bar like projects: files and
        // folders are only removed manually or when switching conversation.
        this.renderAttachedFiles();
    }

    // ------------------------------------------------------------------
    // Paste Vault — large pastes are stored as documents, not inlined.
    // ------------------------------------------------------------------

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
            mention.textContent = s.name || s.id;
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
            input.value = input.value.slice(0, ctx.start) + input.value.slice(ctx.end);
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

    async openSettingsModal() {
        await settingsPanel.open();
    }

    async handleResetInstallation() {
        const ok = await this.showConfirmDialog({
            title: t('Reset installation?'),
            message: t('Are you sure you want to reset the installation?\n\nThis will erase your preferences and let you run the setup again. Already downloaded models will be kept.'),
            confirmLabel: t('Reset'),
        });
        if (ok) {
            // TODO: Implement reset_installation command in backend
            notifications.info({ title: t('Reset'), description: t('This feature is not implemented yet.') });
        }
    }
    
    async loadAvailableModels() {
        console.log('Loading available models...');
        try {
            // Load saved thinking preference before validating
            // First load global default, then override with model-specific preference
            const globalThinkingMode = localStorage.getItem('thinkingMode');
            this.savedThinkingMode = globalThinkingMode === 'true';

            const models = await modelService.discover();
            console.log('Available models:', models);
            this.availableModels = models;

            // Engine-aware boot: an API selection must NOT trigger the
            // local-model auto-select fallback below.
            try {
                const engineStatus = await providerService.engineStatus();
                this.engineStatus = engineStatus;
                this.engineKind = engineStatus?.kind || 'local';
            } catch (e) {
                this.engineKind = 'local';
            }

            // Get current model from backend
            const currentModel = await modelService.getCurrent();
            console.log('Current model from backend:', currentModel);

            if (currentModel && currentModel !== '' && currentModel !== 'None') {
                this.currentModel = currentModel;
                this.baseModel = currentModel;
            } else if (models.length > 0 && this.engineKind !== 'api') {
                // If no current model but models available, select the last one (newest)
                const newestModel = models[models.length - 1].name;
                this.currentModel = newestModel;
                this.baseModel = newestModel;
                await modelService.select(newestModel, 'auralyne');
                console.log('Selected newest model:', newestModel);
            }

            // Update UI
            this.updateCurrentModelDisplay();

            // Validate thinking mode against model capabilities after model selection
            await this.updateThinkingModeForModel();

            // Start health check to determine model status
            this.startHealthCheck();
        } catch (error) {
            console.error('Failed to load available models:', error);
            this.currentModel = '';
            this.modelStatus = 'error';
            this.updateSendButtonState();
        }
    }

    async startHealthCheck() {
        console.log('[Health Check] Starting health check interval');

        // Clear any existing interval
        if (this.healthCheckInterval) {
            clearInterval(this.healthCheckInterval);
        }

        // Initial check
        await this.checkModelHealth();

        // Set up periodic health check (every 2 seconds)
        this.healthCheckInterval = setInterval(async () => {
            await this.checkModelHealth();
        }, 2000);
    }

    async checkModelHealth() {
        try {
            // Engine-aware probe: for the API engine this just reports
            // whether a provider/model is configured (no local server to
            // poll); for local it hits llama-server /health via the backend.
            const health = await tauriClient.checkEngineHealth();
            const kind = health?.kind || this.engineKind || 'local';
            this.engineKind = kind;
            const isHealthy = !!health?.healthy;
            const newStatus = isHealthy ? 'ready' : 'loading';
            if (isHealthy && kind === 'local') this._llamaIdleStop = false;

            if (this.modelStatus !== newStatus) {
                console.log(`[Health Check] Model status changed: ${this.modelStatus} -> ${newStatus} (engine: ${kind})`);
                this.modelStatus = newStatus;
                this.updateSendButtonState();
                if (newStatus === 'ready') {
                    this.flushModelQueue();
                    // /props capabilities (thinking effort levels) are only
                    // reachable once llama-server actually runs — the model
                    // may have been selected while the server was still
                    // lazy/stopped, so refresh the pickers on boot.
                    this.updateThinkingModeForModel();
                }
            }
        } catch (error) {
            console.error('[Health Check] Failed to check engine health:', error);
            // Edge-triggered: only notify on the ready -> unreachable
            // transition, not on every 2s poll, and never mid model switch.
            // The message is engine-aware: API mode has no local server.
            const engineLabel = this.engineKind === 'api' ? 'API provider' : 'llama.cpp';
            if (this.modelStatus === 'ready' && !this.isSwitchingModel && !this._llamaIdleStop) {
                notifications.error({
                    title: t('{engine} unreachable', { engine: engineLabel }),
                    description: this.engineKind === 'api'
                        ? t('The selected API provider did not respond. Check your connection and API key.')
                        : t('The local inference server stopped responding. It will be restarted on the next message.'),
                    key: 'engine-unreachable',
                });
            }
            if (this.modelStatus !== 'loading') {
                this.modelStatus = 'loading';
                this.updateSendButtonState();
            }
        }
    }

    async loadSystemInfo() {
        try {
            const systemInfo = await modelService.getCurrentInfo();
            console.log('System info loaded:', systemInfo);
            this.systemInfo = systemInfo;
        } catch (error) {
            console.error('Failed to load system info:', error);
        }
    }

    async updateThinkingModeForModel() {
        // Increment counter to track this validation request
        const currentValidationCounter = ++this.thinkingValidationCounter;
        const modelAtRequest = this.currentModel;

        try {
            // Get model capabilities from backend
            const capabilities = await tauriClient.getModelCapabilities();
            this._lastCapabilities = capabilities;
            console.log('[Thinking] Model capabilities:', capabilities);

            // Check if this validation is still valid (model hasn't changed)
            if (currentValidationCounter !== this.thinkingValidationCounter || modelAtRequest !== this.currentModel) {
                console.log('[Thinking] Validation result discarded: model changed during validation');
                return;
            }

            const thinkingToggle = document.getElementById('thinking-mode-toggle');
            const thinkingTogglePicker = document.getElementById('thinking-mode-toggle-picker');
            const thinkingTogglePopover = document.getElementById('thinking-mode-toggle-popover');

            // Note: We allow thinking to be enabled even if /props reports "Unsupported"
            // because some models use reasoning via system prompts (e.g., "Reasoning: high")
            // instead of llama.cpp's preserve_reasoning mechanism.

            const thinkingStatus = capabilities?.thinking?.status || 'Unknown';
            console.log('[Thinking] Thinking capability status:', thinkingStatus);

            // Always enable the toggle - let the user decide
            if (thinkingToggle) thinkingToggle.disabled = false;
            if (thinkingTogglePicker) thinkingTogglePicker.disabled = false;
            if (thinkingTogglePopover) thinkingTogglePopover.disabled = false;

            // Restore the saved preference whatever /props reports: models
            // without a detected thinking capability can still reason via
            // system prompts ("Reasoning: high"), and revalidation must not
            // silently switch the user's toggle off (e.g. after a server
            // restart triggered by the Vision toggle).
            const modelSpecificThinkingMode = localStorage.getItem(`thinkingMode_${this.currentModel}`);
            if (modelSpecificThinkingMode !== null) {
                this.thinkingMode = modelSpecificThinkingMode === 'true';
                this.savedThinkingMode = this.thinkingMode;
                console.log('[Thinking] Restoring model-specific thinking mode:', this.thinkingMode);
            } else if (this.savedThinkingMode) {
                this.thinkingMode = true;
                console.log('[Thinking] Restoring global saved thinking mode: enabled');
            } else {
                this.thinkingMode = false;
                console.log('[Thinking] No saved preference, defaulting to disabled');
            }

            // Effort levels advertised by the model (reasoning_effort
            // low/medium/high). The picker only appears when thinking is
            // on AND the model offers a real choice.
            this.thinkingEffortLevels = Array.isArray(capabilities?.thinking?.effort_levels)
                ? capabilities.thinking.effort_levels.filter(l => typeof l === 'string' && l)
                : [];
            this.modelHasEnableThinking = capabilities?.thinking?.has_enable_thinking !== false;
            const savedEffort = localStorage.getItem(`thinkingEffort_${this.currentModel}`)
                ?? localStorage.getItem('thinkingEffort');
            const effortValid = v => v === 'auto' || this.thinkingEffortLevels.includes(v);
            if (effortValid(savedEffort)) {
                this.thinkingEffort = savedEffort;
            } else if (!effortValid(this.thinkingEffort)) {
                this.thinkingEffort = 'auto';
            }
            this.updateThinkingEffortUI();
            try {
                await tauriClient.setThinkingEffort(this.thinkingEffort);
            } catch (e) {
                console.warn('[Thinking] Failed to sync reasoning effort:', e);
            }

            // Update toggle states
            if (thinkingToggle) thinkingToggle.checked = this.thinkingMode;
            if (thinkingTogglePicker) thinkingTogglePicker.checked = this.thinkingMode;
            if (thinkingTogglePopover) thinkingTogglePopover.checked = this.thinkingMode;

            // Sync with backend
            await messageService.setThinkingMode(this.thinkingMode);

            this.updateEngineCapabilityToggles(capabilities);
        } catch (error) {
            console.error('[Thinking] Failed to update thinking mode for model:', error);
            // On error, default to disabled
            this.thinkingMode = false;
            this.thinkingEffortLevels = [];
            this.modelHasEnableThinking = true;
            this.updateThinkingEffortUI();
            const thinkingToggle = document.getElementById('thinking-mode-toggle');
            if (thinkingToggle) {
                thinkingToggle.checked = false;
                thinkingToggle.disabled = true;
            }
        }
    }

    // Adapt the picker footer toggles to the active engine/model:
    // - MTP is llama.cpp speculative decoding → hidden for API models.
    // - Vision toggle is hidden when the API model advertises no vision.
    // - Thinking toggle is hidden when the API model has no reasoning at
    //   all; when the provider reasons natively the toggle still maps to
    //   the provider's thinking parameter, so it stays for Supported/Unknown.
    updateEngineCapabilityToggles(capabilities) {
        const isApi = this.engineKind === 'api';
        const status = (key) => capabilities?.[key]?.status;

        const mtpRow = document.getElementById('picker-toggle-mtp-row');
        if (mtpRow) mtpRow.classList.toggle('hidden', isApi);

        const visionRow = document.getElementById('picker-toggle-vision-row');
        if (visionRow) {
            visionRow.classList.toggle('hidden', isApi && status('vision') === 'Unsupported');
        }

        const thinkingRow = document.getElementById('picker-toggle-thinking-row');
        if (thinkingRow) {
            thinkingRow.classList.toggle('hidden', isApi && status('thinking') === 'Unsupported');
        }
    }

    // Thinking-effort picker: visible only when the model advertises
    // multiple reasoning_effort levels AND thinking mode is enabled.
    // Options reuse .mode-option styling so sheet keyboard nav works.
    updateThinkingEffortUI() {
        const trigger = document.getElementById('thinking-effort-trigger');
        const list = document.getElementById('thinking-effort-list');
        if (!trigger || !list) return;
        const levels = this.thinkingEffortLevels || [];
        // Effort-only models (no enable_thinking kwarg, e.g. gpt-oss
        // harmony) always reason — the picker is their ONLY knob, so it
        // stays visible regardless of the thinking toggle.
        const show = levels.length > 0
            && (this.thinkingMode || this.modelHasEnableThinking === false);
        trigger.classList.toggle('hidden', !show);
        if (!show) {
            if (this._composerKind === 'thinking') this.closeUserSheet();
            return;
        }
        list.innerHTML = '';
        for (const level of ['auto', ...levels]) {
            // div + tabindex like .mode-option rows: <button> would pick up
            // the UA buttonface background, hiding the light text.
            const btn = document.createElement('div');
            btn.className = 'mode-option thinking-effort-option'
                + (level === this.thinkingEffort ? ' selected' : '');
            btn.dataset.level = level;
            btn.setAttribute('tabindex', '0');
            btn.setAttribute('role', 'button');
            const labels = { auto: 'Standard', low: 'Low', medium: 'Medium', high: 'High', xhigh: 'XHigh' };
            const descs = {
                auto: 'Model default reasoning effort',
                low: 'Fast — minimal reasoning',
                medium: 'Balanced reasoning',
                high: 'Deep reasoning — slower',
                xhigh: 'Maximum reasoning — slowest',
            };
            btn.innerHTML =
                `<span class="mode-name">${t(labels[level] || level)}</span>` +
                `<span class="mode-description">${t(descs[level] || '')}</span>`;
            list.appendChild(btn);
        }
    }

    async selectThinkingEffort(level) {
        const levels = this.thinkingEffortLevels || [];
        if (level !== 'auto' && !levels.includes(level)) return;
        this.thinkingEffort = level;
        localStorage.setItem('thinkingEffort', level);
        if (this.currentModel) {
            localStorage.setItem(`thinkingEffort_${this.currentModel}`, level);
        }
        this.updateThinkingEffortUI();
        this.closeUserSheet();
        const trigger = document.getElementById('thinking-effort-trigger');
        trigger?.setAttribute('aria-expanded', 'false');
        try {
            await tauriClient.setThinkingEffort(level);
        } catch (e) {
            console.warn('[Thinking] Failed to set reasoning effort:', e);
        }
    }

    async loadModelSettings() {
        const savedBaseModel = localStorage.getItem('baseModel');
        const savedIntelligentSwitch = localStorage.getItem('intelligentSwitchEnabled');

        if (savedBaseModel) {
            this.baseModel = savedBaseModel;
            this.currentModel = savedBaseModel;
        }

        if (savedIntelligentSwitch !== null) {
            this.intelligentSwitchEnabled = savedIntelligentSwitch === 'true';
        }

        // Note: savedThinkingMode is loaded in loadAvailableModels() before validation
        // to ensure it's available when updateThinkingModeForModel() is called

        // Update UI
        this.updateModelSelectButton(this.currentModel);

        const intelligentSwitchToggle = document.getElementById('intelligent-switch-toggle');
        if (intelligentSwitchToggle) {
            intelligentSwitchToggle.checked = this.intelligentSwitchEnabled;
        }

        const thinkingModeToggle = document.getElementById('thinking-mode-toggle');
        if (thinkingModeToggle) {
            thinkingModeToggle.checked = this.thinkingMode;
        }

        // Note: updateThinkingModeForModel() is called in loadAvailableModels() after model selection
        // to ensure validation happens with the correct model loaded
    }

    saveModelSettings() {
        localStorage.setItem('baseModel', this.baseModel);
        localStorage.setItem('intelligentSwitchEnabled', this.intelligentSwitchEnabled.toString());
        localStorage.setItem('thinkingMode', this.thinkingMode.toString());
    }

    restoreSidebarState() {
        const sidebar = document.getElementById('sidebar');
        // Folded by default — only an explicit 'false' expands the panel.
        const isCollapsed = localStorage.getItem('sidebarCollapsed') !== 'false';
        if (sidebar && isCollapsed) {
            sidebar.classList.add('collapsed');
        }
    }

    async loadConversations() {
        console.log('[BACKEND] loading conversations...');
        // Paint cached titles instantly so the sidebar is never empty while
        // the backend answers; the fresh list replaces them when it lands.
        if (!this.conversations || this.conversations.length === 0) {
            try {
                const cached = JSON.parse(localStorage.getItem('conversationsCache') || '[]');
                if (Array.isArray(cached) && cached.length > 0) {
                    this.conversations = cached;
                    this.renderConversationList();
                }
            } catch (e) { /* cache is best-effort */ }
        }
        // No cache either — show skeleton rows so the sidebar isn't a void.
        if ((!this.conversations || this.conversations.length === 0)
            && !this._conversationsLoaded) {
            this.renderConversationSkeletons();
        }
        try {
            const conversations = await conversationService.getAll();
            console.log('[BACKEND] conversations received:', conversations);
            console.log('[BACKEND] conversations count:', conversations.length);
            if (conversations.length > 0) {
                console.log('[BACKEND] first conversation id:', conversations[0].id);
                console.log('[BACKEND] first conversation title:', conversations[0].title);
            }
            this.conversations = conversations;
            this._conversationsLoaded = true;
            try {
                localStorage.setItem('conversationsCache', JSON.stringify(conversations));
            } catch (e) { /* quota — ignore */ }
            this.renderConversationList();
        } catch (error) {
            console.error('[BACKEND] ERROR: Failed to load conversations:', error);
            console.error('[BACKEND] Stack:', error.stack);
            // Surface the failure in the sidebar instead of an empty void.
            const historyList = document.getElementById('history-list');
            if (historyList && (!this.conversations || this.conversations.length === 0)) {
                historyList.innerHTML = `
                    <div class="sidebar-section-label">${t('Conversations')}</div>
                    <div class="conv-load-error">
                        <span>${t('Could not load conversations.')}</span>
                        <button type="button" class="conv-load-retry" id="conv-load-retry">${t('Retry')}</button>
                    </div>`;
                document.getElementById('conv-load-retry')
                    ?.addEventListener('click', () => this.loadConversations());
            }
        }
    }

    /** Shimmer placeholders shown while the first conversation load runs. */
    renderConversationSkeletons() {
        const historyList = document.getElementById('history-list');
        if (!historyList) return;
        historyList.innerHTML = `
            <div class="sidebar-section-label">${t('Conversations')}</div>
            ${[0, 1, 2, 3, 4].map(() => `
                <div class="aur-skel-row">
                    <div class="aur-skel aur-skel-dot"></div>
                    <div class="aur-skel-lines">
                        <div class="aur-skel aur-skel-line long"></div>
                        <div class="aur-skel aur-skel-line short"></div>
                    </div>
                </div>`).join('')}`;
    }

    async loadWorkspaces() {
        try {
            this.workspaces = await workspaceService.getAll(false);
            console.log('[WORKSPACE] loaded', this.workspaces.length, 'workspaces');
            this.renderConversationList();
        } catch (error) {
            console.error('[WORKSPACE] Failed to load workspaces:', error);
            this.workspaces = [];
        }
    }

    // ---------- Workspace UI ----------

    openWorkspaceModal(workspaceId) {
        const modal = document.getElementById('workspace-modal');
        if (!modal) return;
        this.editingWorkspaceId = workspaceId;
        const isEdit = !!workspaceId;
        document.getElementById('ws-modal-title').textContent = isEdit ? t('Workspace settings') : t('New Workspace');
        document.getElementById('ws-modal-save').textContent = isEdit ? t('Save') : t('Create');

        const ws = isEdit ? this.workspaces.find(w => w.id === workspaceId) : null;
        document.getElementById('ws-name').value = ws?.name || '';
        document.getElementById('ws-description').value = ws?.description || '';
        document.getElementById('ws-instructions').value = ws?.instructions || '';

        // Default model select, populated from the discovered local models.
        const modelSelect = document.getElementById('ws-default-model');
        if (modelSelect) {
            const models = this.availableModels || [];
            modelSelect.innerHTML =
                '<option value="">— Per-chat (no default) —</option>' +
                models.map(m => `<option value="${this.escapeHtml(m.name)}">${this.escapeHtml(formatModelDisplayName(m.name))}</option>`).join('');
            modelSelect.value = ws?.default_model || '';
        }

        // Folder linking, files and memory review are edit-only.
        const foldersField = document.getElementById('ws-folders-field');
        const filesField = document.getElementById('ws-files-field');
        const memoryField = document.getElementById('ws-memory-field');
        const dangerRow = document.getElementById('ws-modal-danger');
        const exportRow = document.getElementById('ws-transfer-export');
        if (exportRow) exportRow.style.display = isEdit ? '' : 'none';
        if (isEdit) {
            foldersField.style.display = '';
            filesField.style.display = '';
            memoryField.style.display = '';
            dangerRow.style.display = '';
            document.getElementById('ws-modal-archive').textContent =
                ws?.archived_at ? 'Unarchive' : 'Archive';
            this.renderWorkspaceFoldersField(workspaceId);
            this.renderWorkspaceFiles(workspaceId);
            this.renderWorkspaceMemory(workspaceId);
        } else {
            foldersField.style.display = 'none';
            filesField.style.display = 'none';
            memoryField.style.display = 'none';
            dangerRow.style.display = 'none';
        }

        modal.classList.remove('hidden');
    }

    closeWorkspaceModal() {
        document.getElementById('workspace-modal')?.classList.add('hidden');
        this.editingWorkspaceId = null;
    }

    // ---------- Export / Import ----------

    _exportDefaultName(title, ext) {
        const slug = (title || 'untitled')
            .toLowerCase()
            .replace(/[^a-z0-9àâäéèêëïîôùûüç\s-]/gi, '')
            .trim()
            .replace(/\s+/g, '-')
            .slice(0, 60) || 'untitled';
        return `auralyne-${slug}.${ext}`;
    }

    async exportConversationAs(conversationId, title, format) {
        try {
            const ext = format === 'json' ? 'json' : format === 'markdown' ? 'md' : 'html';
            const picked = await tauriClient.pickExportPath(this._exportDefaultName(title, ext));
            if (!picked) return;
            const out = await tauriClient.exportConversation(conversationId, format, picked);
            notifications.info({ title: t('Export complete'), message: out });
        } catch (e) {
            notifications.error({ title: t('Export failed'), message: String(e) });
        }
    }

    async importConversationFile() {
        try {
            const picked = await tauriClient.pickImportPath();
            if (!picked) return;
            const newId = await tauriClient.importConversation(picked);
            notifications.info({ title: t('Import complete'), message: t('Conversation imported') });
            await this.loadConversations();
            if (newId) this.selectConversation(newId);
        } catch (e) {
            notifications.error({ title: t('Import failed'), message: String(e) });
        }
    }

    async exportWorkspaceAs(workspaceId, format) {
        if (!workspaceId) return;
        try {
            const ws = this.workspaces.find(w => w.id === workspaceId);
            const ext = format === 'json' ? 'json' : format === 'markdown' ? 'md' : 'html';
            const picked = await tauriClient.pickExportPath(this._exportDefaultName(`workspace-${ws?.name || 'export'}`, ext));
            if (!picked) return;
            const out = await tauriClient.exportWorkspace(workspaceId, format, picked);
            notifications.info({ title: t('Export complete'), message: out });
        } catch (e) {
            notifications.error({ title: t('Export failed'), message: String(e) });
        }
    }

    async importWorkspaceFile() {
        try {
            const picked = await tauriClient.pickImportPath();
            if (!picked) return;
            await tauriClient.importWorkspace(picked);
            notifications.info({ title: t('Import complete'), message: t('Workspace imported') });
            await this.loadWorkspaces();
        } catch (e) {
            notifications.error({ title: t('Import failed'), message: String(e) });
        }
    }

    async renderWorkspaceFoldersField(workspaceId) {
        const container = document.getElementById('ws-folders-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const [linked, allProjects] = await Promise.all([
                workspaceService.getProjects(workspaceId),
                tauriClient.getAllProjects().catch(() => []),
            ]);
            const linkedIds = new Set((linked || []).map(p => p.id));
            const available = (allProjects || []).filter(p => !linkedIds.has(p.id));

            let html = '';
            for (const p of linked || []) {
                html += `
                    <div class="ws-folder-row">
                        <span class="ws-folder-name" title="${this.escapeHtml(p.root_path)}">${this.escapeHtml(p.name)} <em>(${p.file_count || 0} files)</em></span>
                        <button type="button" class="ws-folder-remove" data-project-id="${p.id}" title="${t('Unlink folder')}">&times;</button>
                    </div>`;
            }
            if (available.length > 0) {
                html += `<select id="ws-folder-add" class="ws-folder-add">
                    <option value="">+ Link a folder…</option>
                    ${available.map(p => `<option value="${p.id}">${this.escapeHtml(p.name)}</option>`).join('')}
                </select>`;
            } else if ((linked || []).length === 0) {
                html += '<div class="ws-folders-empty">No folder projects yet. Create one via the attach tray in a chat, then link it here.</div>';
            }
            container.innerHTML = html;

            container.querySelectorAll('.ws-folder-remove').forEach(btn => {
                btn.addEventListener('click', async () => {
                    try {
                        await workspaceService.unlinkProject(workspaceId, parseInt(btn.dataset.projectId, 10));
                        this.renderWorkspaceFoldersField(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] unlink folder failed:', e);
                    }
                });
            });
            const addSelect = container.querySelector('#ws-folder-add');
            if (addSelect) {
                addSelect.addEventListener('change', async () => {
                    const pid = parseInt(addSelect.value, 10);
                    if (!pid) return;
                    try {
                        await workspaceService.linkProject(workspaceId, pid);
                        this.renderWorkspaceFoldersField(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] link folder failed:', e);
                    }
                });
            }
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load folders.</div>';
        }
    }

    // Pick a folder with the native explorer, register it as a project if
    // needed, index it and link it to the workspace being edited.
    async browseWorkspaceFolder() {
        const wsId = this.editingWorkspaceId;
        if (!wsId) return;
        try {
            const folderPath = await tauriClient.openProjectDialog();
            if (!folderPath) return;

            // Reuse an existing project row when the folder is already known.
            const allProjects = await tauriClient.getAllProjects().catch(() => []);
            let project = (allProjects || []).find(p => p.root_path === folderPath);
            if (!project) {
                project = await tauriClient.createProject(folderPath, null);
            }
            await tauriClient.scanProject(project.id).catch(() => 0);
            await workspaceService.linkProject(wsId, project.id);
            this.renderWorkspaceFoldersField(wsId);
        } catch (e) {
            console.error('[WORKSPACE] browse folder failed:', e);
            notifications.error({ title: t('Workspace'), description: t('Failed to attach folder: {e}', { e }) });
        }
    }

    async attachWorkspaceFiles() {
        const wsId = this.editingWorkspaceId;
        if (!wsId) return;
        try {
            const files = await tauriClient.openFileDialog();
            if (!files || files.length === 0) return;
            for (const f of files) {
                await workspaceService.addFile(wsId, f.path);
            }
            this.renderWorkspaceFiles(wsId);
        } catch (e) {
            console.error('[WORKSPACE] attach file failed:', e);
            notifications.error({ title: t('Workspace'), description: t('Failed to attach file: {e}', { e }) });
        }
    }

    async renderWorkspaceFiles(workspaceId) {
        const container = document.getElementById('ws-files-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const files = await workspaceService.getFiles(workspaceId);
            if (!files || files.length === 0) {
                container.innerHTML = `<div class="ws-folders-empty">${t('No files yet. Attached files can be read by the AI in every chat of this workspace.')}</div>`;
                return;
            }
            container.innerHTML = files.map(f => `
                <div class="ws-folder-row" data-file-id="${this.escapeHtml(f.id)}">
                    <span class="ws-folder-name" title="${this.escapeHtml(f.file_path)}">${this.escapeHtml(f.original_name)} <em>(${this.escapeHtml(f.extension || 'file')}, ${this.formatFileSize ? this.formatFileSize(f.size_bytes) : f.size_bytes + ' B'})</em></span>
                    <button type="button" class="ws-folder-remove ws-file-remove" title="${t('Remove file')}">&times;</button>
                </div>`).join('');
            container.querySelectorAll('.ws-file-remove').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const fid = btn.closest('.ws-folder-row').dataset.fileId;
                    try {
                        await workspaceService.deleteFile(fid);
                        this.renderWorkspaceFiles(workspaceId);
                    } catch (e) {
                        console.error('[WORKSPACE] delete file failed:', e);
                    }
                });
            });
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load files.</div>';
        }
    }

    async renderWorkspaceMemory(workspaceId) {
        const container = document.getElementById('ws-memory-list');
        if (!container) return;
        container.innerHTML = `<div class="ws-folders-empty">${t('Loading…')}</div>`;
        try {
            const [proposals, memories] = await Promise.all([
                workspaceService.getMemoryProposals(workspaceId, true).catch(() => []),
                workspaceService.getMemory(workspaceId, false).catch(() => []),
            ]);

            let html = '';
            for (const p of proposals || []) {
                html += `
                    <div class="ws-memory-row ws-memory-proposal" data-proposal-id="${p.id}">
                        <div class="ws-memory-content">
                            <span class="ws-memory-badge">${this.escapeHtml(p.category || 'note')}</span>
                            ${this.escapeHtml(p.content)}
                            ${p.memory_key ? `<em class="ws-memory-key">${this.escapeHtml(p.memory_key)}</em>` : ''}
                        </div>
                        <div class="ws-memory-actions">
                            <button type="button" class="ws-memory-approve" title="${t('Approve')}">✓</button>
                            <button type="button" class="ws-memory-reject" title="${t('Reject')}">✕</button>
                        </div>
                    </div>`;
            }
            for (const m of memories || []) {
                if (m.status === 'obsolete') continue;
                const isProposed = m.status === 'proposed';
                html += `
                    <div class="ws-memory-row ${isProposed ? 'ws-memory-proposal' : ''}" data-memory-id="${m.id}">
                        <div class="ws-memory-content">
                            <span class="ws-memory-badge ws-memory-badge-${this.escapeHtml(m.status)}">${this.escapeHtml(m.status)}</span>
                            ${this.escapeHtml(m.content)}
                            ${m.memory_key ? `<em class="ws-memory-key">${this.escapeHtml(m.memory_key)}</em>` : ''}
                        </div>
                        <div class="ws-memory-actions">
                            ${isProposed ? `
                            <button type="button" class="ws-memory-approve" title="${t('Approve')}">✓</button>
                            <button type="button" class="ws-memory-reject" title="${t('Reject')}">✕</button>` : ''}
                            <button type="button" class="ws-memory-delete" title="${t('Delete memory')}">🗑</button>
                        </div>
                    </div>`;
            }
            container.innerHTML = html || `<div class="ws-folders-empty">${t('No memory yet. The AI can propose facts from workspace chats; you approve them here.')}</div>`;

            container.querySelectorAll('.ws-memory-proposal').forEach(row => {
                const pid = parseInt(row.dataset.proposalId, 10);
                row.querySelector('.ws-memory-approve').addEventListener('click', async () => {
                    try {
                        await workspaceService.resolveMemoryProposal(pid, true);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] approve proposal failed:', e); }
                });
                row.querySelector('.ws-memory-reject').addEventListener('click', async () => {
                    try {
                        await workspaceService.resolveMemoryProposal(pid, false);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] reject proposal failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-row[data-memory-id] .ws-memory-approve').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.setMemoryStatus(mid, 'confirmed');
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] approve memory failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-row[data-memory-id] .ws-memory-reject').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.deleteMemory(mid);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] reject memory failed:', e); }
                });
            });
            container.querySelectorAll('.ws-memory-delete').forEach(btn => {
                btn.addEventListener('click', async () => {
                    const mid = parseInt(btn.closest('.ws-memory-row').dataset.memoryId, 10);
                    try {
                        await workspaceService.deleteMemory(mid);
                        this.renderWorkspaceMemory(workspaceId);
                    } catch (e) { console.error('[WORKSPACE] delete memory failed:', e); }
                });
            });
        } catch (e) {
            container.innerHTML = '<div class="ws-folders-empty">Failed to load memory.</div>';
        }
    }

    async saveWorkspaceModal() {
        const name = document.getElementById('ws-name').value.trim();
        if (!name) {
            notifications.error({ title: t('Workspace'), description: t('Name is required') });
            return;
        }
        const defaultModel = document.getElementById('ws-default-model')?.value || '';
        const fields = {
            name,
            description: document.getElementById('ws-description').value.trim(),
            instructions: document.getElementById('ws-instructions').value.trim(),
        };
        try {
            if (this.editingWorkspaceId) {
                fields.default_model = defaultModel;
                await workspaceService.update(this.editingWorkspaceId, fields);
            } else {
                const ws = await workspaceService.create(fields);
                // create_workspace has no default_model param: apply it via update.
                if (defaultModel) {
                    await workspaceService.update(ws.id, { default_model: defaultModel });
                }
                this.expandedWorkspaces.add(ws.id);
                // A new workspace always starts with a chat inside it.
                const modelForChat = defaultModel || '';
                const chatId = await workspaceService.createChat(ws.id, 'New Chat', modelForChat);
                this.closeWorkspaceModal();
                await Promise.all([this.loadWorkspaces(), this.loadConversations()]);
                await this.selectConversation(chatId);
                return;
            }
            this.closeWorkspaceModal();
            await this.loadWorkspaces();
        } catch (error) {
            console.error('[WORKSPACE] save failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to save: {error}', { error }) });
        }
    }

    async newWorkspaceChat(workspaceId) {
        try {
            const ws = this.workspaces.find(w => w.id === workspaceId);
            const modelForConversation = ws?.default_model || '';
            const conversationId = await workspaceService.createChat(
                workspaceId, 'New Chat', modelForConversation
            );
            this.expandedWorkspaces.add(workspaceId);
            await Promise.all([this.loadConversations(), this.loadWorkspaces()]);
            await this.selectConversation(conversationId);
        } catch (error) {
            console.error('[WORKSPACE] create chat failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to create chat: {error}', { error }) });
        }
    }

    async archiveWorkspace(workspaceId, archived) {
        try {
            await workspaceService.archive(workspaceId, archived);
            await this.loadWorkspaces();
        } catch (error) {
            console.error('[WORKSPACE] archive failed:', error);
        }
    }

    ensureConfirmModal() {
        if (this._confirmModalReady) return;
        this._confirmModalReady = true;
        const modal = document.getElementById('confirm-modal');
        const finish = (result) => {
            if (!modal || modal.classList.contains('hidden')) return;
            modal.classList.add('hidden');
            const resolve = this._confirmResolve;
            this._confirmResolve = null;
            resolve?.(result);
        };
        document.getElementById('confirm-modal-ok')?.addEventListener('click', () => finish(true));
        document.getElementById('confirm-modal-cancel')?.addEventListener('click', () => finish(false));
        modal?.addEventListener('click', (e) => { if (e.target === modal) finish(false); });
        document.addEventListener('keydown', (e) => {
            if (e.key === 'Escape') finish(false);
        });
    }

    showConfirmDialog({ title = t('Are you sure?'), message = '', confirmLabel = t('Confirm'), danger = true } = {}) {
        this.ensureConfirmModal();
        const modal = document.getElementById('confirm-modal');
        if (!modal) return Promise.resolve(false);
        document.getElementById('confirm-modal-title').textContent = title;
        document.getElementById('confirm-modal-text').textContent = message;
        const okBtn = document.getElementById('confirm-modal-ok');
        okBtn.textContent = confirmLabel;
        okBtn.classList.toggle('ws-btn-danger', danger);
        okBtn.classList.toggle('ws-btn-primary', !danger);
        modal.classList.remove('hidden');
        return new Promise((resolve) => { this._confirmResolve = resolve; });
    }

    async deleteWorkspace(workspaceId) {
        const ws = this.workspaces.find(w => w.id === workspaceId);
        const chatCount = (this.conversations || []).filter(c => c.workspace_id === workspaceId).length;
        const ok = await this.showConfirmDialog({
            title: t('Delete workspace?'),
            message: `Are you sure you want to delete the workspace "${ws?.name || ''}"?\n\nAll ${chatCount} chat(s) in this workspace and their messages will be permanently deleted. This cannot be undone.`,
            confirmLabel: t('Delete'),
        });
        if (!ok) return;
        try {
            await workspaceService.delete(workspaceId);
            await Promise.all([this.loadWorkspaces(), this.loadConversations()]);
        } catch (error) {
            console.error('[WORKSPACE] delete failed:', error);
            notifications.error({ title: t('Workspace'), description: t('Failed to delete: {error}', { error }) });
        }
    }

    async moveConversationToWorkspace(conversationId, workspaceId) {
        const conv = this.conversations.find(c => c.id === conversationId);
        const prevWorkspaceId = conv ? conv.workspace_id : null;
        // Optimistic: move the chat in the sidebar immediately, persist in
        // parallel and roll back if the backend call fails.
        if (conv) {
            conv.workspace_id = workspaceId || null;
            this.renderConversationList();
        }
        try {
            // workspaceId null detaches the chat from its workspace.
            await workspaceService.moveConversation(conversationId, workspaceId);
            this.loadConversations()
                .then(() => this.renderConversationList())
                .catch(() => {});
            this.loadWorkspaces()
                .then(() => this.renderConversationList())
                .catch(() => {});
        } catch (error) {
            console.error('[WORKSPACE] move conversation failed:', error);
            if (conv) {
                conv.workspace_id = prevWorkspaceId;
                this.renderConversationList();
            }
        }
    }

    // Inline rename: swaps the sidebar title for an input. Only the title
    // field changes — messages, tool calls and project links are untouched.
    async renameConversation(conversation) {
        const item = document.querySelector(`.history-item[data-conversation-id="${conversation.id}"]`);
        const titleEl = item?.querySelector('.conversation-title');
        if (!titleEl) return;

        const input = document.createElement('input');
        input.type = 'text';
        input.className = 'conv-rename-input';
        input.value = conversation.title || '';
        titleEl.replaceWith(input);
        input.focus();
        input.select();

        let done = false;
        const finish = async (save) => {
            if (done) return;
            done = true;
            const newTitle = input.value.trim();
            if (save && newTitle && newTitle !== conversation.title) {
                try {
                    await conversationService.updateTitle(conversation.id, newTitle);
                    conversation.title = newTitle;
                } catch (e) {
                    console.error('[CONV] rename failed:', e);
                }
            }
            this.renderConversationList();
        };
        input.addEventListener('click', (e) => e.stopPropagation());
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') finish(true);
            else if (e.key === 'Escape') finish(false);
        });
        input.addEventListener('blur', () => finish(true));
    }

    // Persist the per-conversation model preference. When the chat is the
    // one on screen, the model is loaded immediately; otherwise it is
    // switched lazily on the next send.
    async setConversationModel(conversation, model) {
        try {
            await conversationService.updateModel(conversation.id, model);
            conversation.model = model;
            this.renderConversationList();
            if (conversation.id === this.currentConversationId && model && model !== this.currentModel) {
                await this.selectModel(model, model, 'auralyne');
            }
        } catch (e) {
            console.error('[CONV] set model failed:', e);
            notifications.error({ title: t('Model'), description: t('Failed to set conversation model: {e}', { e }) });
        }
    }

    // Picking a model in the global picker is an explicit "use this model"
    // action: drop the open chat's pin so it follows the loaded model
    // instead of switching back to the pinned one on the next send.
    async clearCurrentConversationModelPin() {
        const conv = this.conversations?.find(c => c.id === this.currentConversationId);
        if (conv?.model) {
            await this.setConversationModel(conv, '');
        }
    }

    async openConversationMenu(conversation, anchor, pos = null) {
        this.closeConversationMenu();
        const menu = document.createElement('div');
        menu.className = 'conv-menu';
        if (pos) {
            menu.style.top = `${pos.y}px`;
            menu.style.left = `${pos.x}px`;
        } else {
            const rect = anchor.getBoundingClientRect();
            menu.style.top = `${rect.bottom + 4}px`;
            menu.style.left = `${Math.max(8, rect.right - 200)}px`;
        }

        const subs = new Set();
        let activeSub = null;
        let subHideTimer = null;

        const closeSub = () => {
            clearTimeout(subHideTimer);
            if (activeSub) {
                activeSub.remove();
                activeSub = null;
            }
        };
        menu._closeSubs = () => { subs.forEach(s => s.remove()); subs.clear(); };

        const scheduleSubClose = (item, sub) => {
            clearTimeout(subHideTimer);
            subHideTimer = setTimeout(() => {
                if (activeSub === sub && !item.matches(':hover') && !sub.matches(':hover')) {
                    sub.remove();
                    subs.delete(sub);
                    if (activeSub === sub) activeSub = null;
                }
            }, 160);
        };

        const placeSub = (item, sub) => {
            const mRect = menu.getBoundingClientRect();
            const iRect = item.getBoundingClientRect();
            const subH = sub.offsetHeight;
            const subW = sub.offsetWidth;
            let top = iRect.top;
            if (top + subH > window.innerHeight - 8) top = window.innerHeight - subH - 8;
            if (top < 8) top = 8;
            let left = mRect.right - 4;
            if (left + subW > window.innerWidth - 8) left = mRect.left - subW + 4;
            if (left < 8) left = 8;
            sub.style.top = `${top}px`;
            sub.style.left = `${left}px`;
        };

        const addItem = (label, fn, disabled = false, danger = false, checked = false) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'conv-menu-item';
            if (danger) btn.classList.add('conv-menu-item-danger');
            btn.innerHTML = checked
                ? `<span class="conv-menu-check">✓</span><span class="conv-menu-label">${this.escapeHtml(label)}</span>`
                : `<span class="conv-menu-label">${this.escapeHtml(label)}</span>`;
            btn.disabled = disabled;
            btn.addEventListener('click', async (e) => {
                e.stopPropagation();
                this.closeConversationMenu();
                await fn();
            });
            menu.appendChild(btn);
            return btn;
        };

        const addSubItem = (sub, label, fn, checked = false) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'conv-menu-item';
            btn.innerHTML = `<span class="conv-menu-check">${checked ? '✓' : ''}</span><span class="conv-menu-label">${this.escapeHtml(label)}</span>`;
            btn.addEventListener('click', async (e) => {
                e.stopPropagation();
                this.closeConversationMenu();
                await fn();
            });
            sub.appendChild(btn);
            return btn;
        };

        const addSubmenu = (label, value, buildItems) => {
            const item = document.createElement('button');
            item.type = 'button';
            item.className = 'conv-menu-item conv-menu-has-sub';
            item.innerHTML = `<span class="conv-menu-label">${this.escapeHtml(label)}</span>${value ? `<span class="conv-menu-sub-value">${this.escapeHtml(value)}</span>` : ''}<span class="conv-menu-arrow">▸</span>`;
            const open = async () => {
                if (activeSub && activeSub._owner === item) return;
                closeSub();
                const sub = document.createElement('div');
                sub.className = 'conv-menu conv-menu-sub';
                sub._owner = item;
                try { await buildItems(sub); } catch (e) { console.error('[CONV] submenu build failed:', e); }
                document.body.appendChild(sub);
                subs.add(sub);
                activeSub = sub;
                item.classList.add('conv-menu-open');
                placeSub(item, sub);
                sub.addEventListener('mouseenter', () => clearTimeout(subHideTimer));
                sub.addEventListener('mouseleave', () => scheduleSubClose(item, sub));
            };
            item.addEventListener('mouseenter', open);
            item.addEventListener('click', (e) => { e.stopPropagation(); open(); });
            item.addEventListener('mouseleave', () => { if (activeSub) scheduleSubClose(item, activeSub); });
            menu.appendChild(item);
            return item;
        };

        addItem(t('Rename'), () => this.renameConversation(conversation));

        addSubmenu(t('Export'), '', async (sub) => {
            addSubItem(sub, 'JSON (.json)', () => this.exportConversationAs(conversation.id, conversation.title, 'json'));
            addSubItem(sub, 'Markdown (.md)', () => this.exportConversationAs(conversation.id, conversation.title, 'markdown'));
            addSubItem(sub, 'PDF / HTML (.html)', () => this.exportConversationAs(conversation.id, conversation.title, 'pdf'));
        });
        addItem(t('Import conversation…'), () => this.importConversationFile());

        // Per-conversation model: '' means "use whatever is loaded".
        const convModel = conversation.model || '';
        addSubmenu(t('Default model'), convModel || t('Default'), async (sub) => {
            addSubItem(sub, t('Default (loaded model)'), () => this.setConversationModel(conversation, ''), convModel === '');
            let models = this.availableModels || [];
            if (models.length === 0) {
                try { models = await modelService.discover() || []; } catch (e) { /* keep empty */ }
            }
            if (models.length === 0) {
                const empty = document.createElement('div');
                empty.className = 'conv-menu-empty';
                empty.textContent = t('No local model found');
                sub.appendChild(empty);
            }
            for (const m of models) {
                const name = m.name || '';
                if (!name) continue;
                addSubItem(sub, name, () => this.setConversationModel(conversation, name), convModel === name);
            }
        });

        const wsList = (this.workspaces || []).filter(w => !w.archived_at);
        const currentWs = wsList.find(w => w.id === conversation.workspace_id);
        addSubmenu(t('Workspace'), currentWs ? currentWs.name : (conversation.workspace_id ? t('In workspace') : t('None')), async (sub) => {
            if (wsList.length === 0 && !conversation.workspace_id) {
                const empty = document.createElement('div');
                empty.className = 'conv-menu-empty';
                empty.textContent = t('No workspace available');
                sub.appendChild(empty);
                return;
            }
            for (const ws of wsList) {
                addSubItem(sub, ws.name, () => this.moveConversationToWorkspace(conversation.id, ws.id), conversation.workspace_id === ws.id);
            }
            if (conversation.workspace_id) {
                addSubItem(sub, t('Remove from workspace'), () => this.moveConversationToWorkspace(conversation.id, null));
            }
        });

        const sep = document.createElement('div');
        sep.className = 'conv-menu-sep';
        menu.appendChild(sep);

        addItem(t('Delete'), () => this.deleteConversation(conversation.id), false, true);

        document.body.appendChild(menu);
        this._convMenu = menu;

        const onDocClick = (e) => {
            if (!menu.contains(e.target)) this.closeConversationMenu();
        };
        const onKey = (e) => { if (e.key === 'Escape') this.closeConversationMenu(); };
        setTimeout(() => {
            document.addEventListener('click', onDocClick);
            document.addEventListener('keydown', onKey);
        }, 0);
        menu._cleanup = () => {
            document.removeEventListener('click', onDocClick);
            document.removeEventListener('keydown', onKey);
        };
    }

    closeConversationMenu() {
        if (this._convMenu) {
            this._convMenu._cleanup?.();
            this._convMenu._closeSubs?.();
            this._convMenu.remove();
            this._convMenu = null;
        }
    }

    renderConversationList() {
        console.log('[DEBUG] renderConversationList called');
        const historyList = document.getElementById('history-list');
        if (!historyList) {
            console.error('[DEBUG] history-list element not found');
            return;
        }

        historyList.innerHTML = '';

        const renderChatItem = (conversation) => {
            console.log('[DEBUG] Rendering conversation:', conversation);
            const item = document.createElement('div');
            item.className = 'history-item';
            item.dataset.conversationId = conversation.id;

            const isActive = conversation.id === this.currentConversationId;
            if (isActive) {
                item.classList.add('active');
            }
            if (conversation.workspace_id) {
                item.classList.add('in-workspace');
            }

            const projectCount = conversation.project_count || 0;
            const fileCount = conversation.file_count || 0;
            const hasCounts = projectCount > 0 || fileCount > 0;

            item.innerHTML = `
                <div class="conversation-info">
                    <div class="conversation-title">${this.escapeHtml(conversation.title || 'Untitled')}</div>
                    ${hasCounts ? `
                    <div class="conversation-meta">
                        ${projectCount > 0 ? `<span class="conv-meta-item" title="${t('{n} project(s) attached', { n: projectCount })}"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>${projectCount}</span>` : ''}
                        ${fileCount > 0 ? `<span class="conv-meta-item" title="${t('{n} file(s) attached', { n: fileCount })}"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>${fileCount}</span>` : ''}
                    </div>` : ''}
                </div>
                <button type="button" class="conv-menu-btn" title="${t('Chat options')}" aria-label="${t('Chat options')}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="5" r="2"/><circle cx="12" cy="12" r="2"/><circle cx="12" cy="19" r="2"/></svg>
                </button>
            `;

            item.addEventListener('click', (e) => {
                if (e.target.closest('.conv-menu-btn')) return;
                console.log('[DEBUG] Clicked on conversation:', conversation.id);
                this.selectConversation(conversation.id);
            });
            item.addEventListener('contextmenu', (e) => {
                e.preventDefault();
                this.openConversationMenu(conversation, item, { x: e.clientX, y: e.clientY });
            });
            item.querySelector('.conv-menu-btn').addEventListener('click', (e) => {
                e.stopPropagation();
                this.openConversationMenu(conversation, e.currentTarget);
            });

            return item;
        };

        // Workspaces first: each is a collapsible group containing its chats.
        const convsByWorkspace = new Map();
        const looseConversations = [];
        for (const conv of this.conversations || []) {
            if (conv.workspace_id) {
                if (!convsByWorkspace.has(conv.workspace_id)) {
                    convsByWorkspace.set(conv.workspace_id, []);
                }
                convsByWorkspace.get(conv.workspace_id).push(conv);
            } else {
                looseConversations.push(conv);
            }
        }

        if (this.workspaces.length > 0) {
            const wsLabel = document.createElement('div');
            wsLabel.className = 'sidebar-section-label';
            wsLabel.textContent = t('Workspace');
            historyList.appendChild(wsLabel);
        }

        for (const ws of this.workspaces) {
            const group = document.createElement('div');
            group.className = 'workspace-group';

            const chats = convsByWorkspace.get(ws.id) || [];
            const expanded = this.expandedWorkspaces.has(ws.id) || chats.some(c => c.id === this.currentConversationId);
            if (expanded) this.expandedWorkspaces.add(ws.id);

            const header = document.createElement('div');
            header.className = 'workspace-header';
            header.innerHTML = `
                <img class="workspace-icon" src="${workspaceIcon}" alt="" width="22" height="22">
                <span class="workspace-name">${this.escapeHtml(ws.name)}</span>
                <button type="button" class="workspace-action ws-new-chat" title="${t('New chat in {name}', { name: this.escapeHtml(ws.name) })}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
                </button>
                <button type="button" class="workspace-action ws-edit" title="${t('Workspace settings')}">
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
                </button>
            `;
            header.addEventListener('click', (e) => {
                if (e.target.closest('.workspace-action')) return;
                if (this.expandedWorkspaces.has(ws.id)) {
                    this.expandedWorkspaces.delete(ws.id);
                } else {
                    this.expandedWorkspaces.add(ws.id);
                }
                this.renderConversationList();
            });
            header.querySelector('.ws-new-chat').addEventListener('click', (e) => {
                e.stopPropagation();
                this.newWorkspaceChat(ws.id);
            });
            header.querySelector('.ws-edit').addEventListener('click', (e) => {
                e.stopPropagation();
                this.openWorkspaceModal(ws.id);
            });
            group.appendChild(header);

            if (expanded) {
                const body = document.createElement('div');
                body.className = 'workspace-chats';
                for (const conv of chats) {
                    body.appendChild(renderChatItem(conv));
                }
                group.appendChild(body);
            }
            historyList.appendChild(group);
        }

        if (looseConversations.length > 0) {
            const chatLabel = document.createElement('div');
            chatLabel.className = 'sidebar-section-label';
            chatLabel.textContent = t('Chat');
            historyList.appendChild(chatLabel);
        }

        for (const conversation of looseConversations) {
            historyList.appendChild(renderChatItem(conversation));
        }

        console.log('[DEBUG] renderConversationList completed');
    }

    // Dedupe concurrent calls (double-click on New Chat, attachment dropped
    // while a creation is already running): everyone awaits the same
    // in-flight creation instead of inserting duplicate conversations.
    async newConversation() {
        if (this._newConversationInflight) {
            console.log('[NEW CHAT] creation already in flight, awaiting it');
            await this._newConversationInflight;
            return;
        }
        this._newConversationInflight = this._createNewConversation();
        try {
            await this._newConversationInflight;
        } finally {
            this._newConversationInflight = null;
        }
    }

    async _createNewConversation() {
        console.log('[FLOW] ENTER newConversation');
        
        console.log('[STATE] newConversation() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE newConversation');
        
        console.log('[NEW CHAT] START');
        console.log('[NEW CHAT] currentConversationId BEFORE:', this.currentConversationId);
        console.trace('[DEBUG] CREATE CONVERSATION CALLED');

        const prevConvId = this.currentConversationId;

        try {
            console.log('[NEW CHAT] currentModel =', this.currentModel);

            // Documents pasted on the welcome screen were saved unassigned —
            // capture their ids before the tray is cleared below.
            const unassignedPastes = this.pendingPasteIds();

            // '' = no pin: the chat follows whatever model is loaded, and a
            // later global model pick is not overridden on the next send.
            const modelForConversation = '';
            console.log('[NEW CHAT] creating conversation with model:', modelForConversation);

            // Optimistic UI: reset to the empty-chat state right away so the
            // click feels instant; the DB insert completes in parallel.
            this.messages = [];
            this.attachedFiles = [];
            this.attachedFolders = [];
            this.pasteDocs = [];
            this.activeSkills = [];
            this.renderSkillChips();
            this.renderAttachedFiles();
            this.renderPasteChips();

            const bottomSpacer = document.getElementById('bottom-spacer');
            if (bottomSpacer) {
                bottomSpacer.style.height = '0px';
            }

            this.anchorMode = false;
            this.lastUserMessageElement = null;
            this.endStreamScroll();
            this.streamMarker = null;
            this.streamMarkerParent = null;
            this.pendingModelQueue = [];
            this.removeModelLoadingNote();

            this.resetToolTimeline();
            this.renderMessages();
            this.updateWelcomeScreen();
            this.updateWelcomeGreeting();

            // ConversationService.create() returns a numeric ID, not an object
            const conversationId = await conversationService.create('New Chat', modelForConversation);
            console.log('[NEW CHAT] createdId =', conversationId);
            console.log('[STATE MUTATION] currentConversationId:');
            console.log('  OLD:', prevConvId);
            console.log('  NEW:', conversationId);
            console.log('  caller: newConversation()');
            this.currentConversationId = conversationId;

            // Claim the pending pastes for the new conversation, then refresh
            // the sidebar and purge leftover empty chats — all in background.
            if (unassignedPastes.length > 0) {
                tauriClient.assignPastes(conversationId, unassignedPastes)
                    .catch(e => console.warn('[PasteVault] assign_pastes failed:', e))
                    .finally(() => this.loadPasteDocs());
            } else {
                this.loadPasteDocs();
            }
            this.loadConversations()
                .then(() => this.purgeEmptyChats(conversationId))
                .then(() => this.renderConversationList())
                .catch(e => console.warn('[NEW CHAT] background refresh failed:', e));

            this.debugChatLayout('AFTER newConversation');
            console.log('[NEW CHAT] END');
        } catch (error) {
            console.error('Failed to create conversation:', error);
            // Restore the previous chat if creation failed.
            if (prevConvId) {
                this.currentConversationId = null;
                await this.selectConversation(prevConvId);
            }
        } finally {
            this.creatingConversation = false;
        }
        
        console.log('[FLOW] EXIT newConversation');
    }

    // Delete every conversation that has no messages and no attached files,
    // except `exceptId`. Used to keep the sidebar free of blank "New Chat"
    // leftovers. Silent: no confirmation, since empty chats hold no data.
    // The list is refreshed first: message_count is computed server-side and
    // the cached copy may predate the user's last message.
    async purgeEmptyChats(exceptId) {
        await this.loadConversations();
        // Never delete a conversation that still owns work: the visible
        // chat, an in-flight generation, or a message queued behind a
        // model switch/switch — the queued send would hit a deleted row
        // and fail with a FOREIGN KEY error.
        const protectedIds = new Set([exceptId, this.currentConversationId, this.generationConversationId]);
        for (const q of this.pendingModelQueue || []) {
            if (q.convId) protectedIds.add(q.convId);
        }
        const emptyChats = this.conversations.filter(c =>
            c.id !== exceptId
            && !protectedIds.has(c.id)
            && (c.message_count ?? 0) === 0
            && (c.file_count ?? 0) === 0
        );
        if (emptyChats.length === 0) return;
        const removed = new Set();
        for (const c of emptyChats) {
            try {
                await conversationService.delete(c.id);
                removed.add(c.id);
            } catch (e) {
                console.warn('[NEW CHAT] failed to delete empty chat', c.id, e);
            }
        }
        if (removed.size > 0) {
            this.conversations = this.conversations.filter(c => !removed.has(c.id));
            this.renderConversationList();
        }
    }

    // Delete chats whose last activity is older than the retention window
    // configured in Settings → Chats. The conversation currently on screen
    // is never deleted. Runs at startup and whenever settings are saved.
    async purgeExpiredChats() {
        try {
            const s = await tauriClient.getUserSettings();
            const days = parseInt(s?.chat_retention_days, 10);
            if (!Number.isFinite(days) || days <= 0) return;
            // Defer while work is in flight: the purge only spares the
            // visible chat, but a generation or a queued model-switch
            // message can target another conversation — deleting it
            // mid-send surfaces as a FOREIGN KEY failure.
            if (this.isGenerating || (this.pendingModelQueue || []).length > 0) return;
            const deleted = await tauriClient.purgeOldConversations(days, this.currentConversationId);
            if (deleted > 0) {
                console.log(`[RETENTION] purged ${deleted} chat(s) older than ${days} days`);
                await this.loadConversations();
                if (this.currentConversationId && !this.conversations.some(c => c.id === this.currentConversationId)) {
                    this.currentConversationId = null;
                    this.messages = [];
                    this.renderMessages();
                    this.updateWelcomeScreen();
                }
                this.renderConversationList();
            }
        } catch (e) {
            console.warn('[RETENTION] purge failed:', e);
        }
    }

    async selectConversation(conversationId) {
        console.log('[FLOW] ENTER selectConversation');
        this.closeOverlayPanels();

        console.log('[STATE] selectConversation() called');
        console.log('[STATE] conversationId:', conversationId);
        console.log('[STATE] currentConversationId before:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);

        if (conversationId === this.currentConversationId) {
            console.log('[SELECT CONVERSATION] already selected, skipping reload');
            return;
        }

        this.debugChatLayout('BEFORE selectConversation');

        console.log('[STATE MUTATION] currentConversationId:');
        console.log('  OLD:', this.currentConversationId);
        console.log('  NEW:', conversationId);
        console.log('  caller: selectConversation()');
        this.currentConversationId = conversationId;

        // Reset episode tracking for new conversation
        this.resetToolTimeline();
        this.endStreamScroll();
        this.streamMarker = null;
        this.streamMarkerParent = null;
        this.pendingModelQueue = [];
        this.removeModelLoadingNote();

        // Clear per-conversation state so the reopened chat behaves exactly
        // like a fresh one: messages are rebuilt by renderMessages(), and the
        // attach tray is refilled with this conversation's linked projects.
        this.messages = [];
        this.attachedFiles = [];
        this.attachedFolders = [];
        this.renderAttachedFiles();

        console.log('[SELECT CONVERSATION] calling renderMessages()');
        await this.renderMessages();

        // If this conversation owns the running generation, replay the
        // buffered stream so the user sees it continue where it left off.
        this._replayGenerationQueue(conversationId);
        this.restoreAskUserCards();
        this.restoreApprovalCards();
        this.renderComposerPanel();

        console.log('[SELECT CONVERSATION] calling renderConversationList()');
        this.renderConversationList();
        this.updateCurrentModelDisplay();

        console.log('[SELECT CONVERSATION] calling updateWelcomeScreen()');
        this.updateWelcomeScreen();

        // Restore the projects linked to this conversation, then open the
        // view at the last user message instead of the bottom of the history.
        this.restoreConversationAttachments(conversationId);
        this.loadPasteDocs();
        this.loadActiveSkills();
        this.scrollToLastUserMessage();

        this.debugChatLayout('AFTER selectConversation');

        console.log('[FLOW] EXIT selectConversation');
    }

    // Repopulate the attach tray with the projects linked to the reopened
    // conversation (persisted in conversation_projects server-side), plus the
    // file attachments stored in the attachments table.
    async restoreConversationAttachments(conversationId) {
        try {
            const projects = await tauriClient.getConversationProjects(conversationId);
            if (this.currentConversationId !== conversationId) return; // user switched again
            if (Array.isArray(projects)) {
                this.attachedFolders = projects.map(p => ({
                    id: p.id,
                    name: p.name,
                    path: p.root_path,
                    type: 'folder',
                    fileCount: p.file_count || 0,
                }));
            }
        } catch (e) {
            console.warn('[SELECT CONVERSATION] Failed to load linked projects:', e);
        }

        try {
            const files = await attachmentService.list(conversationId);
            if (this.currentConversationId !== conversationId) return;
            if (Array.isArray(files)) {
                this.attachedFiles = files.map(a => ({
                    id: a.id,
                    name: a.original_name,
                    path: a.file_path,
                    size: a.size_bytes,
                    extension: a.extension || '',
                    type: 'file',
                }));
            }
        } catch (e) {
            console.warn('[SELECT CONVERSATION] Failed to load file attachments:', e);
        }
        this.renderAttachedFiles();
    }

    // Open a loaded conversation at the last user message (same anchor
    // position as during generation) instead of the bottom of the history.
    scrollToLastUserMessage() {
        const container = document.getElementById('messages-container');
        const messagesContent = document.getElementById('messages-content');
        if (!container || !messagesContent) return;

        const userMsgs = messagesContent.querySelectorAll('.message.user');
        const lastUser = userMsgs.length > 0 ? userMsgs[userMsgs.length - 1] : null;

        // Wait one frame so the per-message scroll-to-bottom rAFs queued by
        // addMessageToUI have run; this scroll then wins.
        requestAnimationFrame(() => {
            if (!lastUser || !lastUser.isConnected) {
                this._programmaticScrollTarget = container.scrollHeight - container.clientHeight;
                container.scrollTop = container.scrollHeight;
                return;
            }
            this.lastUserMessageElement = lastUser;
            const cRect = container.getBoundingClientRect();
            const mRect = lastUser.getBoundingClientRect();
            const target = container.scrollTop + (mRect.top - cRect.top) - 13;
            const maxScroll = container.scrollHeight - container.clientHeight;
            const clamped = Math.max(0, Math.min(target, maxScroll));
            this._programmaticScrollTarget = clamped;
            container.scrollTop = clamped;
        });
    }

    async deleteConversation(conversationId) {
        const ok = await this.showConfirmDialog({
            title: t('Delete conversation?'),
            message: t('Are you sure you want to delete this conversation? This cannot be undone.'),
            confirmLabel: t('Delete'),
        });
        if (ok) {
            try {
                await conversationService.delete(conversationId);
                this.conversations = this.conversations.filter(c => c.id !== conversationId);
                if (this.currentConversationId === conversationId) {
                    console.log('[STATE MUTATION] currentConversationId:');
                    console.log('  OLD:', this.currentConversationId);
                    console.log('  NEW:', null);
                    console.log('  caller: deleteConversation()');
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
            } catch (error) {
                console.error('Failed to delete conversation:', error);
            }
        }
    }

    async deleteAllConversations() {
        const ok = await this.showConfirmDialog({
            title: t('Delete all conversations?'),
            message: t('Are you sure you want to delete ALL conversations? This cannot be undone.'),
            confirmLabel: t('Delete all'),
        });
        if (!ok) {
            return;
        }
        
        try {
            const conversations = await conversationService.getAll();
            for (const conversation of conversations) {
                await conversationService.delete(conversation.id);
            }
            this.conversations = [];
            console.log('[STATE MUTATION] currentConversationId:');
            console.log('  OLD:', this.currentConversationId);
            console.log('  NEW:', null);
            console.log('  caller: deleteAllConversations()');
            this.currentConversationId = null;
            this.renderConversationList();
            this.renderMessages();
            this.updateWelcomeScreen();
            this.updateWelcomeGreeting();
            console.log('All conversations deleted');
        } catch (error) {
            console.error('Failed to delete all conversations:', error);
        }
    }

    // True while the user is looking at the conversation the generation
    // belongs to. When false, stream events are buffered instead of touching
    // the DOM of whatever chat happens to be open.
    _isViewingGeneration() {
        return !!(this.generationConversationId && this.currentConversationId === this.generationConversationId);
    }

    _bufferGenEvent(type, payload) {
        if (this._genEventQueue) this._genEventQueue.push({ type, payload });
    }

    // Replays buffered stream events into the freshly rendered conversation.
    // Safe to call on every select: the queue keeps the WHOLE generation and
    // the DOM is rebuilt from the DB each time, so replaying everything does
    // not duplicate (text is not persisted until generation end; tool lines
    // already rendered from the DB are deduped by data-tool-id).
    _replayGenerationQueue(conversationId) {
        if (!this.isGenerating || conversationId !== this.generationConversationId) return;
        const queue = this._genEventQueue;
        if (!queue || queue.length === 0) return;

        const messagesContent = document.getElementById('messages-content');
        if (messagesContent && !messagesContent.querySelector('.message.assistant:last-child')) {
            this.addMessageToUI('assistant', '');
        }

        // Still cold-starting and nothing streamed yet: restore the
        // "loading model" status for the conversation being viewed.
        const hasStreamedContent = queue.some(e => e.type === 'chunk' || e.type === 'tool_detected');
        if (this._modelLoading && !hasStreamedContent && this._isViewingGeneration()) {
            this.showWorkingIndicator('loading');
        }

        // Merge consecutive text chunks: replaying thousands of tiny appends
        // would re-parse markdown O(n²); concatenation is equivalent.
        // Status events mirror the live handlers so the working indicator
        // ends up in the same state the generation is actually in.
        for (let i = 0; i < queue.length; i++) {
            const ev = queue[i];
            if (ev.type === 'chunk') {
                let text = ev.payload;
                while (i + 1 < queue.length && queue[i + 1].type === 'chunk') {
                    text += queue[++i].payload;
                }
                this.hideWorkingIndicator();
                this.appendStreamingChunk(text, false);
            } else if (ev.type === 'thinking') {
                if (ev.payload != null) {
                    this.appendThinkingChunk(ev.payload);
                } else {
                    this.showWorkingIndicator('thinking');
                }
            } else if (ev.type === 'tool_detected') {
                this._contentInterrupted = true;
                this.addLiveToolCall(ev.payload);
                this.showWorkingIndicator('tool', ev.payload && ev.payload.tool_name ? this.formatToolName(ev.payload.tool_name) : '');
            } else if (ev.type === 'tool_completed') {
                this.completeLiveToolCall(ev.payload);
                this.showWorkingIndicator('waiting');
            } else if (ev.type === 'tool_failed') {
                this.failLiveToolCall(ev.payload);
                this.showWorkingIndicator('waiting');
            } else if (ev.type === 'stats') {
                this.updateGenerationStats(ev.payload);
            }
        }
    }

    setupStreaming() {
        // Listen for streaming chunks from backend
        if (window.__TAURI__) {
            window.__TAURI__.event.listen('message_chunk', (event) => {
                if (!this.isGenerating) return; // drop late chunks after stop
                const chunk = event.payload;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('chunk', chunk);
                    return;
                }
                this.hideWorkingIndicator();
                this.appendStreamingChunk(chunk, false);
            });

            // llama-server cold start: the backend emits this right before
            // generation while the model loads — show it in the chat status.
            window.__TAURI__.event.listen('model_loading', () => {
                if (!this.isGenerating) return;
                this._modelLoading = true;
                if (this._isViewingGeneration()) {
                    this.showWorkingIndicator('loading');
                }
            });

            // llama-server is up and the prompt is being processed: the wait
            // is now inference, not model loading — switch the status to
            // "Working" instead of leaving "Loading model" stuck for the
            // whole prompt-evaluation phase.
            window.__TAURI__.event.listen('model_ready', () => {
                if (!this.isGenerating) return;
                this._modelLoading = false;
                // Emitted once per generate_stream call - i.e. at every prompt
                // evaluation (prefill), including tool-loop continuations.
                // Re-show the status so silent phases between streamed chunks
                // always display the working state at the stream frontier.
                if (this._isViewingGeneration()) {
                    this.showWorkingIndicator('waiting');
                }
            });

            // ask_user tool: the backend pauses generation until the user
            // answers. The question shows as a widget above the input bar;
            // the answer is submitted back through submit_ask_user_answer
            // and the outcome appears as a regular tool line.
            window.__TAURI__.event.listen('ask_user_request', (event) => {
                const req = event.payload || {};
                if (!req.request_id || !req.question) return;
                this.pendingAskUsers.set(req.request_id, { ...req, answered: false });
                if (req.conversation_id === this.currentConversationId) {
                    this.renderAskUserCard(req.request_id);
                }
            });

            window.__TAURI__.event.listen('ask_user_resolved', (event) => {
                const p = event.payload || {};
                const pending = this.pendingAskUsers.get(p.request_id);
                if (!pending) return;
                pending.answered = true;
                this.pendingAskUsers.delete(p.request_id);
                this.renderComposerPanel();
            });

            // Permission approvals: the backend pauses command execution
            // until the user answers. Yes/No + scope dropdown render as a
            // widget above the input bar; the gated command itself appears
            // as a regular tool line once it runs or is refused.
            window.__TAURI__.event.listen('approval_request', (event) => {
                const req = event.payload || {};
                if (!req.request_id || !req.command) return;
                if (!this.pendingApprovals) this.pendingApprovals = new Map();
                this.pendingApprovals.set(req.request_id, { ...req, answered: false });
                if (req.conversation_id === this.currentConversationId) {
                    // The approval renders as a card in the message flow —
                    // any open composer sheet (mode/model/attach) closes so
                    // the request is visible where the work is happening.
                    if (this._composerKind) this.closeUserSheet();
                    this.renderApprovalCard(req);
                }
            });

            window.__TAURI__.event.listen('approval_resolved', (event) => {
                const p = event.payload || {};
                const pending = this.pendingApprovals && this.pendingApprovals.get(p.request_id);
                if (!pending) return;
                pending.answered = true;
                this.pendingApprovals.delete(p.request_id);
                document.querySelectorAll(
                    `.approval-card[data-request-id="${p.request_id}"]`
                ).forEach(card => {
                    card.classList.add('approval-answered');
                    card.querySelectorAll('button').forEach(b => { b.disabled = true; });
                    const old = card.querySelector('.approval-status');
                    if (old) old.remove();
                    const status = document.createElement('div');
                    status.className = 'approval-status';
                    status.textContent = t('Cancelled — no decision was made.');
                    card.appendChild(status);
                });
                this.renderComposerPanel();
            });

            // The idle watchdog stopped llama-server on purpose: the next
            // /health failure is expected and must not raise the
            // "llama.cpp unreachable" error notification.
            window.__TAURI__.event.listen('llama_server_stopped', () => {
                this._llamaIdleStop = true;
            });

            window.__TAURI__.event.listen('thinking_chunk', (event) => {
                if (!this.isGenerating) return;
                const payload = event.payload;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('thinking', payload);
                    return;
                }
                this.appendThinkingChunk(payload);
            });

            // The model is streaming tool_call arguments: no content or
            // reasoning chunks flow during this phase, so without this event
            // the status would stay hidden until tool_call_detected arrives.
            window.__TAURI__.event.listen('tool_call_streaming', () => {
                if (!this.isGenerating) return;
                if (!this._isViewingGeneration()) return;
                this.showWorkingIndicator('tool_prepare');
            });

            // Tool calls: rendered as compact lines inside chronological
            // .tool-timeline groups in the message flow.
            window.__TAURI__.event.listen('tool_call_detected', (event) => {
                if (!this.isGenerating) return;
                const toolCall = event.payload;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_detected', toolCall);
                    return;
                }
                console.log('[TOOLS] Tool call detected:', toolCall);
                this._contentInterrupted = true;
                this.addLiveToolCall(toolCall);
                this.showWorkingIndicator('tool', toolCall.tool_name ? this.formatToolName(toolCall.tool_name) : '');
            });

            window.__TAURI__.event.listen('tool_call_started', (event) => {
                if (!this.isGenerating) return;
                if (!this._isViewingGeneration()) return;
                const update = event.payload;
                console.log('[TOOLS] Tool call started:', update);
                this.showWorkingIndicator('tool');
            });

            window.__TAURI__.event.listen('tool_call_completed', (event) => {
                const update = event.payload;
                // Late events (after isGenerating flipped) still resolve a line
                // that is still marked running - they are not dropped.
                if (!this.isGenerating && !this.activeToolCalls.has(update?.id)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_completed', update);
                    return;
                }
                console.log('[TOOLS] Tool call completed:', update);
                this.completeLiveToolCall(update);
                if (this.isGenerating) this.showWorkingIndicator('waiting');
            });

            window.__TAURI__.event.listen('tool_call_failed', (event) => {
                const update = event.payload;
                if (!this.isGenerating && !this.activeToolCalls.has(update?.id)) return;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('tool_failed', update);
                    return;
                }
                console.log('[TOOLS] Tool call failed:', update);
                this.failLiveToolCall(update);
                if (this.isGenerating) this.showWorkingIndicator('waiting');
            });

            // Model download events
            window.__TAURI__.event.listen('model_download_completed', (event) => {
                const [modelId, filePath] = event.payload;
                console.log('[MODELS] Model download completed:', modelId, filePath);
                // Refresh the model picker list + cached model array so
                // workspace/conversation pickers see the new model too.
                this.loadModelsForPicker();
                modelService.discover()
                    .then(ms => { this.availableModels = ms || []; })
                    .catch(() => {});

                const filename = filePath ? String(filePath).split(/[\\/]/).pop() : null;
                const displayName = filename || modelId || 'model';
                // Never auto-load: the user picks when to switch. The
                // notification offers an explicit "Load model" action.
                const doLoad = async () => {
                    if (filename && filename !== this.currentModel && !this.isSwitchingModel) {
                        console.log('[MODELS] Loading downloaded model:', filename);
                        await this.selectModel(filename, filename, 'auralyne');
                        if (this.modelStatus === 'ready') {
                            await this.clearCurrentConversationModelPin();
                        }
                    }
                };

                // No model loaded at all (fresh install / all models removed):
                // load the finished download right away instead of making the
                // user dig through the picker.
                if (filename && !this.currentModel && !this.isSwitchingModel) {
                    notifications.info({
                        title: `${displayName} ${t('downloaded')}`,
                        description: t('No model was loaded — loading it now.'),
                        duration: 8000,
                        key: `model-dl-auto-${modelId || filename}`,
                    });
                    doLoad();
                    return;
                }

                notifications.success({
                    title: `${displayName} downloaded`,
                    description: t('The model finished downloading and is ready to load.'),
                    duration: 15000,
                    key: `model-dl-${modelId || filename}`,
                    actions: [
                        { label: t('Load model'), primary: true, onClick: doLoad },
                        { label: t('Later') },
                    ],
                });
            });

            // Download failures (network, hash mismatch, disk space, ...)
            window.__TAURI__.event.listen('model_download_error', (event) => {
                const [modelId, error] = event.payload || [];
                console.error('[MODELS] Download error:', modelId, error);
                const name = modelId ? String(modelId).split(/[\\/]/).pop() : 'model';
                notifications.error({
                    title: `Download failed: ${name}`,
                    description: String(error || 'Unknown error'),
                    duration: 12000,
                    key: `model-dl-err-${modelId}`,
                });
            });

            // Generation stats event
            window.__TAURI__.event.listen('generation_stats', (event) => {
                const stats = event.payload;
                if (!this._isViewingGeneration()) {
                    this._bufferGenEvent('stats', stats);
                    return;
                }
                console.log('[STATS] Generation stats received:', stats);
                this.updateGenerationStats(stats);
            });
        }
    }

    async registerMockTool() {
        try {
            const mockTool = {
                name: 'mock_echo',
                description: t('A mock tool that echoes back the arguments for testing purposes'),
                parameters: {
                    type: 'object',
                    properties: {
                        message: {
                            type: 'string',
                            description: t('The message to echo back')
                        }
                    },
                    required: ['message']
                }
            };
            await tauriClient.registerTool(mockTool);
            console.log('[TOOLS] Mock tool registered in frontend');
        } catch (error) {
            console.error('[TOOLS] Failed to register mock tool:', error);
        }
    }

    workingLabelFor(state, detail = '') {
        switch (state) {
            case 'tool':
                return detail ? `Executing ${detail}...` : 'Executing tool...';
            case 'tool_prepare':
                return 'Preparing tool call…';
            case 'thinking':
                return 'Thinking…';
            case 'loading':
                return 'Loading model…';
            case 'error':
                return 'Something went wrong';
            case 'waiting':
            default:
                return 'Working...';
        }
    }

    // ---- ask_user interactive card ----

    // ------------------------------------------------------------------
    // Composer panel: a single surface above the input bar hosting the
    // interactive widgets (ask_user questions, command approvals). The
    // chat message keeps a compact, non-interactive record of each one.
    // ------------------------------------------------------------------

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
    renderComposerPanel() {
        const panel = this.composerPanelEl();
        if (!panel) return;
        this._initComposerSheet();
        const content = document.getElementById('composer-sheet-content');
        if (!content) return;
        content.innerHTML = '';

        const convId = this.currentConversationId;
        const kind = this._composerKind;
        let hasWidgets = false;

        // Pending command approvals render as a widget glued above the
        // input bar; the in-stream card stays a passive record.
        for (const req of (this.pendingApprovals ? this.pendingApprovals.values() : [])) {
            if (req.conversation_id === convId && !req.answered) {
                content.appendChild(this.buildApprovalWidget(req));
                hasWidgets = true;
            }
        }
        for (const req of this.pendingAskUsers.values()) {
            if (req.conversation_id === convId && !req.answered) {
                content.appendChild(this.buildAskUserWidget(req));
                hasWidgets = true;
            }
        }

        // User menus only render when no mandatory widget is pending.
        if (!hasWidgets && kind === 'attach') {
            content.appendChild(this.buildAttachSheet());
        } else if (!hasWidgets && kind === 'tools') {
            content.appendChild(this.buildToolsSheet());
        } else if (!hasWidgets && kind === 'autonomy') {
            content.appendChild(this.buildAutonomySheet());
        }

        // Embedded pickers: visible only for their own kind, no widgets.
        const showPickers = !hasWidgets;
        const mp = document.getElementById('model-picker-popover');
        const tp = document.getElementById('thinking-effort-popover');
        mp?.classList.toggle('sheet-active', showPickers && kind === 'model');
        tp?.classList.toggle('sheet-active', showPickers && kind === 'thinking');

        const menuVisible = !hasWidgets
            && (content.childElementCount > 0 || kind === 'model' || kind === 'thinking');
        panel.classList.toggle('hidden', !(hasWidgets || menuVisible));

    }

    // ask_user questions live ONLY in the composer widget above the input
    // bar — no card is rendered inside the message flow. The outcome shows
    // up as a regular tool line (ask_user is no longer hidden).
    renderAskUserCard(requestId) {
        this.renderComposerPanel();
        this.requestStreamScroll();
    }

    // Interactive widget rendered inside the composer panel.
    buildAskUserWidget(req) {
        const requestId = req.request_id;
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-ask';
        widget.dataset.requestId = requestId;

        const head = document.createElement('div');
        head.className = 'composer-widget-head';
        head.textContent = t('Assistant has a question');
        widget.appendChild(head);

        const question = document.createElement('div');
        question.className = 'ask-user-question';
        question.textContent = req.question;
        widget.appendChild(question);

        const finish = (answer) => {
            if (widget.classList.contains('composer-answered')) return;
            widget.classList.add('composer-answered');
            widget.querySelectorAll('button, input').forEach(el => { el.disabled = true; });
            const pending = this.pendingAskUsers.get(requestId);
            if (pending) pending.answered = true;
            tauriClient.submitAskUserAnswer(requestId, answer).catch(err => {
                console.error('[ASK_USER] Failed to submit answer:', err);
            });
            this.renderComposerPanel();
        };

        if (Array.isArray(req.options) && req.options.length > 0) {
            const optionsEl = document.createElement('div');
            optionsEl.className = 'ask-user-options';
            for (const opt of req.options) {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className = 'ask-user-option';
                btn.textContent = opt;
                btn.addEventListener('click', () => finish(opt));
                optionsEl.appendChild(btn);
            }
            widget.appendChild(optionsEl);
        }

        const inputRow = document.createElement('div');
        inputRow.className = 'ask-user-input-row';
        const input = document.createElement('input');
        input.type = 'text';
        input.className = 'ask-user-input';
        input.placeholder = t('Type your answer…');
        const sendBtn = document.createElement('button');
        sendBtn.type = 'button';
        sendBtn.className = 'ask-user-send';
        sendBtn.textContent = t('Send');
        const skipBtn = document.createElement('button');
        sendBtn.type = 'button';
        skipBtn.className = 'ask-user-skip';
        skipBtn.textContent = t('Skip');
        sendBtn.addEventListener('click', () => {
            const value = input.value.trim();
            if (value) finish(value);
        });
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') sendBtn.click();
        });
        skipBtn.addEventListener('click', () => finish(''));
        inputRow.appendChild(input);
        inputRow.appendChild(sendBtn);
        inputRow.appendChild(skipBtn);
        widget.appendChild(inputRow);

        // Focus once the panel is visible.
        setTimeout(() => input.focus(), 50);
        return widget;
    }

    // Command approvals live ONLY in the composer widget above the input
    // bar — no card is rendered inside the message flow. The gated command
    // itself shows up as a regular tool line once it runs or is refused.
    renderApprovalCard(req) {
        this.renderComposerPanel();
        this.requestStreamScroll();
    }

    // Interactive approval widget rendered inside the composer panel,
    // glued above the input bar while a command waits for a decision.
    buildApprovalWidget(req) {
        const requestId = req.request_id;
        const widget = document.createElement('div');
        widget.className = 'composer-widget composer-widget-approval';
        widget.dataset.requestId = requestId;

        const card = document.createElement('div');
        card.className = 'approval-card';
        card.dataset.requestId = requestId;

        const head = document.createElement('div');
        head.className = 'approval-head';
        const title = document.createElement('span');
        title.className = 'approval-title';
        title.textContent = t('Command approval');
        const risk = document.createElement('span');
        risk.className = `approval-risk approval-risk-${req.risk || 'sensitive'}`;
        risk.textContent = (req.risk || 'sensitive').toUpperCase();
        head.appendChild(title);
        head.appendChild(risk);
        card.appendChild(head);

        if (req.explanation) {
            const why = document.createElement('div');
            why.className = 'approval-why';
            why.textContent = req.explanation;
            card.appendChild(why);
        }

        const pre = document.createElement('pre');
        pre.className = 'approval-cmd';
        const code = document.createElement('code');
        code.textContent = req.command;
        pre.appendChild(code);
        card.appendChild(pre);

        if (Array.isArray(req.segments) && req.segments.length > 1) {
            const segs = document.createElement('div');
            segs.className = 'approval-segments';
            for (const s of req.segments) {
                const row = document.createElement('div');
                row.className = 'approval-segment';
                const badge = document.createElement('span');
                badge.className = `approval-risk approval-risk-${s.risk}`;
                badge.textContent = s.risk;
                const txt = document.createElement('code');
                txt.textContent = s.command;
                row.appendChild(badge);
                row.appendChild(txt);
                segs.appendChild(row);
            }
            card.appendChild(segs);
        }

        if (req.preview) {
            const pv = document.createElement('pre');
            pv.className = 'approval-preview';
            pv.textContent = req.preview;
            card.appendChild(pv);
        }

        this.appendApprovalActions(card, req);
        widget.appendChild(card);
        return widget;
    }

    // Yes/No + "always allow" scope menu appended to the in-stream approval
    // card, so the request can be answered where it appears (like a tool
    // call) instead of inside the composer sheet.
    appendApprovalActions(card, req) {
        const requestId = req.request_id;
        const answered = (scope) => {
            if (card.classList.contains('approval-answered')) return;
            card.classList.add('approval-answered');
            card.querySelectorAll('button').forEach(b => { b.disabled = true; });
            const statusText = scope === 'deny'
                ? 'Refused — the command was not executed.'
                : scope === 'once'
                    ? 'Allowed once.'
                    : `Always allowed (${scope}) for this ${scope === 'global' ? 'app' : scope}.`;
            // Update every card for this request: the widget above the
            // input bar and the passive record inside the message flow.
            document.querySelectorAll(`.approval-card[data-request-id="${requestId}"]`).forEach(c => {
                c.classList.add('approval-answered');
                c.querySelectorAll('button').forEach(b => { b.disabled = true; });
                const old = c.querySelector('.approval-status');
                if (old) old.remove();
                const status = document.createElement('div');
                status.className = 'approval-status';
                status.textContent = statusText;
                c.appendChild(status);
            });
            const pending = this.pendingApprovals && this.pendingApprovals.get(requestId);
            if (pending) pending.answered = true;
            tauriClient.submitApprovalResponse(requestId, scope !== 'deny', scope === 'deny' ? 'once' : scope)
                .catch(err => console.error('[APPROVAL] submit failed:', err));
            this.renderComposerPanel();
        };

        const actions = document.createElement('div');
        actions.className = 'approval-actions';

        const yesBtn = document.createElement('button');
        yesBtn.type = 'button';
        yesBtn.className = 'approval-yes';
        yesBtn.textContent = t('Yes');
        yesBtn.addEventListener('click', () => answered('once'));

        // Compound commands can only be approved once — persistent grants
        // are per-category and must never cover chained operations.
        if (!req.compound) {
            const wrap = document.createElement('div');
            wrap.className = 'approval-yes-wrap';
            const arrow = document.createElement('button');
            arrow.type = 'button';
            arrow.className = 'approval-arrow';
            arrow.setAttribute('aria-label', 'Always allow options');
            arrow.innerHTML = '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M6 9l6 6 6-6"/></svg>';
            const menu = document.createElement('div');
            menu.className = 'approval-menu';

            const mkItem = (label, scope) => {
                const it = document.createElement('button');
                it.type = 'button';
                it.className = 'approval-menu-item';
                it.textContent = label;
                it.addEventListener('click', (e) => {
                    e.stopPropagation();
                    answered(scope);
                });
                return it;
            };
            menu.appendChild(mkItem('Yes, always allow this command on this chat', 'chat'));
            if (req.has_workspace) {
                menu.appendChild(mkItem('Yes, always allow this command on this workspace', 'workspace'));
            }
            menu.appendChild(mkItem('Yes, always allow this command', 'global'));

            arrow.addEventListener('click', (e) => {
                e.stopPropagation();
                menu.classList.toggle('open');
            });
            document.addEventListener('click', function outside(ev) {
                if (!wrap.contains(ev.target)) menu.classList.remove('open');
            }, { once: true });
            wrap.appendChild(yesBtn);
            wrap.appendChild(arrow);
            wrap.appendChild(menu);
            actions.appendChild(wrap);
        } else {
            actions.appendChild(yesBtn);
        }

        const noBtn = document.createElement('button');
        noBtn.type = 'button';
        noBtn.className = 'approval-no';
        noBtn.textContent = t('No');
        noBtn.addEventListener('click', () => answered('deny'));
        actions.appendChild(noBtn);
        card.appendChild(actions);
    }

    // Pending ask_user / approval widgets re-render from their maps after
    // the conversation DOM is rebuilt (switch, regeneration, etc.).
    restoreAskUserCards() {
        this.renderComposerPanel();
    }

    restoreApprovalCards() {
        this.renderComposerPanel();
    }

    showWorkingIndicator(state = 'waiting', detail = '') {
        if (!this.isGenerating && state !== 'error') return;

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;
        // Must stay INSIDE the last assistant .message: selectors like
        // '.message.assistant:last-child' are used by the streaming handlers.
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        if (!this.workingIndicator) {
            this.workingIndicator = document.createElement('div');
            this.workingIndicator.className = 'working-indicator';

            const logo = document.createElement('img');
            logo.className = 'working-logo';
            logo.src = auralyneLogo;
            logo.alt = 'Auralyne';

            const label = document.createElement('span');
            label.className = 'working-label';

            this.workingIndicator.appendChild(logo);
            this.workingIndicator.appendChild(label);
        }

        const label = this.workingIndicator.querySelector('.working-label');
        const newLabel = this.workingLabelFor(state, detail);

        // tool_call_streaming fires per chunk: when the displayed status is
        // already correct, skip ALL DOM work and the scroll re-plan - that
        // per-chunk layout pass was a major source of scroll jitter.
        const sig = `${state}|${newLabel}`;
        if (sig === this._workingSig
            && !this.workingIndicator.classList.contains('hidden')
            && !this.workingIndicator.classList.contains('working-indicator-exit')
            && lastMessage.contains(this.workingIndicator)) {
            return;
        }
        this._workingSig = sig;

        // Cancel any pending hide animation: the indicator is needed again.
        clearTimeout(this._workingHideTimer);
        this.workingIndicator.classList.remove('working-indicator-exit');

        // Pinned at the END of the message flow, right before the stream
        // marker: the working status stays at the visible stream frontier.
        // (Top-pinning scrolled it out of view on long multi-phase messages,
        // leaving silent phases like prompt evaluation with no status.)
        // Only re-insert when needed: every DOM move restarts the logo's CSS
        // animation - with per-chunk events that made the spinner stutter.
        const contentDiv = lastMessage.querySelector('.message-content');
        const parent = contentDiv || lastMessage;
        const marker = contentDiv && this.streamMarker && this.streamMarkerParent === contentDiv
            ? this.streamMarker
            : null;
        if (marker) {
            if (this.workingIndicator.parentNode !== contentDiv ||
                this.workingIndicator.nextElementSibling !== marker) {
                contentDiv.insertBefore(this.workingIndicator, marker);
            }
        } else if (this.workingIndicator.parentNode !== parent ||
            parent.lastElementChild !== this.workingIndicator) {
            parent.appendChild(this.workingIndicator);
        }
        const wasHidden = this.workingIndicator.classList.contains('hidden');
        this.workingIndicator.dataset.state = state;
        this.workingIndicator.classList.toggle('hidden', false);
        this.updateWorkingLabel(label, newLabel, !wasHidden);

        // Keep the status visible during generation: the stream auto-scroll
        // correction treats the indicator as part of the generation frontier.
        this.requestStreamScroll();
    }

    updateWorkingLabel(label, newLabel, animate) {
        if (label.textContent === newLabel) return;
        clearTimeout(this._workingLabelTimer);

        if (!animate) {
            label.textContent = newLabel;
            return;
        }

        // Wipe the old label out to the left, swap the text, wipe the new one in.
        label.classList.add('working-label-exit');
        this._workingLabelTimer = setTimeout(() => {
            label.textContent = newLabel;
            label.classList.remove('working-label-exit');
            label.classList.add('working-label-enter');
            requestAnimationFrame(() => {
                label.classList.remove('working-label-enter');
            });
        }, 160);
    }

    hideWorkingIndicator() {
        // First streamed chunk (or generation end) means the model is up.
        this._modelLoading = false;
        if (!this.workingIndicator) return;
        if (this.workingIndicator.classList.contains('hidden') ||
            this.workingIndicator.classList.contains('working-indicator-exit')) {
            return;
        }

        // Slide the whole indicator out to the left, then hide it.
        this._workingSig = null;
        this.workingIndicator.classList.add('working-indicator-exit');
        clearTimeout(this._workingHideTimer);
        this._workingHideTimer = setTimeout(() => {
            this.workingIndicator.classList.add('hidden');
            this.workingIndicator.classList.remove('working-indicator-exit');
        }, 180);
    }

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
                el.scrollTop = this._wheelScrollTarget;
                this._wheelScrollTarget = null;
                this._wheelScrollRaf = null;
                return;
            }
            el.scrollTop = cur + diff * 0.4;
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
        } else {
            // Generation over: every thinking preview animates closed
            // and is removed — it cannot be reopened.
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
        
        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (lastMessage) {
            const contentDiv = lastMessage.querySelector('.message-content');
            if (contentDiv) {
                // Visible content resumes: the thinking preview for this
                // phase collapses to its header.
                this._collapseThinkingBlocks(contentDiv);
                this.ensureStreamMarker(contentDiv);

                // Handle regular content
                // Create or reuse a content block for this segment.
                // The stream marker is always the last child of contentDiv, so
                // position checks must ignore it. Reuse the last .content-block
                // only when nothing comes after it - otherwise a new block
                // preserves chronological order. _contentInterrupted is set
                // when a tool call ran between two contents.
                const flowChildren = [...contentDiv.children].filter(el => el !== this.streamMarker && el !== this.workingIndicator);
                const lastFlowEl = flowChildren.length > 0 ? flowChildren[flowChildren.length - 1] : null;
                const contentBlocks = contentDiv.querySelectorAll('.content-block');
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

                let currentContent;
                if (canReuseContentBlock && !contentInterrupted) {
                    currentContent = lastContentBlock;
                } else {
                    currentContent = document.createElement('div');
                    currentContent.className = 'content-block final-content';
                    this.insertStreamFlowElement(contentDiv, currentContent);
                }

                // Accumulate raw text first, then parse markdown. Literal
                // <think> blocks are hidden: while one is open the working
                // indicator covers the status instead of raw markup.
                const rawText = (currentContent.dataset.rawText || '') + chunk;
                currentContent.dataset.rawText = rawText;
                const { visible, inThink } = this._stripThinkMarkup(rawText);
                currentContent.innerHTML = renderMarkdown(visible);
                if (inThink) {
                    this.showWorkingIndicator('thinking');
                }

                // Wrap code blocks with the header (language + copy). Syntax
                // highlighting is deferred to generation end: the markdown is
                // re-parsed every chunk, so highlighting here would be O(n²).
                this.enhanceCodeBlocks(currentContent, false);
                fitTables(currentContent);

                // Update custom scrollbar during streaming
                if (this.updateCustomScrollbar) {
                    this.updateCustomScrollbar();
                }

                // Progressive auto-scroll: keep the generation frontier
                // near 75% of the visible height (never fights manual scroll).
                this.pinStreamMarker(contentDiv);
                this.requestStreamScroll();
            }
        }
    }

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

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;
        let lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) {
            this.addMessageToUI('assistant', '');
            lastMessage = messagesContent.querySelector('.message.assistant:last-child');
            if (!lastMessage) return;
        }
        const contentDiv = lastMessage.querySelector('.message-content');
        if (!contentDiv) return;
        this.ensureStreamMarker(contentDiv);
        // The working indicator must exist BEFORE the thinking block is
        // inserted: both anchor to the stream marker, so the indicator
        // (logo + "Thinking…") lands above and the reasoning writes
        // below it.
        this.showWorkingIndicator('thinking');

        const blk = this._ensureThinkingBlock(contentDiv, episode);
        blk.raw += text;
        // Bound the rendered source: the preview only ever shows the tail,
        // so keeping the last ~20k chars is plenty and caps markdown cost.
        if (blk.raw.length > 20000) blk.raw = blk.raw.slice(-20000);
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
        };
        const line = this.createToolLineElement(record);
        record.line = line;
        const catEl = this.ensureToolCategory(groupEl, record.category, true);
        catEl.querySelector('.tool-category-body').appendChild(line);
        line.addEventListener('click', () => this.toggleToolDetail(record));

        this.activeToolCalls.set(toolCall.id, record);
        this.refreshToolGroupMeta(groupEl);
        this._startToolDurationTicker();
        this.requestStreamScroll();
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
        this.setToolLineState(record, 'failed', {
            durationMs: record.completedAt - record.startedAt,
            error: errorText,
        });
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
    ]);

    isToolCallHidden(name) {
        return AuralyneApp.HIDDEN_TOOL_NAMES.has(String(name || ''));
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
        const cat = AuralyneApp.TOOL_CATEGORIES[key] || AuralyneApp.TOOL_CATEGORIES.other;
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
        label.textContent = (AuralyneApp.TOOL_CATEGORIES[categoryKey] || AuralyneApp.TOOL_CATEGORIES.other).label;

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

    generateTitleFromMessage(content) {
        const words = content.split(/\s+/).filter(word => word.length > 0);
        const maxTitleLength = 30; // Maximum characters for title
        let title = '';
        let currentLength = 0;
        
        for (const word of words) {
            const potentialTitle = title ? `${title} ${word}` : word;
            if (potentialTitle.length <= maxTitleLength) {
                title = potentialTitle;
                currentLength = potentialTitle.length;
            } else {
                break;
            }
        }
        
        // If no words fit, use first 30 characters
        if (!title && content.length > 0) {
            title = content.substring(0, maxTitleLength);
        }
        
        return title || 'New Chat';
    }

    async sendMessage() {
        console.log('[FLOW] ENTER sendMessage');
        
        console.log('[STATE] sendMessage() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE sendMessage');
        
        console.log('[DEBUG] === sendMessage START ===');
        const messageInput = document.getElementById('message-input');
        const content = messageInput.value.trim();
        const hasPendingPastes = this.pendingPasteIds().length > 0;

        if (!content && !hasPendingPastes) {
            console.log('[FLOW] EXIT sendMessage (EMPTY CONTENT)');
            return;
        }

        // No model selected/loaded: stop here with a clear prompt instead
        // of letting the inference call fail with a cryptic backend error.
        // The typed text stays in the input for the next attempt.
        const pinnedModel = this.conversations?.find(c => c.id === this.currentConversationId)?.model;
        const effectiveModel = pinnedModel || this.currentModel;
        if (!effectiveModel || effectiveModel === 'None') {
            notifications.warning({
                key: 'no-model-selected',
                title: t('No model selected'),
                description: t('Choose a model before sending a message.'),
            });
            console.log('[FLOW] EXIT sendMessage (NO MODEL)');
            return;
        }

        if (this.isGenerating) {
            // Edit-and-resend flow: the user loaded a previous message into
            // the input via the "Edit" hover action. Sending now cuts the
            // running inference and dispatches the corrected message.
            if (!this._pendingMessageEdit) {
                console.log('[FLOW] EXIT sendMessage (ALREADY GENERATING)');
                return;
            }
            console.log('[EDIT-RESEND] Interrupting generation to resend edited message');
            this.stopGeneration();
            // Wait for the cancelled generation's backend call to fully
            // return before dispatching the new message: its finally-block
            // cleanup must not clobber the new generation's state, and the
            // shared cancel flag must not be reset while the old stream is
            // still tearing down. Bounded so a stuck tool call can't hang
            // the resend forever.
            if (this._activeGenPromise) {
                await Promise.race([
                    this._activeGenPromise.catch(() => {}),
                    new Promise(r => setTimeout(r, 20000)),
                ]);
            }
        }
        
        console.log('[SEND] currentConversationId:', this.currentConversationId);
        console.log('[SEND] messages.length:', this.messages.length);
        
        console.log('[DEBUG] sendMessage currentConversationId BEFORE check:', this.currentConversationId);
        
        // Only create new conversation if currentConversationId is null
        // NOT if messages.length === 0 (empty conversation is still valid)
        if (!this.currentConversationId) {
            console.log('[SEND] newConversation() WILL BE CALLED (currentConversationId === null)');
            await this.newConversation();
            console.log('[DEBUG] sendMessage currentConversationId AFTER newConversation:', this.currentConversationId);
        } else {
            console.log('[SEND] newConversation() WILL NOT BE CALLED (currentConversationId !== null)');
        }
        
        console.log('[DEBUG] sendMessage currentConversationId FINAL:', this.currentConversationId);
        console.log('[DEBUG] sendMessage currentModel:', this.currentModel);
        console.log('[SEND] conversation ID used for send:', this.currentConversationId);
        
        console.log('[TRANSITION] sendMessage BEFORE addMessageToUI');
        console.log('  currentConversationId:', this.currentConversationId);
        console.log('  messages.length:', this.messages.length);
        
        try {
            // Collect attachment file paths and pending Paste Vault documents
            const attachmentPaths = this.attachedFiles.map(f => f.path);
            const pasteIds = this.pendingPasteIds();

            // Add user message to UI (a paste-only message shows a placeholder)
            this.addMessageToUI('user', content || '📄 ' + t('Pasted document'));
            // Pixel wildlife scatters out of the chat column on every send.
            window.dispatchEvent(new CustomEvent('auralyne:message-sent'));
            messageInput.value = '';
            this.autoResizeMessageInput();

            // Clear attachments after sending
            this.clearAttachments();

            // The edit-resend intent is consumed by this send.
            this._pendingMessageEdit = false;
            
            console.log('[TRANSITION] after user message state mutation');
            console.log('  currentConversationId:', this.currentConversationId);
            console.log('  messages.length:', this.messages.length);

            // Switch from welcome screen to conversation view immediately,
            // even when the message ends up queued behind model loading.
            const welcomeScreen = document.getElementById('welcome-screen');
            if (welcomeScreen && welcomeScreen.classList.contains('active') && this.messages.length === 1) {
                welcomeScreen.classList.add('fading-out');
                // Wait for fade out animation to complete before updating state
                await new Promise(resolve => setTimeout(resolve, 300));
            }

            this.updateWelcomeScreen();

            // Re-anchor the user message now that the conversation layout is
            // visible: the rAF inside addMessageToUI fired while the layout was
            // still hidden (welcome fade), producing a wrong scroll position.
            if (this.lastUserMessageElement) {
                const mc = document.getElementById('messages-container');
                const bs = document.getElementById('bottom-spacer');
                if (mc && bs) {
                    requestAnimationFrame(() => {
                        this.anchorToUserMessage(mc, this.lastUserMessageElement, bs);
                    });
                }
            }

            // Only a real model switch must hold the message: the backend
            // lazy-starts llama-server on the first send, so a merely
            // "loading" status (server simply off) must NOT queue — that
            // would deadlock: the queue only drains when /health reports
            // ready, which requires the server the queued message was
            // supposed to start.
            if (this.isSwitchingModel) {
                this.pendingModelQueue.push({ content, attachmentPaths, pasteIds, convId: this.currentConversationId });
                this.showModelLoadingNote();
                this.updateSendButtonState();
                console.log('[QUEUE] Model switch in progress (' + this.modelStatus + '), message queued');
                return;
            }

            // Per-conversation model: if this chat pins a model different
            // from the loaded one, switch first — selectModel blocks until
            // llama-server is ready, then the message goes through normally.
            const convForModel = this.conversations.find(c => c.id === this.currentConversationId);
            const pinnedModel = convForModel?.model || '';
            if (pinnedModel && pinnedModel !== this.currentModel) {
                console.log('[MODEL] Conversation pins', pinnedModel, '- switching loaded model');
                await this.selectModel(pinnedModel, pinnedModel, 'auralyne');
            }

            await this._trackGen(this.dispatchMessage(content, attachmentPaths, null, pasteIds));
            // Documents are now referenced by the conversation — refresh chips
            // so pending badges turn into read-status badges.
            this.loadPasteDocs();

        } catch (error) {
            console.error('Failed to send message:', error);
            this.setGenerating(false);
            this._genEventQueue = null;
            this.generationConversationId = null;
            this.endStreamScroll();
            this.updateSendButtonState();
            this.showWorkingIndicator('error');
            notifications.error({
                title: t('Message failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        }
        
        console.log('[DEBUG] === sendMessage END ===');
        console.log('[FLOW] EXIT sendMessage');
    }

    showModelLoadingNote() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent || document.getElementById('model-loading-note')) return;

        const note = document.createElement('div');
        note.id = 'model-loading-note';
        note.className = 'model-loading-note';
        note.innerHTML = '<span class="model-loading-spinner"></span> The model is currently loading. Your message will be sent automatically.';
        messagesContent.appendChild(note);
        // No scroll here: the user-message anchor already positioned the view,
        // and jumping to scrollHeight would land on the bottom spacer.
    }

    removeModelLoadingNote() {
        const note = document.getElementById('model-loading-note');
        if (note) note.remove();
    }

    async flushModelQueue() {
        if (this.isGenerating || this.isSwitchingModel || this.modelStatus !== 'ready') return;
        if (this.pendingModelQueue.length === 0) return;

        this.removeModelLoadingNote();
        const next = this.pendingModelQueue.shift();
        await this._trackGen(this.dispatchMessage(next.content, next.attachmentPaths, next.convId, next.pasteIds));

        // Chain the next queued message, if any
        this.flushModelQueue();
    }

    // Tracks the in-flight generation promise so an edit-and-resend can wait
    // for the cancelled generation to fully unwind before dispatching the
    // corrected message.
    _trackGen(promise) {
        this._activeGenPromise = promise;
        const clear = () => {
            if (this._activeGenPromise === promise) this._activeGenPromise = null;
        };
        promise.then(clear, clear);
        return promise;
    }

    async dispatchMessage(content, attachmentPaths, convIdOverride = null, pasteIds = null) {
        // Snapshot everything the generation owns: the user may switch to
        // another chat while we await, so currentConversationId/model/mode
        // can change mid-flight. The generation keeps writing to ITS
        // conversation; stream events are buffered while detached.
        const genConvId = convIdOverride || this.currentConversationId;
        const genModel = this.currentModel;
        const genMode = this.currentMode;
        const genThinking = this.thinkingMode;
        const genFolders = [...this.attachedFolders];
        this.generationConversationId = genConvId;
        this._genEventQueue = [];
        const genSeq = ++this._genSeq;
        const viewingAtStart = this.currentConversationId === genConvId;

        try {
            // Create placeholder for assistant message — only when the
            // generation's conversation is the one on screen. Otherwise the
            // stream events are buffered and replayed on select.
            if (viewingAtStart) {
                this.addMessageToUI('assistant', '');
                this.resetToolTimeline();
            }

            this.setGenerating(true);
            this.autoScrollEnabled = true; // Reset auto-scroll when starting generation
            this.streamScrollEnabled = true;
            this._streamUpRecovery = false;
            this.updateSendButtonState();
            if (viewingAtStart) {
                this.showWorkingIndicator('waiting');
            }

            // Initialize generation statistics
            this.generationTokens = 0;
            this.generationStartTime = Date.now();
            this.generationEndTime = null;
            this.pendingGenerationStats = null; // Store stats received before DOM is ready

            // Use validated thinking mode state, not the toggle HTML element
            // The toggle should reflect the validated state via updateThinkingModeForModel()
            const thinkingMode = genThinking;

            console.log('[Frontend] Sending message with thinking_mode:', thinkingMode);
            console.log('[Frontend] Current model:', genModel);

            // Persist every pinned project into this conversation's links so
            // the attach tray is restored on reopen and project tools keep
            // working. Idempotent: re-linking an already linked project is a
            // no-op (INSERT OR IGNORE).
            if (genFolders.length > 0 && genConvId) {
                for (const folder of genFolders) {
                    try {
                        await tauriClient.setActiveProject(folder.id, genConvId);
                    } catch (e) {
                        console.warn('[PROJECT] Failed to link project to conversation:', e);
                    }
                }
            }

            // Send message to backend (streaming will be handled via events)
            const response = await messageService.send(
                genConvId,
                content,
                genModel,
                2000,
                0.7,
                0.9,
                thinkingMode,
                attachmentPaths.length > 0 ? attachmentPaths : null,
                genMode,
                pasteIds && pasteIds.length > 0 ? pasteIds : null
            );

            console.log('[Frontend] Message sent successfully');
            const stillCurrent = this._genSeq === genSeq;
            if (stillCurrent) {
                this.setGenerating(false);
                this.endStreamScroll();
            }
            // Refresh paste chips: sent documents become "referenced" but
            // must stay visible in the bar like files and projects.
            this.loadPasteDocs();
            const viewingGen = this.currentConversationId === genConvId;
            if (stillCurrent && viewingGen) {
                this.hideWorkingIndicator();
                // Show generation statistics for the last assistant message
                this.showGenerationStats();
            }
            if (stillCurrent) {
                this.generationEndTime = Date.now();
                this.updateSendButtonState();
            }

            // Update conversation title if it's first message — always on the
            // generation's conversation, even if the user is viewing another.
            // The title is generated by the model itself (short summary), not
            // truncated user text. Only one attempt per conversation.
            const conversation = this.conversations.find(c => c.id === genConvId);
            if (conversation && conversation.title === 'New Chat') {
                this._titleAttempted = this._titleAttempted || new Set();
                if (!this._titleAttempted.has(genConvId)) {
                    this._titleAttempted.add(genConvId);
                    let newTitle = null;
                    try {
                        newTitle = (await conversationService.generateTitle(genConvId) || '')
                            .replace(/[\r\n"'`]+/g, ' ').replace(/\s+/g, ' ').trim();
                        if (newTitle.length > 60) newTitle = newTitle.substring(0, 60).trim();
                        if (!newTitle || /^new chat$/i.test(newTitle)) newTitle = null;
                    } catch (titleErr) {
                        console.warn('[TITLE] AI title generation failed:', titleErr);
                    }
                    if (newTitle) {
                        console.log('Updating conversation title to "' + newTitle + '"');
                        await conversationService.updateTitle(genConvId, newTitle);
                        conversation.title = newTitle;
                        this.renderConversationList();
                    }
                }
            }

        } catch (error) {
            console.error('Failed to send message:', error);
            if (this._genSeq === genSeq) {
                this.setGenerating(false);
                this.endStreamScroll();
                this.updateSendButtonState();
                if (this.currentConversationId === genConvId) {
                    this.showWorkingIndicator('error');
                }
            }
            notifications.error({
                title: t('Message failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        } finally {
            // Any tool line still "running" here was cut short by an error or
            // a late/missing completion event. Only touch the DOM of the
            // conversation being viewed; the generation's own state is reset.
            // A superseded generation (stopped then resent) must not clear
            // the state of the generation that replaced it.
            if (this._genSeq === genSeq) {
                if (this.currentConversationId === genConvId) {
                    this.finalizeToolTimeline('interrupted');
                } else {
                    this.resetToolTimeline();
                }
                this._genEventQueue = null;
                this.generationConversationId = null;
                // Dispatch the next queued message, if any
                this.flushModelQueue();
            }
        }
    }

    showGenerationStats() {
        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        // Final pass on code blocks: syntax highlighting + header/copy chrome
        // (streaming only wraps, highlighting runs once here).
        this.enhanceCodeBlocks(lastMessage);

        // Use pending stats if available, otherwise show placeholder
        const stats = this.pendingGenerationStats;

        // Add action bar with stats after generation completes
        this.attachMessageActions(lastMessage, stats);
    }

    // Collapse very long user messages to ~7 lines with a "Voir tout"
    // toggle. Expansion grows the bubble naturally (pushes content below,
    // works during generation); collapsing restores the clamp so no empty
    // gap is left behind.
    setupUserMessageCollapse(messageEl) {
        const contentEl = messageEl.querySelector('.message-content');
        if (!contentEl || messageEl.dataset.collapseSetup) return;
        messageEl.dataset.collapseSetup = '1';

        // Measure after layout: clamp to 7 rendered lines.
        requestAnimationFrame(() => {
            const lineHeight = parseFloat(getComputedStyle(contentEl).lineHeight) || 24;
            const clampPx = Math.ceil(lineHeight * 7);
            contentEl.style.maxHeight = clampPx + 'px';
            contentEl.style.overflow = 'hidden';
            contentEl.style.position = 'relative';

            if (contentEl.scrollHeight <= clampPx + 12) {
                // Short enough: release the clamp entirely.
                contentEl.style.maxHeight = '';
                contentEl.style.overflow = '';
                contentEl.style.position = '';
                return;
            }

            messageEl.classList.add('user-message-collapsible');

            // Fade gradient at the bottom of the clamped area.
            const fade = document.createElement('div');
            fade.className = 'user-message-fade';
            contentEl.appendChild(fade);

            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'user-message-toggle';
            btn.textContent = t('See all');
            messageEl.appendChild(btn);

            let expanded = false;
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                expanded = !expanded;
                if (expanded) {
                    contentEl.style.maxHeight = 'none';
                    fade.style.display = 'none';
                    btn.textContent = t('Show less');
                    messageEl.classList.add('user-message-expanded');
                } else {
                    contentEl.style.maxHeight = clampPx + 'px';
                    fade.style.display = '';
                    btn.textContent = t('See all');
                    messageEl.classList.remove('user-message-expanded');
                }
            });
        });
    }

    // Hover actions under a user message: copy the raw text or load it back
    // into the input bar for an edit-and-resend. The generation keeps running
    // while the user edits; pressing send interrupts it and dispatches the
    // corrected message (see sendMessage / _pendingMessageEdit).
    attachUserMessageActions(messageEl, rawContent) {
        if (!rawContent || messageEl.querySelector('.user-message-actions')) return;

        const bar = document.createElement('div');
        bar.className = 'message-actions user-message-actions';
        bar.innerHTML = `
            <button type="button" class="action-btn user-copy-btn" title="${t('Copy message')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
                </svg>
                <span>${t('Copy')}</span>
            </button>
            <button type="button" class="action-btn user-edit-btn" title="${t('Edit and resend')}">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"></path>
                </svg>
                <span>${t('Edit')}</span>
            </button>
        `;
        messageEl.appendChild(bar);

        const copyBtn = bar.querySelector('.user-copy-btn');
        copyBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            navigator.clipboard.writeText(rawContent).then(() => {
                copyBtn.classList.add('copied');
                setTimeout(() => copyBtn.classList.remove('copied'), 1200);
            }).catch(err => console.warn('[USER MSG] Copy failed:', err));
        });

        const editBtn = bar.querySelector('.user-edit-btn');
        editBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            const input = document.getElementById('message-input');
            if (!input) return;
            input.value = rawContent;
            this.autoResizeMessageInput();
            input.focus();
            const len = input.value.length;
            input.setSelectionRange(len, len);
            // Marks the next send as an edit-resend: it will interrupt the
            // running generation instead of being dropped.
            this._pendingMessageEdit = true;
            this.updateSendButtonState();
        });
    }

    // Action bar under an assistant message: copy + regenerate + optional
    // generation stats. Shared by the live path (showGenerationStats) and the
    // reload path (renderMessages restores it on the last answer).
    attachMessageActions(messageEl, stats = null, { showStats = true } = {}) {
        if (!messageEl || messageEl.querySelector('.message-actions')) return;

        const tokensText = stats ? `${stats.generated_tokens} tokens` : '-- tokens';
        const hasSpeed = stats && typeof stats.tokens_per_second === 'number' && stats.tokens_per_second > 0;
        const speedText = hasSpeed ? `${stats.tokens_per_second.toFixed(1)} tok/s` : null;

        const actionsDiv = document.createElement('div');
        actionsDiv.className = 'message-actions';
        actionsDiv.innerHTML = `
            <button class="action-btn copy-btn" title="${t('Copy')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
                </svg>
            </button>
            <button class="action-btn regenerate-btn" title="${t('Regenerate')}">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="23 4 23 10 17 10"></polyline>
                    <polyline points="1 20 1 14 7 14"></polyline>
                    <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path>
                </svg>
            </button>
            ${showStats ? `<div class="message-stats">
                <span class="stat-item tokens-count">${tokensText}</span>
                ${speedText ? `<span class="stat-item tokens-speed">${speedText}</span>` : ''}
            </div>` : ''}
        `;
        messageEl.appendChild(actionsDiv);

        const regenerateBtn = actionsDiv.querySelector('.regenerate-btn');
        if (regenerateBtn) {
            regenerateBtn.addEventListener('click', () => this.regenerateLastResponse());
        }

        const copyBtn = actionsDiv.querySelector('.copy-btn');
        if (copyBtn) {
            copyBtn.addEventListener('click', () => this.copyMessageContent(messageEl, copyBtn));
        }
    }

    async regenerateLastResponse() {
        if (this.isGenerating || !this.currentConversationId) return;

        console.log('[REGENERATE] Regenerating last response for conversation:', this.currentConversationId);

        // Additive regenerate: the previous exchange stays in the UI and in
        // the DB. We re-render the user prompt (like resending it) and the
        // backend appends a new user+assistant pair; the model context
        // hides the previous answer via a horizon cutoff.
        const lastUser = [...this.messages].reverse().find(m => m.role === 'user');
        if (!lastUser) {
            notifications.info({
                title: t('Nothing to regenerate'),
                description: t('No user message found in this conversation.'),
            });
            return;
        }
        this.addMessageToUI('user', lastUser.content || '');

        // Fresh streaming placeholder + generation state (mirrors dispatchMessage,
        // minus the user message which is replayed server-side).
        const genConvId = this.currentConversationId;
        this.generationConversationId = genConvId;
        this._genEventQueue = [];
        const genSeq = ++this._genSeq;
        this.addMessageToUI('assistant', '');
        this.resetToolTimeline();
        this.setGenerating(true);
        this.autoScrollEnabled = true;
        this.streamScrollEnabled = true;
        this._streamUpRecovery = false;
        this.updateSendButtonState();
        this.showWorkingIndicator('waiting');
        this.generationTokens = 0;
        this.generationStartTime = Date.now();
        this.generationEndTime = null;
        this.pendingGenerationStats = null;

        const thinkingMode = this.thinkingMode;
        try {
            await this._trackGen(messageService.regenerate(genConvId, thinkingMode, this.currentMode));
            const stillCurrent = this._genSeq === genSeq;
            if (stillCurrent) {
                this.setGenerating(false);
                this.endStreamScroll();
            }
            if (stillCurrent && this.currentConversationId === genConvId) {
                this.hideWorkingIndicator();
                this.showGenerationStats();
            }
            if (stillCurrent) {
                this.generationEndTime = Date.now();
                this.updateSendButtonState();
            }
        } catch (error) {
            console.error('[REGENERATE] Failed to regenerate message:', error);
            if (this._genSeq === genSeq) {
                this.setGenerating(false);
                this.endStreamScroll();
                this.updateSendButtonState();
                if (this.currentConversationId === genConvId) {
                    this.showWorkingIndicator('error');
                }
            }
            notifications.error({
                title: t('Regeneration failed'),
                description: String(error && error.message ? error.message : error),
                duration: 10000,
            });
        } finally {
            if (this._genSeq === genSeq) {
                if (this.currentConversationId === genConvId) {
                    this.finalizeToolTimeline('interrupted');
                } else {
                    this.resetToolTimeline();
                }
                this._genEventQueue = null;
                this.generationConversationId = null;
                this.flushModelQueue();
            }
        }
    }

    updateGenerationStats(stats) {
        // Store stats temporarily if DOM elements aren't ready yet
        this.pendingGenerationStats = stats;

        const messagesContent = document.getElementById('messages-content');
        if (!messagesContent) return;

        const lastMessage = messagesContent.querySelector('.message.assistant:last-child');
        if (!lastMessage) return;

        const tokensCountEl = lastMessage.querySelector('.tokens-count');
        const tokensSpeedEl = lastMessage.querySelector('.tokens-speed');

        if (tokensCountEl) {
            tokensCountEl.textContent = `${stats.generated_tokens} tokens`;
        }

        const tps = stats && stats.tokens_per_second;
        if (tokensSpeedEl) {
            if (typeof tps === 'number' && tps > 0) {
                tokensSpeedEl.textContent = `${tps.toFixed(1)} tok/s`;
            } else {
                tokensSpeedEl.remove();
            }
        } else if (typeof tps === 'number' && tps > 0) {
            // Stats arrived after the actions bar was rendered without a
            // speed reading — add the span now.
            const statsBox = lastMessage.querySelector('.message-stats');
            if (statsBox) {
                const span = document.createElement('span');
                span.className = 'stat-item tokens-speed';
                span.textContent = `${tps.toFixed(1)} tok/s`;
                statsBox.appendChild(span);
            }
        }
    }

    copyMessageContent(messageElement, copyBtn) {
        const contentDiv = messageElement.querySelector('.message-content');
        if (!contentDiv) return;

        // Get text content (excluding tool calls)
        const textContent = contentDiv.innerText || contentDiv.textContent;

        navigator.clipboard.writeText(textContent).then(() => {
            console.log('[COPY] Message copied to clipboard');
            // Add animation class
            if (copyBtn) {
                copyBtn.classList.add('copied');
                setTimeout(() => copyBtn.classList.remove('copied'), 300);
            }
        }).catch(err => {
            console.error('[COPY] Failed to copy:', err);
        });
    }

    addMessageToUI(role, content, reasoningContent = null, toolCalls = []) {
        console.log('[FLOW] ENTER addMessageToUI');
        toolCalls = this.visibleToolCalls(toolCalls);

        console.log('[STATE] addMessageToUI() called');
        console.log('[STATE] role:', role);
        console.log('[STATE] content length:', content.length);
        console.log('[STATE] reasoningContent:', reasoningContent ? reasoningContent.length : 'null');
        console.log('[STATE] toolCalls:', toolCalls.length);
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar.parentElement?.tagName);

        this.debugChatLayout('addMessageToUI');

        // Clean up tool result artifacts from content when reloading
        // Models sometimes include tool results in their response, but we display them separately
        if (role === 'assistant' && toolCalls.length > 0) {
            content = this.cleanToolResultArtifacts(content);
            // Intermediate tool-loop messages were once saved with the literal
            // string "null" - treat it as empty so it doesn't render as text.
            if (content === 'null' || content === 'NULL') content = '';
        }

        // Add message to state
        this.messages.push({ role, content, reasoningContent, toolCalls });
        console.log('[STATE MUTATION] messages.push()');
        console.log('  role:', role);
        console.log('  content length:', content.length);
        console.log('  messages.length AFTER:', this.messages.length);

        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        const bottomSpacer = document.getElementById('bottom-spacer');

        if (!messagesContent || !messagesContainer || !bottomSpacer) return;

        const messageDiv = document.createElement('div');
        messageDiv.className = `message ${role}`;

        // Build message content
        let innerHTML = '<div class="message-content">';

        // Thinking/reasoning blocks are intentionally not rendered: the working
        // indicator covers the "thinking" status and reasoning_content stays
        // available in this.messages for potential future use.

        // Add content block (regular text) before tool calls
        // This matches the most common pattern: thinking -> text -> tools
        // Literal <think>…</think> markup is stripped for display (reasoning
        // is never rendered, same as the reasoning_content channel).
        const visibleContent = role === 'assistant' ? this._stripThinkMarkup(content).visible : content;
        if (visibleContent && visibleContent.trim()) {
            const parsedContent = renderMarkdown(visibleContent);
            innerHTML += `<div class="content-block final-content">${parsedContent}</div>`;
        }

        innerHTML += '</div>';

        // Action bar will be added after generation completes in showGenerationStats()
        // No action bar during generation

        messageDiv.innerHTML = innerHTML;

        // Render persisted tool calls as a timeline group AFTER the content
        // block: within an assistant turn the streamed text always precedes
        // the tool_call_detected events, so content -> tools is chronological.
        if (role === 'assistant' && toolCalls && toolCalls.length > 0) {
            const messageContent = messageDiv.querySelector('.message-content');
            if (messageContent) {
                const timeline = this.createReloadToolTimeline(toolCalls);
                const blocks = messageContent.querySelectorAll('.content-block');
                const lastBlock = blocks.length > 0 ? blocks[blocks.length - 1] : null;
                if (lastBlock) {
                    lastBlock.after(timeline);
                } else {
                    messageContent.appendChild(timeline);
                }
            }
        }

        messagesContent.appendChild(messageDiv);

        // Apply syntax highlighting to code blocks, then wrap them with the
        // header bar (language label + copy button).
        this.applySyntaxHighlighting(messageDiv);
        this.enhanceCodeBlocks(messageDiv);
        fitTables(messageDiv);
        if (role === 'user') {
            this.setupUserMessageCollapse(messageDiv);
            this.attachUserMessageActions(messageDiv, content);
        }
        
        // Anchor scrolling for user messages
        if (role === 'user') {
            this.lastUserMessageElement = messageDiv;
            this.anchorMode = true;
            this.userIsScrolling = false;
            
            // Wait for layout to complete before anchoring
            requestAnimationFrame(() => {
                this.anchorToUserMessage(messagesContainer, messageDiv, bottomSpacer);
            });
        } else if (content && content.trim() || reasoningContent || (toolCalls && toolCalls.length > 0)) {
            // For assistant messages with real content, scroll to bottom.
            // Empty streaming placeholders must NOT scroll: their rAF would
            // override the user-message anchor and push it above the viewport.
            requestAnimationFrame(() => {
                this._programmaticScrollTarget = messagesContainer.scrollHeight - messagesContainer.clientHeight;
                messagesContainer.scrollTop = messagesContainer.scrollHeight;
            });
        }
        
        // Update custom scrollbar after adding message
        if (this.updateCustomScrollbar) {
            this.updateCustomScrollbar();
        }
        
        console.log('[FLOW] EXIT addMessageToUI');
    }
    
    anchorToUserMessage(container, messageElement, spacer) {
        const TOP_OFFSET = 13; // Distance between container top and user message

        const containerRect = container.getBoundingClientRect();
        const messageRect = messageElement.getBoundingClientRect();

        // Calculate offset needed to position message near top
        const offset = messageRect.top - containerRect.top;
        const targetScrollTop = container.scrollTop + (offset - TOP_OFFSET);

        // Calculate and set bottom spacer height FIRST: the anchor target is
        // only reachable once the spacer provides the scroll room. Setting it
        // after scrollTop made the browser clamp scrollTop, the scroll event
        // then looked "manual", armed the stream latch and the next
        // generation frame yanked the view up over the history.
        const viewportHeight = container.clientHeight;
        const messageHeight = messageRect.height;
        const spacerHeight = Math.max(0, viewportHeight - messageHeight - TOP_OFFSET - 100);

        spacer.style.height = spacerHeight + 'px';

        // Apply scroll clamped to the real bounds and record the exact value
        // written so the scroll handler recognizes it as programmatic.
        const maxScroll = container.scrollHeight - container.clientHeight;
        const clamped = Math.max(0, Math.min(targetScrollTop, maxScroll));
        this._programmaticScrollTarget = clamped;
        container.scrollTop = clamped;
        console.log('[SCROLL-DBG] anchor', { target: Math.round(targetScrollTop), clamped: Math.round(clamped), maxScroll: Math.round(maxScroll), spacer: spacerHeight });
    }
    
    formatMessage(content) {
        return renderMarkdown(content);
    }

    updateSendButton() {
        const input = document.getElementById('message-input');
        const sendBtn = document.getElementById('send-btn');
        if (!sendBtn || !input) return;
        
        if (this.isGenerating) {
            // Show loading icon during generation
            sendBtn.disabled = false;
            sendBtn.innerHTML = `<span class="loading-icon">↻</span>`;
            sendBtn.title = 'Click to stop generation';
            sendBtn.classList.add('generating');
        } else {
            const hasText = input.value.trim().length > 0;
            sendBtn.disabled = !hasText;
            sendBtn.classList.remove('generating');

            if (hasText) {
                sendBtn.innerHTML = `<svg class="send-icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <line x1="22" y1="2" x2="11" y2="13"/>
                    <polygon points="22 2 15 22 11 13 2 9 22 2"/>
                </svg>`;
                sendBtn.title = 'Send message';
            } else {
                sendBtn.innerHTML = `<svg class="mic-icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/>
                    <path d="M19 10v2a7 7 0 0 1-14 0v-2"/>
                    <line x1="12" y1="19" x2="12" y2="23"/>
                    <line x1="8" y1="23" x2="16" y2="23"/>
                </svg>`;
                sendBtn.title = 'Voice input';
            }
        }
    }

    async renderMessages() {
        console.log('[FLOW] ENTER renderMessages');
        
        console.log('[STATE] renderMessages() called');
        console.log('[STATE] currentConversationId:', this.currentConversationId);
        console.log('[STATE] messages:', this.messages.length);
        const chatArea = document.querySelector('.chat-area');
        const inputBar = document.querySelector('.input-bar');
        console.log('[STATE] welcomeState:', chatArea?.classList.contains('welcome-state'));
        console.log('[STATE] conversationState:', chatArea?.classList.contains('conversation-state'));
        console.log('[STATE] inputParent:', inputBar?.parentElement?.className || inputBar?.parentElement?.tagName);
        
        this.debugChatLayout('BEFORE renderMessages');
        
        const messagesContent = document.getElementById('messages-content');
        const welcomeScreen = document.getElementById('welcome-screen');
        const welcomeInputContainer = document.querySelector('.welcome-input-container');
        
        if (!messagesContent) return;
        
        messagesContent.innerHTML = '';
        
        // Decision logic
        console.log('[RENDER DECISION]');
        console.log('  currentConversationId:', this.currentConversationId);
        console.log('  messages.length:', this.messages.length);
        console.log('  condition: !this.currentConversationId');
        console.log('  condition result:', !this.currentConversationId);
        
        if (!this.currentConversationId) {
            console.log('[RENDER DECISION] result: WELCOME');
            // Show welcome screen when no conversation
            console.log('[STATE] OLD LOGIC FOUND in renderMessages() - manipulating DOM directly');
            console.log('[STATE] welcomeScreen.classList.add("active") will be called');
            console.log('[STATE] welcomeInputContainer.appendChild(inputBar) will be called');
            console.log('[STATE] This conflicts with the new CSS state architecture!');
            
            if (welcomeScreen) {
                console.log('[CLASS MUTATION] welcome-screen BEFORE:', welcomeScreen.className);
                welcomeScreen.classList.add('active');
                console.log('[CLASS MUTATION] welcome-screen AFTER:', welcomeScreen.className);
                console.log('[CLASS MUTATION] caller: renderMessages()');
                // Move input bar to welcome screen ONLY if not already there
                if (welcomeInputContainer && inputBar) {
                    if (inputBar.parentElement !== welcomeInputContainer) {
                        console.log('[DOM MUTATION] function: renderMessages');
                        console.log('  element: input-bar');
                        console.log('  operation: appendChild');
                        console.log('  oldParent:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                        console.log('  newParent: welcome-input-container');
                        welcomeInputContainer.appendChild(inputBar);
                        
                        console.log('[INPUT PARENT] BEFORE:', inputBar.parentElement?.className || inputBar.parentElement?.tagName);
                        console.log('[INPUT PARENT] AFTER: welcome-input-container');
                        console.log('[INPUT PARENT] caller: renderMessages()');
                    } else {
                        console.log('[DOM MUTATION] input-bar already in welcome-input-container, skipping');
                    }
                }
            }
            
            this.debugChatLayout('AFTER renderMessages OLD LOGIC (welcome)');
            console.log('[FLOW] EXIT renderMessages (WELCOME)');
            return;
        }
        
        console.log('[RENDER DECISION] result: CONVERSATION');

        try {
            const messages = await messageService.getByConversation(this.currentConversationId);
            console.log('[RENDER] Loaded messages:', messages.length);

            // Filter out tool messages - they should not be displayed as content
            const filteredMessages = messages.filter(message => message.role !== 'tool');
            console.log('[RENDER] Filtered messages (no tool):', filteredMessages.length);

            // Try to load tool calls, but don't fail if it errors
            let toolCallsByMessage = {};
            try {
                const toolCalls = await tauriClient.getToolCallsForConversation(this.currentConversationId);
                console.log('[RENDER] Tool calls loaded:', toolCalls.length);
                console.log('[RENDER] Tool calls data:', JSON.stringify(toolCalls, null, 2));

                // Group tool calls by message_id
                toolCalls.forEach(tc => {
                    console.log('[RENDER] Processing tool call:', tc.id, 'for message:', tc.message_id);
                    if (!toolCallsByMessage[tc.message_id]) {
                        toolCallsByMessage[tc.message_id] = [];
                    }
                    toolCallsByMessage[tc.message_id].push(tc);
                });
                console.log('[RENDER] Tool calls grouped by message:', Object.keys(toolCallsByMessage));
            } catch (toolError) {
                console.warn('[RENDER] Failed to load tool calls:', toolError);
                // Continue without tool calls
            }

            // Intermediate tool-loop messages (empty content, no reasoning,
            // only tool_calls) are merged into ONE phase bubble per work
            // session so reload matches the live single-group rendering.
            let pendingPhaseCalls = [];
            const flushPhaseCalls = () => {
                if (pendingPhaseCalls.length === 0) return;
                this.addMessageToUI('assistant', '', null, pendingPhaseCalls);
                pendingPhaseCalls = [];
            };

            filteredMessages.forEach(message => {
                console.log('[RENDER] Rendering message:', message.id, message.role);
                const tcs = this.visibleToolCalls(toolCallsByMessage[message.id]);
                const trimmed = message.content ? String(message.content).trim() : '';
                const contentEmpty = !trimmed || trimmed === 'null';
                const hasReasoning = !!(message.reasoning_content && String(message.reasoning_content).trim());

                if (message.role === 'assistant' && contentEmpty && !hasReasoning) {
                    if (tcs.length > 0) {
                        console.log('[RENDER] Merging', tcs.length, 'tool calls into phase group for message:', message.id);
                        pendingPhaseCalls.push(...tcs);
                    } else {
                        console.log('[RENDER] Skipping empty assistant message:', message.id);
                    }
                    return;
                }

                flushPhaseCalls();
                console.log('[RENDER] Tool calls for this message:', tcs);
                this.addMessageToUI(message.role, message.content, message.reasoning_content || null, tcs);
            });
            flushPhaseCalls();

            // Restore the action bar (copy / regenerate) under the last
            // assistant answer, like after a live generation. Generation
            // stats are not persisted, so they are omitted on reload.
            const assistantEls = [...messagesContent.querySelectorAll('.message.assistant')];
            for (let i = assistantEls.length - 1; i >= 0; i--) {
                const el = assistantEls[i];
                const hasText = el.querySelector('.content-block.final-content')?.textContent.trim();
                if (hasText) {
                    this.attachMessageActions(el, null, { showStats: false });
                    break;
                }
            }

            // Update custom scrollbar after loading messages
            if (this.updateCustomScrollbar) {
                this.updateCustomScrollbar();
            }
        } catch (error) {
            console.error('Failed to load messages:', error);
        }

        console.log('[FLOW] EXIT renderMessages (CONVERSATION)');
    }

    updateModelSelectButton(model) {
        const button = document.getElementById('model-select-button');
        if (button) {
            button.textContent = model;
        }
    }
}

// Initialize app when DOM is ready
document.addEventListener('DOMContentLoaded', () => {
    new AuralyneApp();
});
