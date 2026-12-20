// SettingsPanel — Small formatting helpers and toast.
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

export class SettingsUtilsMethods {
    modelFamily(filename) {
        const n = String(filename).toLowerCase();
        const families = ['gpt-oss', 'qwen', 'gemma', 'gpt', 'llama', 'mistral', 'mixtral',
            'phi', 'command', 'aya', 'smollm', 'deepseek', 'yi', 'falcon', 'starcoder',
            'codegemma', 'granite', 'olmo', 'nemotron'];
        const hit = families.find(f => n.includes(f));
        return hit ? hit.split('-').map(w => w.charAt(0).toUpperCase() + w.slice(1)).join('-') : '';
    }

    displayModelName(filename) {
        return formatModelDisplayName(filename);
    }

    relativeTime(iso) {
        const then = new Date(iso).getTime();
        if (isNaN(then)) return iso;
        const diff = Date.now() - then;
        const min = Math.floor(diff / 60000);
        if (min < 1) return 'just now';
        if (min < 60) return `${min} min ago`;
        const h = Math.floor(min / 60);
        if (h < 24) return `${h} h ago`;
        const d = Math.floor(h / 24);
        if (d < 30) return `${d} d ago`;
        return new Date(iso).toLocaleDateString();
    }

    escapeHtml(str) {
        return String(str)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }

    showToast(message, isError = false) {
        // Toast inside config view if present, else transient floating toast
        let toast = document.getElementById('settings-toast');
        if (!toast) {
            const page = document.getElementById('settings-page-content');
            if (!page) return;
            page.insertAdjacentHTML('beforeend', '<div class="settings-toast" id="settings-toast"></div>');
            toast = document.getElementById('settings-toast');
        }
        toast.textContent = message;
        toast.className = `settings-toast ${isError ? 'error' : 'visible'}`;
        clearTimeout(this._toastTimer);
        this._toastTimer = setTimeout(() => {
            toast.className = 'settings-toast';
        }, 3500);
    }
}
