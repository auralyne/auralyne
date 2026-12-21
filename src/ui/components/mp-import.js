// MarketplacePanel — GGUF import flow.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
import { modelService } from '../../services/model/ModelService.js';
import tauriClient from '../../backend/TauriClient.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import {
    marketplaceService, formatBytes, formatSpeed, formatEta,
    compatBadge, bestCompat, modelCategories, SOURCE_LABELS,
} from '../../services/marketplace/MarketplaceService.js';
import {
    topRecommended as computeTopRecommended,
    recommendedPool as computeRecommendedPool,
    baseModelKey as computeBaseModelKey,
} from '../../services/marketplace/recommendations.js';
import { notifications } from './notifications/index.js';
import { t, getLang } from '../../i18n/index.js';
import { describeError } from '../../utils/errors.js';
import logoGithub from '../../assets/marketplace/icons/github.svg';
import logoArduino from '../../assets/marketplace/icons/arduino.svg';
import logoSqlite from '../../assets/marketplace/icons/sqlite.svg';
import logoGdrive from '../../assets/marketplace/icons/gdrive.svg';
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoCalendar from '../../assets/marketplace/icons/calendar.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoGmail from '../../assets/marketplace/icons/gmail.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

export class MpImportMethods {
    async probeGguf(path) {
        if (!path) return;
        this.importState = { status: 'probing', path, info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '' };
        if (this.isOpen) this.render();
        try {
            const info = await marketplaceService.ggufProbe(path);
            if (info.ok) {
                const stem = (info.name || info.file_name || 'model').replace(/\.gguf$/i, '');
                this.importState = { status: 'ready', path, info, error: null, importing: false, customName: stem, progress: null, targetModel: '' };
            } else {
                this.importState = { status: 'idle', path: '', info: null, error: info.error || t('Invalid GGUF file'), importing: false, customName: '', draftFile: '', mmprojFile: '' };
            }
        } catch (e) {
            this.importState = { status: 'idle', path: '', info: null, error: e?.message || String(e), importing: false, customName: '', draftFile: '', mmprojFile: '' };
        }
        if (this.isOpen) this.render();
    }

    async browseGguf() {
        try {
            const path = await window.__TAURI__.dialog.open({
                filters: [{ name: 'GGUF', extensions: ['gguf'] }],
                multiple: false, directory: false,
            });
            if (path) this.probeGguf(path);
        } catch (e) { console.error('gguf browse:', e); }
    }

    async confirmImport() {
        const st = this.importState;
        if (!st.info || st.importing) return;
        st.importing = true; st.error = null; st.progress = null;
        this.render();
        try {
            let res;
            if (st.info.is_mmproj) {
                const target = st.targetModel;
                if (!target) throw new Error(t('Choose the target model for this mmproj.'));
                res = await marketplaceService.mmprojImport(st.path, target);
            } else {
                const nameInput = document.getElementById('mp-import-name');
                const customName = nameInput?.value?.trim() || null;
                res = await marketplaceService.ggufImport(st.path, customName, st.draftFile || null, st.mmprojFile || null);
            }
            this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '' };
            await this.loadInstalledModels();
            if (this.isOpen) {
                // Brief confirmation then back to home.
                this.render();
                setTimeout(() => { this.libraryPage = 'home'; this.render(); }, 400);
            }
            console.log('GGUF imported:', res.file_name);
        } catch (e) {
            st.importing = false;
            st.error = e?.message || String(e);
            if (this.isOpen) this.render();
        }
    }

    async pickCompanion(kind) {
        try {
            const path = await window.__TAURI__.dialog.open({
                filters: [{ name: 'GGUF', extensions: ['gguf'] }],
                multiple: false, directory: false,
            });
            if (path) { this.importState[kind] = path; if (this.isOpen) this.render(); }
        } catch (e) { console.error('companion browse:', e); }
    }

    cancelImport() {
        this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '' };
        this.render();
    }

    // Deep-link used by the sidebar "Skills"/extensions entries: open the
    // marketplace straight on the extensions browse view.
}
