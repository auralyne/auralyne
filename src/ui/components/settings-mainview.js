// SettingsPanel — Main settings view renderer.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

export class SettingsMainViewMethods {
    renderMainView() {
        const recent = this.modelStats.slice(0, 3);
        const useDefaultInstructions = this.userSettings?.use_default_instructions !== false;
        const customInstructions = this.userSettings?.custom_instructions || '';
        const nickname = this.userSettings?.nickname || '';
        const llamaAutostart = this.userSettings?.llama_autostart === true;
        const idleMinutes = this.clampIdleMinutes(this.userSettings?.llama_idle_timeout_minutes);
        return `
            <div class="settings-section">
                <h2 class="settings-section-title">${t('Profile')}</h2>
                <p class="settings-section-desc">${t('How Auralyne addresses you.')}</p>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-nickname">${t('Nickname')}</label>
                    <input type="text" id="setting-nickname" class="settings-text-input" maxlength="30"
                        placeholder="${t('e.g. Alex')}" value="${this.escapeHtml(nickname)}" />
                    <p class="settings-hint">${t('Shown in the greeting on the home screen: "Good evening Alex".')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Appearance')}</h2>
                <p class="settings-section-desc">${t('Color theme and pixel decor.')}</p>
                <div class="theme-swipe" id="theme-swipe">
                    <span class="theme-swipe-thumb" aria-hidden="true"></span>
                    <button type="button" class="theme-swipe-opt" data-theme="dark-nature">${t('Dark')}</button>
                    <button type="button" class="theme-swipe-opt" data-theme="light-nature">${t('Light')}</button>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label">${t('Pixel wildlife')}</label>
                    <div class="wildlife-grid" id="wildlife-grid">
                        <label class="wildlife-card ${currentSpecies() === 'off' ? 'selected' : ''}">
                            <input type="radio" name="auralyne-wildlife" value="off" ${currentSpecies() === 'off' ? 'checked' : ''} />
                            <span class="wildlife-preview wildlife-preview--off" aria-hidden="true"></span>
                            <span class="wildlife-name">${t('Off')}</span>
                        </label>
                        ${WILDLIFE_SPECIES.map(s => `
                        <label class="wildlife-card ${currentSpecies() === s.id ? 'selected' : ''}">
                            <input type="radio" name="auralyne-wildlife" value="${s.id}" ${currentSpecies() === s.id ? 'checked' : ''} />
                            <img class="wildlife-preview" src="${speciesPreviewDataURL(s.id)}" alt="" draggable="false" />
                            <span class="wildlife-name">${this.escapeHtml(t(s.label))}</span>
                        </label>`).join('')}
                    </div>
                    <p class="settings-hint">${t('One ambient animal species drifting behind the chat.')}</p>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-language">${t('Language')}</label>
                    <select id="setting-language" class="settings-text-input">
                        ${LANGS.map(l => `<option value="${l}" ${getLang() === l ? 'selected' : ''}>${LANG_NAMES[l]}</option>`).join('')}
                    </select>
                    <p class="settings-hint">${t('Interface and reply language — applies immediately.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Assistant')}</h2>
                <p class="settings-section-desc">${t('Personalize how Auralyne behaves in every conversation.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-use-default-instructions">${t('Use default instructions')}</label>
                            ${this.infoIcon(t('Built-in behavioral guidelines. Turn it off to inject your own personalized instructions below instead.'))}
                        </span>
                        <div class="settings-toggle">
                            <input type="checkbox" id="setting-use-default-instructions" class="settings-toggle-checkbox" ${useDefaultInstructions ? 'checked' : ''} />
                            <label for="setting-use-default-instructions" class="settings-toggle-label"></label>
                        </div>
                    </div>
                </div>
                <div class="settings-global-context">
                    <label class="settings-param-label" for="setting-custom-instructions">${t('Personal instructions')}</label>
                    <textarea id="setting-custom-instructions" class="settings-textarea" rows="5"
                        placeholder="${t('e.g. Always answer in French. I\'m a Rust developer — prefer concise, technical answers.')}"
                        ${useDefaultInstructions ? 'disabled' : ''}>${this.escapeHtml(customInstructions)}</textarea>
                    <p class="settings-hint">${t('Added to every prompt while default instructions are off. Keep it short — it is part of each request.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('Recent models')}</h2>
                    <button class="settings-link-btn" id="settings-show-all-models">${t('Show all models')}</button>
                </div>
                ${this.renderModelGrid(recent, false)}
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Inference')}</h2>
                <p class="settings-section-desc">${t('Global generation profile. Priority: model configuration &gt; profile &gt; defaults.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-default-context">${t('Default context')}</label>
                            ${this.infoIcon(t('Requested context for models on Auto. The far-left Auto position lets the fit engine pick the largest window that fits your GPU and RAM per model — it accounts for vision and MTP automatically. Pinned values are still clamped to what actually fits.'))}
                        </span>
                        <span class="settings-param-value" id="setting-default-context-value">${this.formatContextSize(this.userSettings?.default_context_size)}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-default-context-slider"
                        min="0" max="${this.contextLadder().length}" step="1"
                        value="${this.contextSliderIndex()}" />
                    <p class="settings-hint">${t('Models pinned to a custom context keep their own value; Auto models always follow the fit engine.')}</p>
                </div>
                <div class="settings-profile-grid">
                    ${this.inferenceProfiles.map(p => this.renderProfileCard(p)).join('')}
                </div>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-paste-threshold">${t('Paste threshold')}</label>
                            ${this.infoIcon(t('Pasted plain text longer than this many characters is stored as a Paste Vault document (data/pastes) instead of being sent inline. Documents expire after 30 days.'))}
                        </span>
                        <span class="settings-param-value" id="setting-paste-threshold-value">${this.formatPasteThreshold(this.userSettings?.paste_threshold)}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-paste-threshold"
                        min="500" max="8000" step="100"
                        value="${this.clampPasteThreshold(this.userSettings?.paste_threshold)}" />
                    <p class="settings-hint">${t('Documents are kept for 30 days, then moved to the recoverable trash.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Inference engine')}</h2>
                <p class="settings-section-desc">${t('When llama.cpp runs and how long it stays loaded in memory.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-llama-autostart">${t('Start llama.cpp at launch')}</label>
                            ${this.infoIcon(t('Load the model as soon as Auralyne opens instead of waiting for your first message. Uses RAM/VRAM while the app is running, even when idle.'))}
                        </span>
                        <div class="settings-toggle">
                            <input type="checkbox" id="setting-llama-autostart" class="settings-toggle-checkbox" ${llamaAutostart ? 'checked' : ''} />
                            <label for="setting-llama-autostart" class="settings-toggle-label"></label>
                        </div>
                    </div>
                </div>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-llama-idle">${t('Unload after inactivity')}</label>
                            ${this.infoIcon(t('Stop llama-server after this many minutes without a message to free memory. Your next message cold-starts the model again automatically.'))}
                        </span>
                        <span class="settings-param-value" id="setting-llama-idle-value">${idleMinutes} min</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-llama-idle"
                        min="1" max="120" step="1" value="${idleMinutes}" />
                    <p class="settings-hint">${t('1–120 minutes. The watchdog checks every 30 seconds and never unloads mid-generation.')}</p>
                </div>
            </div>

            ${this.renderProvidersSection()}

            ${this.renderRuntimeSection()}

            <div class="settings-section" id="gpu-manager-section">
                <div class="settings-section-head">
                    <h2 class="settings-section-title">${t('GPU Manager')}</h2>
                    ${this.gpuLoading ? `<span class="settings-badge settings-badge-muted">${t('detecting…')}</span>` : ''}
                </div>
                <p class="settings-section-desc">${t('Detected accelerators, live VRAM usage and per-model hardware placement.')}</p>
                ${this.renderGpuSection()}
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Chats')}</h2>
                <p class="settings-section-desc">${t('Retention and cleanup of your conversations.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-chat-retention">${t('Auto-delete chats')}</label>
                            ${this.infoIcon(t('Chats with no activity for this many days are permanently deleted, along with their messages. The check runs at every launch and whenever you change this value. Range: 10–365 days.'))}
                        </span>
                        <span class="settings-param-value" id="setting-chat-retention-value">${this.clampChatRetention(this.userSettings?.chat_retention_days)} ${t('days')}</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-chat-retention"
                        min="10" max="365" step="1"
                        value="${this.clampChatRetention(this.userSettings?.chat_retention_days)}" />
                    <p class="settings-hint">${t('Based on the last activity in each chat. The chat currently open is never deleted.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Images')}</h2>
                <p class="settings-section-desc">${t('Vision model image size limit.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-max-image-dimension">${t('Max image dimension')}</label>
                            ${this.infoIcon(t('Maximum width/height for attached images (pixels). Larger images are rejected. Typical: 1536 (SDXL/CLIP standard). Lower = faster, Higher = more detail.'))}
                        </span>
                        <span class="settings-param-value" id="setting-max-image-dimension-value">${this.userSettings?.max_image_dimension || 1536} px</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-max-image-dimension"
                        min="512" max="4096" step="128"
                        value="${this.userSettings?.max_image_dimension || 1536}" />
                    <p class="settings-hint">${t('Images exceeding this dimension in width or height are rejected.')}</p>
                </div>
            </div>

            <div class="settings-section" id="auralyne-flow-section">
                <h2 class="settings-section-title">Auralyne Flow</h2>
                <p class="settings-section-desc" id="auralyne-flow-desc">${t('Desktop agent session tuning. Applies to the next Auralyne Flow session.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-ff-screenshot-every">${t('Screenshot every')}</label>
                            ${this.infoIcon(t('Auralyne Flow sends a fresh screenshot to the model after this many actions, so it can check its work and correct itself. 1 = after every action (sharpest, most bandwidth), 10 = sparsest.'))}
                        </span>
                        <span class="settings-param-value" id="setting-ff-screenshot-every-value">3</span>
                    </div>
                    <input type="range" class="settings-range" id="setting-ff-screenshot-every"
                        min="1" max="10" step="1" value="3" />
                    <p class="settings-hint" id="setting-ff-screenshot-every-hint">${t('actions')}</p>
                </div>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-ff-quality">${t('Screenshot quality')}</label>
                            ${this.infoIcon(t('Compression of the screenshots sent to the model. Low = smaller/faster frames, High = sharper images the model sees better.'))}
                        </span>
                        <span class="settings-param-value" id="setting-ff-quality-value">${t('Medium')}</span>
                    </div>
                    <select id="setting-ff-quality" class="settings-text-input">
                        <option value="low">${t('Low')}</option>
                        <option value="medium" selected>${t('Medium')}</option>
                        <option value="high">${t('High')}</option>
                    </select>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Storage')}</h2>
                <p class="settings-section-desc">${t('Where model files live on disk. Applies to downloads, imports and detection.')}</p>
                <div class="settings-global-context">
                    <div class="settings-param-head">
                        <span class="settings-param-name">
                            <label class="settings-param-label" for="setting-models-dir">${t('Models folder')}</label>
                            ${this.infoIcon(t('All GGUF files — downloaded, imported or detected — are stored in this folder. Choose a drive with enough free space (models are tens of GB).'))}
                        </span>
                        <span class="settings-param-actions">
                            <button type="button" class="settings-btn settings-btn-secondary" id="setting-models-dir-change">${t('Change…')}</button>
                            <button type="button" class="settings-btn settings-btn-ghost" id="setting-models-dir-reset">${t('Reset')}</button>
                        </span>
                    </div>
                    <input type="text" class="settings-text-input" id="setting-models-dir" readonly
                        value="${this.escapeHtml(this.modelsDir || '')}" />
                    <p class="settings-hint" id="setting-models-dir-hint">${this.escapeHtml(this.modelsDir || '…')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Command permissions')}</h2>
                <p class="settings-section-desc">${t('Categories the assistant is allowed to run without asking. Grants are per command type (npm, git, python…) and scoped to a chat, a workspace or the whole app.')}</p>
                <div id="permissions-list" class="permissions-list">
                    <p class="settings-hint">${t('Loading…')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Application')}</h2>
                <p class="settings-section-desc">${t('First-run setup and app-level actions.')}</p>
                <div class="settings-global-context">
                    <button type="button" id="settings-rerun-onboarding" class="settings-btn settings-btn-secondary">
                        ${t('Re-run first-time setup')}
                    </button>
                    <p class="settings-hint">${t('Restarts the installation wizard (runtime check, model download). Your chats, settings and installed models are kept.')}</p>
                </div>
            </div>

            <div class="settings-section">
                <h2 class="settings-section-title">${t('Privacy')}</h2>
                <p class="settings-section-desc">${t('Anonymous usage telemetry is optional. Only the categories you enable are ever sent, and only in aggregated form.')}</p>
                <div class="settings-global-context">
                    <div id="telemetry-consent-list" class="telemetry-consent-cats telemetry-settings-cats">
                        <p class="settings-hint">${t('Loading…')}</p>
                    </div>
                    <div class="settings-param-actions" style="margin-top:10px">
                        <button type="button" class="settings-btn settings-btn-secondary" id="telemetry-save">${t('Save choices')}</button>
                        <button type="button" class="settings-btn settings-btn-ghost" id="telemetry-withdraw">${t('Withdraw all consent')}</button>
                    </div>
                    <p class="settings-hint" id="telemetry-status"></p>
                    <p class="settings-hint">${t('Everything is anonymized before it leaves your machine: only coarse buckets and allowlisted values are sent — never conversations, prompts, files, paths, names or identifiers. Data is aggregated on Cloudflare and only published once at least 5 contributions exist per value.')}</p>
                    <button type="button" class="telemetry-consent-link" id="telemetry-policy" style="margin-top:6px">${t('Read the full telemetry policy')}</button>
                </div>
            </div>

            <div class="settings-section settings-danger-section">
                <h2 class="settings-section-title settings-danger-title">${t('Danger zone')}</h2>
                <p class="settings-section-desc">${t('Irreversible actions — every button asks for confirmation and cannot be undone.')}</p>
                <div class="settings-danger-list">
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Reset the entire app')}</span>
                            ${this.infoIcon(t('Factory reset: wipes every chat, model, setting, MCP connection and workspace, then restarts the app like a fresh install. The llama.cpp runtime is kept.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-reset">${t('Reset app')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all chats')}</span>
                            ${this.infoIcon(t('Permanently deletes every conversation and its messages. Workspaces are kept but become empty.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-chats">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all models')}</span>
                            ${this.infoIcon(t('Permanently deletes every downloaded model file (several GB). They can be re-downloaded from the marketplace later.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-models">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all MCP connections')}</span>
                            ${this.infoIcon(t('Removes every configured MCP server (Outlook, Drive, Discord…). Their tools disappear from chats immediately.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-mcp">${t('Delete all')}</button>
                    </div>
                    <div class="settings-danger-row">
                        <div class="settings-danger-info">
                            <span class="settings-param-label">${t('Delete all workspaces')}</span>
                            ${this.infoIcon(t('Permanently deletes every workspace and its files/instructions. Chats inside them are removed too.'))}
                        </div>
                        <button type="button" class="settings-btn settings-btn-danger" id="settings-danger-workspaces">${t('Delete all')}</button>
                    </div>
                </div>
            </div>
        `;
    }

}
