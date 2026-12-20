// SettingsPanel — Permissions section loader.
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

export class SettingsPermsMethods {
    async loadPermissionsSection() {
        const container = document.getElementById('permissions-list');
        if (!container) return;
        try {
            const grants = await tauriClient.listCommandPermissions();
            if (!grants || grants.length === 0) {
                container.innerHTML = `<p class="settings-hint">${t('No permissions granted yet. Approvals you grant with "always allow" will appear here.')}</p>`;
                return;
            }
            const scopeLabel = (g) => g.scope === 'global' ? t('App') : g.scope === 'workspace' ? `${t('Workspace')} #${g.workspace_id}` : `${t('Chat')} #${g.conv_id}`;
            container.innerHTML = grants.map(g => `
                <div class="permission-grant" data-id="${g.id}">
                    <div class="permission-grant-info">
                        <span class="permission-grant-category">${this.escapeHtml(g.category)}</span>
                        <span class="permission-grant-scope">${this.escapeHtml(scopeLabel(g))}</span>
                        <span class="permission-grant-date">${this.escapeHtml((g.created_at || '').slice(0, 10))}</span>
                    </div>
                    <button type="button" class="permission-grant-revoke" data-id="${g.id}">${t('Revoke')}</button>
                </div>
            `).join('');
            container.querySelectorAll('.permission-grant-revoke').forEach(btn => {
                btn.addEventListener('click', async () => {
                    btn.disabled = true;
                    try {
                        await tauriClient.revokeCommandPermission(Number(btn.dataset.id));
                        this.showToast(t('Permission revoked'));
                        this.loadPermissionsSection();
                    } catch (e) {
                        btn.disabled = false;
                        this.showToast(t('Failed to revoke permission'));
                    }
                });
            });
        } catch (e) {
            container.innerHTML = `<p class="settings-hint">${t('Could not load permissions.')}</p>`;
        }
    }

}
