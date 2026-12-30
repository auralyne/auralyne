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
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

export class MpImportMethods {
    async browseGguf() {
        try {
            const res = await window.__TAURI__.dialog.open({
                filters: [{ name: 'GGUF', extensions: ['gguf'] }],
                multiple: true, directory: false,
            });
            const paths = Array.isArray(res) ? res : (res ? [res] : []);
            if (paths.length) this.probeGgufSelection(paths);
        } catch (e) { console.error('gguf browse:', e); }
    }

    /// Multi-file (Ollama-style) selection: probe every picked GGUF, use the
    /// first real model as main and hand the rest to the backend as
    /// `extraFiles` — shards, draft heads and mmproj projectors are sorted
    /// out server-side.
    async probeGgufSelection(paths) {
        this.importState = { status: 'probing', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '', extraFiles: [] };
        if (this.isOpen) this.render();
        const pairs = await Promise.all(paths.map(async (p) => {
            try {
                return { path: p, info: await marketplaceService.ggufProbe(p) };
            } catch (e) {
                return { path: p, info: { ok: false, error: e?.message || String(e), file_name: p } };
            }
        }));
        const okPairs = pairs.filter(x => x.info && x.info.ok);
        // Prefer a real model over a lone mmproj/draft when several files
        // were picked; fall back to whatever probed cleanly.
        const main = okPairs.find(x => !x.info.is_mmproj && !x.info.is_draft) || okPairs[0];
        // Known-malicious GGUFs (poisoned chat template / hidden RAT —
        // Malspark/gguf-radar indicators) are refused at the door.
        if (main && main.info.safety_level === 'malicious') {
            this.importState = {
                status: 'idle', path: '', info: null, importing: false, customName: '', progress: null,
                error: main.info.safety_warning || t('This GGUF file is malicious and cannot be imported.'),
                targetModel: '', draftFile: '', mmprojFile: '', extraFiles: [],
            };
        } else if (!main) {
            const firstErr = pairs.find(x => x.info && !x.info.ok)?.info?.error;
            this.importState = { status: 'idle', path: '', info: null, error: firstErr || t('Invalid GGUF file'), importing: false, customName: '', draftFile: '', mmprojFile: '', extraFiles: [] };
        } else {
            const extras = pairs.filter(x => x !== main).map(x => x.path);
            const stem = (main.info.name || main.info.file_name || 'model').replace(/\.gguf$/i, '');
            this.importState = {
                status: 'ready', path: main.path, info: main.info, error: null,
                importing: false, customName: stem, progress: null, targetModel: '',
                draftFile: '', mmprojFile: '', extraFiles: extras,
            };
        }
        if (this.isOpen) this.render();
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
                res = await marketplaceService.ggufImport(st.path, customName, st.draftFile || null, st.mmprojFile || null, st.extraFiles?.length ? st.extraFiles : null);
            }
            this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '', extraFiles: [] };
            await this.loadInstalledModels();
            if (this.isOpen) {
                // Brief confirmation then back to home.
                this.render();
                setTimeout(() => { this.libraryPage = 'home'; this.render(); }, 400);
            }
            console.log('GGUF imported:', res.file_name);
            // Post-import supply-chain warnings (suspicious template
            // findings that were allowed through).
            for (const w of res?.warnings || []) {
                notifications.warning({ title: t('Model safety warning'), description: w });
            }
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
        this.importState = { status: 'idle', path: '', info: null, error: null, importing: false, customName: '', progress: null, targetModel: '', draftFile: '', mmprojFile: '', extraFiles: [] };
        this.render();
    }

    // Deep-link used by the sidebar "Skills"/extensions entries: open the
    // marketplace straight on the extensions browse view.
}
