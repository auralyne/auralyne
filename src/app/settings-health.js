// AuralyneApp — Settings modal, model health, thinking mode, model settings.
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
export class SettingsHealthMethods {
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

}
