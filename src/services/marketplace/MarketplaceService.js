// MarketplaceService — frontend facade over the Rust marketplace commands.
// All business logic (compatibility, scoring, quantization) lives in Rust;
// this service only transports data and provides presentation helpers.

import tauriClient from '../../backend/TauriClient.js';
import { t, getLang } from '../../i18n/index.js';

const NAV_VIEWS = [
    { id: 'discover', label: 'Discover', icon: '✦' },
    { id: 'downloads', label: 'Downloads', icon: '⇩' },
    { id: 'favorites', label: 'Favorites', icon: '★' },
];

export const COMPAT_LABELS = {
    excellent: { label: 'Excellent', cls: 'mp-compat-excellent' },
    compatible: { label: 'Compatible', cls: 'mp-compat-compatible' },
    limited: { label: 'Limited', cls: 'mp-compat-limited' },
    discouraged: { label: 'Discouraged', cls: 'mp-compat-discouraged' },
    incompatible: { label: 'Incompatible', cls: 'mp-compat-incompatible' },
    unknown: { label: 'Unknown', cls: 'mp-compat-unknown' },
};

export const SOURCE_LABELS = {
    catalog: 'Official',
    huggingface: 'Hugging Face',
    local: 'Local',
};

// Locale-aware compact number formatting: "1,2 Mo" (fr) vs "1.2M" (en).
function fmtNum(n, digits = 1) {
    try {
        return new Intl.NumberFormat(getLang() || 'en', {
            notation: 'compact', maximumFractionDigits: digits,
        }).format(n);
    } catch (e) {
        return String(n);
    }
}

export function formatBytes(bytes) {
    if (bytes == null || isNaN(bytes)) return '—';
    if (bytes >= 1e12) return fmtNum(bytes / 1e12) + ' ' + t('TB');
    if (bytes >= 1e9) return fmtNum(bytes / 1e9) + ' ' + t('GB');
    if (bytes >= 1e6) return fmtNum(bytes / 1e6, 0) + ' ' + t('MB');
    if (bytes >= 1e3) return fmtNum(bytes / 1e3, 0) + ' ' + t('KB');
    return bytes + ' ' + t('B');
}

export function formatSpeed(bps) {
    if (!bps) return '—';
    if (bps >= 1e6) return fmtNum(bps / 1e6) + ' ' + t('MB/s');
    if (bps >= 1e3) return fmtNum(bps / 1e3, 0) + ' ' + t('KB/s');
    return bps.toFixed(0) + ' ' + t('B/s');
}

export function formatEta(seconds) {
    if (seconds == null) return '—';
    if (seconds < 60) return Math.round(seconds) + ' ' + t('s');
    if (seconds < 3600) return Math.floor(seconds / 60) + ' ' + t('min') + ' ' + Math.round(seconds % 60) + ' ' + t('s');
    return Math.floor(seconds / 3600) + ' ' + t('h') + ' ' + Math.floor((seconds % 3600) / 60) + ' ' + t('min');
}

export function compatBadge(level) {
    const c = COMPAT_LABELS[level] || COMPAT_LABELS.unknown;
    return `<span class="mp-compat-badge ${c.cls}">${t(c.label)}</span>`;
}

export function bestCompat(model) {
    if (!model?.quantizations?.length) return null;
    const order = { excellent: 5, compatible: 4, limited: 3, discouraged: 2, incompatible: 1, unknown: 0 };
    return model.quantizations
        .map(q => ({ q, c: q.compatibility }))
        .filter(x => x.c)
        .sort((a, b) => (order[b.c.level] || 0) - (order[a.c.level] || 0))[0] || null;
}

export function modelCategories(model) {
    return (model.categories || []).slice(0, 3);
}

class MarketplaceService {
    navViews = NAV_VIEWS;

    // ---- catalog ----
    hardware() { return tauriClient.mpHardware(); }
    catalogStatus() { return tauriClient.mpCatalogStatus(); }
    syncCatalog() { return tauriClient.mpSyncCatalog(); }
    listCatalog() { return tauriClient.mpListCatalog(); }
    discover() { return tauriClient.mpDiscover(); }
    categories() { return tauriClient.mpCategories(); }

    // Catalog media (model logos/covers): repo-relative paths are
    // resolved to data: URLs by the backend and cached in memory;
    // absolute https URLs pass through untouched.
    _mediaCache = new Map();
    async mediaUrl(reference) {
        if (!reference) return null;
        if (reference.startsWith('http://') || reference.startsWith('https://')) return reference;
        if (this._mediaCache.has(reference)) return this._mediaCache.get(reference);
        try {
            const url = await tauriClient.mpMedia(reference);
            this._mediaCache.set(reference, url);
            return url;
        } catch {
            this._mediaCache.set(reference, null);
            return null;
        }
    }
    categoryModels(category) { return tauriClient.mpCategoryModels(category); }
    modelDetail(modelId) { return tauriClient.mpModelDetail(modelId); }

    // ---- hugging face ----
    hfSearch(query, filters, sort, limit) { return tauriClient.mpHfSearch(query, filters, sort, limit); }
    hfRepo(repoId) { return tauriClient.mpHfRepo(repoId); }

    // ---- favorites ----
    favoritesList() { return tauriClient.mpFavoritesList(); }
    favoriteAdd(fav) { return tauriClient.mpFavoriteAdd(fav); }
    favoriteRemove(id) { return tauriClient.mpFavoriteRemove(id); }

    // ---- downloads ----
    downloadModel(req) { return tauriClient.mpDownloadModel(req); }
    downloadsList() { return tauriClient.mpDownloadsList(); }
    downloadCancel(id) { return tauriClient.mpDownloadCancel(id); }
    downloadSetPaused(id, paused) { return tauriClient.mpDownloadSetPaused(id, paused); }

    // ---- hf token ----
    hfTokenSet(token) { return tauriClient.mpHfTokenSet(token); }
    hfTokenStatus() { return tauriClient.mpHfTokenStatus(); }

    // ---- local GGUF import ----
    ggufProbe(path) { return tauriClient.mpGgufProbe(path); }
    ggufImport(path, customName, draftPath, mmprojPath, extraFiles) { return tauriClient.mpGgufImport(path, customName, draftPath, mmprojPath, extraFiles); }
    mmprojImport(path, model) { return tauriClient.mpMmprojImport(path, model); }
    modelLicense(modelName, repoId) { return tauriClient.mpModelLicense(modelName, repoId); }
    modelMetrics(modelName) { return tauriClient.mpModelMetrics(modelName); }

    // ---- helpers ----
    isFavorite(favorites, model) {
        if (!favorites) return false;
        return favorites.some(f => f.id === model.id);
    }

    favoriteEntry(model, quant) {
        const source = model.source === 'huggingface' ? 'huggingface' : 'catalog';
        return { id: model.id, name: model.name, source, quant: quant || null };
    }

    async toggleFavorite(favorites, model, quant) {
        const exists = this.isFavorite(favorites, model);
        if (exists) {
            await tauriClient.mpFavoriteRemove(model.id);
            return favorites.filter(f => f.id !== model.id);
        }
        await tauriClient.mpFavoriteAdd(this.favoriteEntry(model, quant));
        return [this.favoriteEntry(model, quant), ...favorites];
    }
}

export const marketplaceService = new MarketplaceService();
export default marketplaceService;
