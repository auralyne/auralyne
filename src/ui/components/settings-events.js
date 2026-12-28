// SettingsPanel — Main view event bindings.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
const { VIEW_ALL_MODELS } = _sh;

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';
import { TELEMETRY_CATEGORIES } from './TelemetryConsent.js';

export class SettingsEventsMethods {
    bindMainEvents() {
        this.loadPermissionsSection();
        this.loadProvidersSection();
        this.bindProviderListEvents();
        this.bindTelemetrySection();

        // Assistant: default-instructions toggle + personal instructions textarea
        const useDefaultToggle = document.getElementById('setting-use-default-instructions');
        if (useDefaultToggle) {
            useDefaultToggle.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.use_default_instructions = useDefaultToggle.checked;
                this.render(); // enable/disable the textarea
                await this.saveSettings();
                this.showToast(useDefaultToggle.checked
                    ? t('Default instructions enabled')
                    : t('Personal instructions enabled'));
            });
        }
        const customInstructions = document.getElementById('setting-custom-instructions');
        if (customInstructions) {
            customInstructions.addEventListener('input', () => {
                if (this.userSettings) {
                    this.userSettings.custom_instructions = customInstructions.value;
                }
            });
            customInstructions.addEventListener('change', () => this.saveSettings());
        }

        // Profile: nickname shown in the welcome greeting
        // Theme swipe switch: drag or click either half; the thumb tracks
        // the pointer while dragging and snaps on release.
        const themeSwipe = document.getElementById('theme-swipe');
        if (themeSwipe) {
            const swipeOpts = [...themeSwipe.querySelectorAll('.theme-swipe-opt')];
            const swipeThumb = themeSwipe.querySelector('.theme-swipe-thumb');
            const storedTheme = localStorage.getItem('auralyne_theme') || 'dark-nature';
            let swipeTheme = storedTheme.startsWith('light') ? 'light-nature' : 'dark-nature';
            const halfWidth = () => (themeSwipe.getBoundingClientRect().width - 8) / 2;
            const paintSwipe = (v) => {
                swipeTheme = v;
                swipeThumb.style.transform = `translateX(${v === 'light-nature' ? halfWidth() : 0}px)`;
                swipeOpts.forEach(o => o.classList.toggle('active', o.dataset.theme === v));
            };
            paintSwipe(swipeTheme);
            const pickAt = (clientX) => {
                const r = themeSwipe.getBoundingClientRect();
                return clientX < r.left + r.width / 2 ? 'dark-nature' : 'light-nature';
            };
            let swipeDrag = null;
            themeSwipe.addEventListener('pointerdown', (e) => {
                swipeDrag = { x: e.clientX, theme: swipeTheme };
                swipeThumb.style.transition = 'none';
                themeSwipe.setPointerCapture(e.pointerId);
                e.preventDefault();
            });
            themeSwipe.addEventListener('pointermove', (e) => {
                if (!swipeDrag) return;
                const half = halfWidth();
                const base = swipeDrag.theme === 'light-nature' ? half : 0;
                const dx = Math.max(-half, Math.min(half, e.clientX - swipeDrag.x));
                swipeThumb.style.transform = `translateX(${Math.max(0, Math.min(half * 2, base + dx))}px)`;
            });
            const endSwipe = (e) => {
                if (!swipeDrag) return;
                swipeDrag = null;
                swipeThumb.style.transition = '';
                const picked = pickAt(e.clientX);
                const stored = localStorage.getItem('auralyne_theme') || 'dark-nature';
                const storedFamily = stored.startsWith('light') ? 'light-nature' : 'dark-nature';
                paintSwipe(picked);
                if (picked !== storedFamily || stored !== picked) this.applyTheme(picked);
            };
            themeSwipe.addEventListener('pointerup', endSwipe);
            themeSwipe.addEventListener('pointercancel', endSwipe);
        }

        document.querySelectorAll('input[name="auralyne-wildlife"]').forEach(radio => {
            radio.addEventListener('change', (e) => {
                setWildlifeSpecies(e.target.value);
                document.querySelectorAll('#wildlife-grid .wildlife-card').forEach(c => c.classList.remove('selected'));
                e.target.closest('.wildlife-card')?.classList.add('selected');
            });
        });

        const langSelect = document.getElementById('setting-language');
        if (langSelect) {
            langSelect.addEventListener('change', async () => {
                setLang(langSelect.value);
                // Persist so the assistant reply language follows the UI.
                if (this.userSettings) {
                    this.userSettings.language = langSelect.value;
                    await this.saveSettings();
                }
                // Re-render so the whole panel switches language at once.
                this.render();
            });
        }

        const nicknameInput = document.getElementById('setting-nickname');
        if (nicknameInput) {
            nicknameInput.addEventListener('input', () => {
                if (this.userSettings) {
                    this.userSettings.nickname = nicknameInput.value;
                }
            });
            nicknameInput.addEventListener('change', () => this.saveSettings());
        }

        // Inference engine: eager llama-server start at launch
        const autostartToggle = document.getElementById('setting-llama-autostart');
        if (autostartToggle) {
            autostartToggle.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.llama_autostart = autostartToggle.checked;
                await this.saveSettings(); // backend hot-starts the server when enabled
                this.showToast(autostartToggle.checked
                    ? t('llama.cpp will start at launch')
                    : t('llama.cpp will start on first message'));
            });
        }

        // Storage: models folder change/reset
        const modelsDirChange = document.getElementById('setting-models-dir-change');
        if (modelsDirChange) modelsDirChange.addEventListener('click', () => this.changeModelsDir());
        const modelsDirReset = document.getElementById('setting-models-dir-reset');
        if (modelsDirReset) modelsDirReset.addEventListener('click', () => this.resetModelsDir());

        // Inference engine: idle auto-unload delay (minutes)
        const idleSlider = document.getElementById('setting-llama-idle');
        const idleValue = document.getElementById('setting-llama-idle-value');
        if (idleSlider) {
            const setFill = (val) => {
                const min = parseFloat(idleSlider.min);
                const max = parseFloat(idleSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                idleSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(idleSlider.value);
            idleSlider.addEventListener('input', () => {
                if (idleValue) idleValue.textContent = `${idleSlider.value} min`;
                setFill(idleSlider.value);
            });
            idleSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.llama_idle_timeout_minutes = parseInt(idleSlider.value, 10);
                await this.saveSettings(); // watchdog reads it every 30s
                this.showToast(`${t('llama.cpp unloads after')} ${idleSlider.value} ${t('min idle')}`);
            });
        }

        // Images: max dimension
        const maxDimSlider = document.getElementById('setting-max-image-dimension');
        const maxDimValue = document.getElementById('setting-max-image-dimension-value');
        if (maxDimSlider) {
            const setFill = (val) => {
                const min = parseFloat(maxDimSlider.min);
                const max = parseFloat(maxDimSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                maxDimSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(maxDimSlider.value);
            maxDimSlider.addEventListener('input', () => {
                if (maxDimValue) maxDimValue.textContent = `${maxDimSlider.value} px`;
                setFill(maxDimSlider.value);
            });
            maxDimSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.max_image_dimension = parseInt(maxDimSlider.value, 10);
                await this.saveSettings();
                this.showToast(`${t('Max image dimension:')} ${maxDimSlider.value} px`);
            });
        }

        // Auralyne Flow: screenshot cadence + frame quality (stored in the
        // extension's freefall-settings.json; read at each session start).
        const ffEvery = document.getElementById('setting-ff-screenshot-every');
        const ffEveryValue = document.getElementById('setting-ff-screenshot-every-value');
        const ffQuality = document.getElementById('setting-ff-quality');
        const ffQualityValue = document.getElementById('setting-ff-quality-value');
        const ffSection = document.getElementById('auralyne-flow-section');
        if (ffEvery && ffQuality) {
            const qualityLabel = (q) => ({ low: t('Low'), medium: t('Medium'), high: t('High') }[q] || t('Medium'));
            const applyFlowSettings = (s) => {
                const n = Math.min(10, Math.max(1, parseInt(s?.screenshot_every_actions, 10) || 3));
                ffEvery.value = String(n);
                if (ffEveryValue) ffEveryValue.textContent = `${n} ${t('actions')}`;
                const q = ['low', 'medium', 'high'].includes(s?.jpeg_quality) ? s.jpeg_quality
                    : (typeof s?.jpeg_quality === 'number' ? (s.jpeg_quality <= 0.55 ? 'low' : s.jpeg_quality >= 0.8 ? 'high' : 'medium') : 'medium');
                ffQuality.value = q;
                if (ffQualityValue) ffQualityValue.textContent = qualityLabel(q);
            };
            tauriClient.freefallSettingsGet().then(applyFlowSettings).catch(() => {
                // Off-Windows or Flow missing: keep the section but say why.
                const desc = document.getElementById('auralyne-flow-desc');
                if (desc) desc.textContent = t('Auralyne Flow requires Windows.');
            });
            const saveFlow = async () => {
                try {
                    const s = await tauriClient.freefallSettingsSet(
                        parseInt(ffEvery.value, 10),
                        ffQuality.value,
                    );
                    applyFlowSettings(s);
                    this.showToast(t('Auralyne Flow settings saved'));
                } catch (e) {
                    this.showToast(t('Failed to save Auralyne Flow settings: ') + e, true);
                }
            };
            ffEvery.addEventListener('input', () => {
                if (ffEveryValue) ffEveryValue.textContent = `${ffEvery.value} ${t('actions')}`;
            });
            ffEvery.addEventListener('change', saveFlow);
            ffQuality.addEventListener('change', () => {
                if (ffQualityValue) ffQualityValue.textContent = qualityLabel(ffQuality.value);
                saveFlow();
            });
        }

        const showAll = document.getElementById('settings-show-all-models');
        if (showAll) showAll.addEventListener('click', () => {
            this.view = VIEW_ALL_MODELS;
            this.render();
        });

        const rerunOnboarding = document.getElementById('settings-rerun-onboarding');
        if (rerunOnboarding) rerunOnboarding.addEventListener('click', () => {
            // Same flag the onboarding panel's debug escape hatch reads:
            // on next boot it bypasses both the done-flag and the
            // existing-models shortcut, so the full wizard replays.
            localStorage.setItem('auralyne_onboarding_force', '1');
            location.reload();
        });

        const runtimeCheck = document.getElementById('settings-runtime-check');
        if (runtimeCheck) runtimeCheck.addEventListener('click', async () => {
            runtimeCheck.disabled = true;
            try {
                await tauriClient.runtimeCheckNow();
                this.showToast(t('Runtime update check started'));
            } catch (e) {
                this.showToast(t('Runtime check failed: ') + e, true);
            } finally {
                runtimeCheck.disabled = false;
            }
        });

        document.querySelectorAll('.settings-model-card').forEach(card => {
            card.addEventListener('click', () => this.openModelConfig(card.dataset.model));
        });

        document.querySelectorAll('.settings-profile-card').forEach(card => {
            card.addEventListener('click', async () => {
                const profile = card.dataset.profile;
                if (!this.userSettings) return;
                this.userSettings.inference_profile = profile;
                this.render(); // update active state
                await this.saveSettings(); // hot-applied by backend
                this.showToast(profile === 'custom'
                    ? t('Custom profile: default parameters applied')
                    : t('Profile applied to the current model'));
            });
        });

        // Global default context slider: position indexes the shared
        // context ladder (1k steps to 24k, 4k to 64k, then big presets).
        const ctxSlider = document.getElementById('setting-default-context-slider');
        const ctxValue = document.getElementById('setting-default-context-value');
        if (ctxSlider) {
            const sliderCtx = () => this.contextAtSliderIndex(ctxSlider.value);
            const setFill = (val) => {
                const min = parseFloat(ctxSlider.min);
                const max = parseFloat(ctxSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                ctxSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(ctxSlider.value);
            ctxSlider.addEventListener('input', () => {
                if (ctxValue) ctxValue.textContent = this.formatContextSize(sliderCtx());
                setFill(ctxSlider.value);
            });
            ctxSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                this.userSettings.default_context_size = sliderCtx();
                await this.saveSettings(); // hot-applied by backend
                this.showToast(`${t('Default context set to')} ${this.formatContextSize(sliderCtx())}`);
            });
        }

        // Paste Vault threshold slider (steps of 100, saved on release)
        const pasteSlider = document.getElementById('setting-paste-threshold');
        const pasteValue = document.getElementById('setting-paste-threshold-value');
        if (pasteSlider) {
            const setFill = (val) => {
                const min = parseFloat(pasteSlider.min);
                const max = parseFloat(pasteSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                pasteSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(pasteSlider.value);
            pasteSlider.addEventListener('input', () => {
                if (pasteValue) pasteValue.textContent = this.formatPasteThreshold(pasteSlider.value);
                setFill(pasteSlider.value);
            });
            pasteSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                const v = this.clampPasteThreshold(pasteSlider.value);
                this.userSettings.paste_threshold = v;
                await this.saveSettings(); // hot-applied by backend
                this.showToast(`${t('Paste threshold set to')} ${this.formatPasteThreshold(pasteSlider.value)}`);
            });
        }

        // Chats: auto-delete retention (days, saved on release)
        const retentionSlider = document.getElementById('setting-chat-retention');
        const retentionValue = document.getElementById('setting-chat-retention-value');
        if (retentionSlider) {
            const setFill = (val) => {
                const min = parseFloat(retentionSlider.min);
                const max = parseFloat(retentionSlider.max);
                const pct = max > min ? ((parseFloat(val) - min) / (max - min)) * 100 : 0;
                retentionSlider.style.setProperty('--fill', `${Math.min(100, Math.max(0, pct))}%`);
            };
            setFill(retentionSlider.value);
            retentionSlider.addEventListener('input', () => {
                if (retentionValue) retentionValue.textContent = `${retentionSlider.value} ${t('days')}`;
                setFill(retentionSlider.value);
            });
            retentionSlider.addEventListener('change', async () => {
                if (!this.userSettings) return;
                const days = this.clampChatRetention(retentionSlider.value);
                this.userSettings.chat_retention_days = days;
                await this.saveSettings();
                // Apply immediately: the app listens to settings-changed and
                // runs the retention purge with the chat on screen spared.
                this.showToast(`${t('Chats older than')} ${days} ${t('days will be auto-deleted')}`);
            });
        }

        // Danger zone: five irreversible bulk actions, each behind a
        // confirmation modal that spells out what will be lost.
        const dangerConfirm = async ({ title, message, confirmLabel }) => {
            const ok = await this.showModal({
                title,
                message: `${message} ${t('This action is irreversible.')}`,
                actions: [
                    { label: t('Cancel'), value: null },
                    { label: confirmLabel, value: 'confirm', primary: true },
                ],
            });
            return ok === 'confirm';
        };

        const dangerChats = document.getElementById('settings-danger-chats');
        if (dangerChats) {
            dangerChats.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all chats?'),
                    message: t('Every conversation and its messages will be permanently deleted. Workspaces are kept but become empty.'),
                    confirmLabel: t('Delete all'),
                })) return;
                try {
                    const count = await settingsService.deleteAllChats();
                    this.showToast(`${count} ${t('chat(s) deleted')}`);
                    window.dispatchEvent(new CustomEvent('auralyne:conversations-changed'));
                } catch (e) {
                    console.error('[Settings] delete all chats failed:', e);
                    this.showToast(t('Failed to delete chats'));
                }
            });
        }

        const dangerModels = document.getElementById('settings-danger-models');
        if (dangerModels) {
            dangerModels.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all models?'),
                    message: t('Every downloaded model file will be permanently deleted (several GB). llama-server is stopped first. You can re-download models from the marketplace later.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerModels.disabled = true;
                try {
                    const n = await tauriClient.deleteAllModels();
                    this.showToast(`${n} ${t('model(s) deleted')}`);
                    this.installedModels = [];
                    this.modelStats = [];
                    window.dispatchEvent(new CustomEvent('auralyne:models-changed'));
                    this.render();
                } catch (e) {
                    console.error('[Settings] delete all models failed:', e);
                    this.showToast(t('Failed to delete models: ') + e);
                } finally {
                    dangerModels.disabled = false;
                }
            });
        }

        const dangerMcp = document.getElementById('settings-danger-mcp');
        if (dangerMcp) {
            dangerMcp.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all MCP connections?'),
                    message: t('Every configured MCP server will be removed, including their stored credentials and OAuth tokens. Their tools disappear from chats immediately.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerMcp.disabled = true;
                try {
                    const connectors = await tauriClient.getMcpConnectors();
                    let removed = 0;
                    for (const c of connectors || []) {
                        try { await tauriClient.removeMcpConnector(c.id); removed++; }
                        catch (e) { console.error('[Settings] remove connector failed:', c.id, e); }
                    }
                    this.showToast(`${removed} ${t('MCP connection(s) deleted')}`);
                } catch (e) {
                    console.error('[Settings] delete MCP connections failed:', e);
                    this.showToast(t('Failed to delete MCP connections'));
                } finally {
                    dangerMcp.disabled = false;
                }
            });
        }

        const dangerWorkspaces = document.getElementById('settings-danger-workspaces');
        if (dangerWorkspaces) {
            dangerWorkspaces.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Delete all workspaces?'),
                    message: t('Every workspace and its files, instructions and chats will be permanently deleted.'),
                    confirmLabel: t('Delete all'),
                })) return;
                dangerWorkspaces.disabled = true;
                try {
                    const workspaces = await tauriClient.getAllWorkspaces(true);
                    let removed = 0;
                    for (const w of workspaces || []) {
                        try { await tauriClient.deleteWorkspace(w.id); removed++; }
                        catch (e) { console.error('[Settings] delete workspace failed:', w.id, e); }
                    }
                    this.showToast(`${removed} ${t('workspace(s) deleted')}`);
                    window.dispatchEvent(new CustomEvent('auralyne:workspaces-changed'));
                } catch (e) {
                    console.error('[Settings] delete workspaces failed:', e);
                    this.showToast(t('Failed to delete workspaces'));
                } finally {
                    dangerWorkspaces.disabled = false;
                }
            });
        }

        const dangerReset = document.getElementById('settings-danger-reset');
        if (dangerReset) {
            dangerReset.addEventListener('click', async () => {
                if (!await dangerConfirm({
                    title: t('Reset the entire app?'),
                    message: t('This wipes EVERYTHING: all chats, all downloaded models, all settings, all MCP connections and all workspaces — like a fresh install. The app will restart immediately.'),
                    confirmLabel: t('Reset everything'),
                })) return;
                dangerReset.disabled = true;
                try {
                    await tauriClient.factoryReset();
                    localStorage.setItem('auralyne_onboarding_force', '1');
                    const { relaunch } = await import('@tauri-apps/api/process');
                    await relaunch();
                } catch (e) {
                    console.error('[Settings] factory reset failed:', e);
                    this.showToast(t('Reset failed: ') + e);
                    dangerReset.disabled = false;
                }
            });
        }

        // GPU Manager: per-model placement editor
        document.querySelectorAll('.gpu-configure-btn').forEach(btn => {
            btn.addEventListener('click', () => this.openGpuConfig(btn.dataset.gpuModel));
        });

    }

    // Privacy section: per-category telemetry consent. Loads the stored
    // decision, lets the user toggle categories, save, or withdraw all
    // consent. An all-false save is an explicit refusal, not "undecided".
    bindTelemetrySection() {
        const list = document.getElementById('telemetry-consent-list');
        const saveBtn = document.getElementById('telemetry-save');
        const withdrawBtn = document.getElementById('telemetry-withdraw');
        const statusEl = document.getElementById('telemetry-status');
        if (!list) return;

        const render = (state) => {
            const cats = state?.categories || {};
            const anyOn = TELEMETRY_CATEGORIES.some(c => cats[c.key]);
            list.innerHTML = TELEMETRY_CATEGORIES.map(c => `
                <label class="telemetry-consent-cat">
                    <input type="checkbox" class="telemetry-consent-check" data-cat="${c.key}" ${cats[c.key] ? 'checked' : ''} />
                    <span class="telemetry-consent-cat-text">
                        <span class="telemetry-consent-cat-title">${this.escapeHtml(t(c.title))}</span>
                        <span class="telemetry-consent-cat-desc">${this.escapeHtml(t(c.desc))}</span>
                    </span>
                </label>`).join('');
            if (statusEl) {
                statusEl.textContent = !state || !state.decided
                    ? t('No choice recorded yet — you will be asked on next launch.')
                    : (anyOn
                        ? t('Telemetry is enabled for the selected categories.')
                        : t('Telemetry is disabled — nothing is sent.'));
            }
        };

        const collect = () => {
            const cats = {};
            list.querySelectorAll('.telemetry-consent-check').forEach(cb => {
                cats[cb.dataset.cat] = cb.checked;
            });
            return cats;
        };

        tauriClient.getTelemetryConsent()
            .then(render)
            .catch(() => {
                list.innerHTML = `<p class="settings-hint">${this.escapeHtml(t('Telemetry status unavailable.'))}</p>`;
            });

        const policyBtn = document.getElementById('telemetry-policy');
        if (policyBtn) {
            policyBtn.addEventListener('click', () => {
                tauriClient.openExternalUrl('https://auralyne.github.io/telemetry.html').catch(() => {});
            });
        }

        const persist = async (cats, btn, toastKey) => {
            btn.disabled = true;
            try {
                const state = await tauriClient.setTelemetryConsent(cats);
                render(state);
                this.showToast(t(toastKey));
            } catch (e) {
                this.showToast(`${t('Failed to save privacy settings')}: ${e}`, true);
            } finally {
                btn.disabled = false;
            }
        };

        if (saveBtn) {
            saveBtn.addEventListener('click', () => persist(collect(), saveBtn, 'Privacy settings saved'));
        }
        if (withdrawBtn) {
            withdrawBtn.addEventListener('click', () => persist(
                Object.fromEntries(TELEMETRY_CATEGORIES.map(c => [c.key, false])),
                withdrawBtn,
                'Telemetry consent withdrawn',
            ));
        }
    }

}
