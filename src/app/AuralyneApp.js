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
import { telemetryConsent } from '../ui/components/TelemetryConsent.js';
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

// Feature modules: method classes mixed into AuralyneApp.prototype.
import { WelcomeMethods } from './welcome.js';
import { EventsMethods } from './events.js';
import { DndMethods } from './dnd.js';
import { AttachmentsMethods } from './attachments.js';
import { SidebarMethods } from './sidebar.js';
import { ModelPickerMethods } from './model-picker.js';
import { ComposerInputMethods } from './composer-input.js';
import { ModelSelectMethods } from './model-select.js';
import { OverlaysMethods } from './overlays.js';
import { PasteSkillsMethods } from './paste-skills.js';
import { SettingsHealthMethods } from './settings-health.js';
import { ConversationsMethods } from './conversations.js';
import { ConvListMethods } from './conv-list.js';
import { StreamingMethods } from './streaming.js';
import { SheetsMethods } from './sheets.js';
import { CardsMethods } from './cards.js';
import { AutoscrollMethods } from './autoscroll.js';
import { ThinkingMethods } from './thinking.js';
import { ToolTimelineMethods } from './tools-timeline.js';
import { ToolTimelineDetailMethods } from './tools-timeline-detail.js';
import { MessagingMethods } from './messaging.js';
import { MessagesUiMethods } from './messages-ui.js';
import { TaskFlowMethods } from './taskflow.js';
import { applyMixins } from '../utils/mixins.js';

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
        this.mtpEnabled = localStorage.getItem('mtpEnabled') === 'true';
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
            // Anonymous telemetry consent: shows the dialog only when no
            // decision is stored (fresh install AND upgrades from versions
            // that predate telemetry). Fire-and-forget, self-catching —
            // runs early so a slow backend load can never hide it.
            ['initTelemetryConsent', () => telemetryConsent.init()],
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

}

applyMixins(AuralyneApp, [
    WelcomeMethods,
    EventsMethods,
    DndMethods,
    AttachmentsMethods,
    SidebarMethods,
    ModelPickerMethods,
    ComposerInputMethods,
    ModelSelectMethods,
    OverlaysMethods,
    PasteSkillsMethods,
    SettingsHealthMethods,
    ConversationsMethods,
    ConvListMethods,
    StreamingMethods,
    SheetsMethods,
    CardsMethods,
    AutoscrollMethods,
    ThinkingMethods,
    ToolTimelineMethods,
    ToolTimelineDetailMethods,
    MessagingMethods,
    MessagesUiMethods,
    TaskFlowMethods,
]);


// Initialize app when DOM is ready
document.addEventListener('DOMContentLoaded', () => {
    new AuralyneApp();
});
