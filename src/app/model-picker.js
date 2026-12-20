// AuralyneApp — Model picker list and autonomy/mode settings.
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
export class ModelPickerMethods {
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
}
