// AuralyneApp — Model selection, fit checks, recommended models.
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
export class ModelSelectMethods {
    _promptModelFit(fit, onAccept, onDecline) {
        const fmtGB = (b) => (b / 1024 ** 3).toFixed(1);
        const total = (fit.weights_bytes || 0) + (fit.mmproj_bytes || 0) + (fit.draft_bytes || 0);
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
        if (fit.ram_exceeded) {
            parts.push(t('estimated CPU-side weights (~{gb} GB) exceed your available RAM — the model may load very slowly or fail', { gb: fmtGB(fit.cpu_bytes_estimate || 0) }));
        }
        const perfNotes = {
            very_slow: {
                cpu_only: t('this plan runs on CPU only — expect a few tokens per second at best'),
                ram_exceeded: t('CPU-side weights exceed usable RAM — heavy paging will make generation extremely slow'),
            },
            slow: {
                partial_offload: t('with layers left on CPU, each token waits on the GPU↔RAM round-trip — expect noticeably slower generation'),
            },
            degraded: {
                moe_cpu_experts: t('MoE experts stay in RAM without a GPU cache — generation will be slower than a full-GPU fit'),
            },
        };
        const perfWarn = perfNotes[fit.perf_class] && perfNotes[fit.perf_class][fit.perf_note];
        if (perfWarn) {
            parts.push(perfWarn);
        }
        notifications.confirmation({
            title: t('Model too large for GPU'),
            description: t('Total weights: {gb} GB (GGUF{mmproj}). {parts} Do you want Auralyne to automatically adjust the inference parameters?', {
                gb: fmtGB(total),
                mmproj: (fit.mmproj_bytes ? ' + mmproj' : '') + (fit.draft_bytes ? ' + draft' : ''),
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
            this.modelSwitchKind = 'local';
            this.updateCurrentModelDisplay();
            this.updateSendButtonState();

            // Refresh thinking-effort levels immediately: capability
            // detection is file-based and the backend now marks the new
            // model selected before the (possibly minutes-long) server
            // load, so the picker does not wait for the model to be
            // ready. The post-switch call below stays as the
            // authoritative refresh.
            this.updateThinkingModeForModel();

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
                    } else if (res && res.fit && (res.fit.perf_class === 'slow' || res.fit.perf_class === 'very_slow' || res.fit.perf_class === 'degraded')) {
                        // Plans that need no adjustment can still be slow
                        // (CPU-only, RAM paging) — surface the warning
                        // without blocking the switch.
                        const perfNotes = {
                            very_slow: {
                                cpu_only: t('Running on CPU only — expect a few tokens per second at best.'),
                                ram_exceeded: t('CPU-side weights exceed usable RAM — heavy paging will make generation extremely slow.'),
                            },
                            slow: {
                                partial_offload: t('Some layers stay on CPU — each token waits on the GPU↔RAM round-trip, so generation will be slower.'),
                            },
                            degraded: {
                                moe_cpu_experts: t('MoE experts stay in RAM without a GPU cache — generation will be slower than a full-GPU fit.'),
                            },
                        };
                        const msg = perfNotes[res.fit.perf_class] && perfNotes[res.fit.perf_class][res.fit.perf_note];
                        if (msg) {
                            notifications.warning({
                                title: t('Performance warning'),
                                description: msg,
                            });
                        }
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
            this.modelSwitchKind = 'api';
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
}
