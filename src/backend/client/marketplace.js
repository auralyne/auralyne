// TauriClient — marketplace, plugins, release/update registry.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const marketplaceApi = {
// ---- Marketplace ----
async mpHardware() {
    return await this.__TAURI__.invoke('mp_hardware');
},

async mpCatalogStatus() {
    return await this.__TAURI__.invoke('mp_catalog_status');
},

async mpSyncCatalog() {
    return await this.__TAURI__.invoke('mp_sync_catalog');
},

async mpListCatalog() {
    return await this.__TAURI__.invoke('mp_list_catalog');
},

async mpDiscover() {
    return await this.__TAURI__.invoke('mp_discover');
},

async mpCategories() {
    return await this.__TAURI__.invoke('mp_categories');
},

async mpMedia(reference) {
    return await this.__TAURI__.invoke('mp_media', { reference });
},

async mpCategoryModels(category) {
    return await this.__TAURI__.invoke('mp_category_models', { category });
},

async mpModelDetail(modelId) {
    return await this.__TAURI__.invoke('mp_model_detail', { modelId });
},

async mpHfSearch(query, filters = null, sort = null, limit = null) {
    return await this.__TAURI__.invoke('mp_hf_search', { query, filters, sort, limit });
},

async mpHfRepo(repoId) {
    return await this.__TAURI__.invoke('mp_hf_repo', { repoId });
},

async mpFavoritesList() {
    return await this.__TAURI__.invoke('mp_favorites_list');
},

async mpFavoriteAdd(favorite) {
    return await this.__TAURI__.invoke('mp_favorite_add', { favorite });
},

async mpFavoriteRemove(id) {
    return await this.__TAURI__.invoke('mp_favorite_remove', { id });
},

async mpDownloadModel(request) {
    return await this.__TAURI__.invoke('mp_download_model', { req: request });
},

async mpDownloadsList() {
    return await this.__TAURI__.invoke('mp_downloads_list');
},

async mpDownloadCancel(downloadId) {
    return await this.__TAURI__.invoke('mp_download_cancel', { downloadId });
},

async mpDownloadSetPaused(downloadId, paused) {
    return await this.__TAURI__.invoke('mp_download_set_paused', { downloadId, paused });
},

async mpHfTokenSet(token) {
    return await this.__TAURI__.invoke('mp_hf_token_set', { token });
},

async mpHfTokenStatus() {
    return await this.__TAURI__.invoke('mp_hf_token_status');
},

async mpGgufProbe(path) {
    return await this.__TAURI__.invoke('mp_gguf_probe', { path });
},

async mpGgufImport(path, customName = null, draftPath = null, mmprojPath = null, extraFiles = null) {
    return await this.__TAURI__.invoke('mp_gguf_import', { path, customName, draftPath, mmprojPath, extraFiles });
},

async mpMmprojImport(path, model) {
    return await this.__TAURI__.invoke('mp_mmproj_import', { path, model });
},

async mpModelLicense(modelName, repoId) {
    return await this.__TAURI__.invoke('mp_model_license', { modelName, repoId });
},

async mpModelMetrics(modelName) {
    return await this.__TAURI__.invoke('mp_model_metrics', { modelName });
},


// ---- Release & Update Manager registry ----
async updatesComponentsList(kind) {
    return await this.__TAURI__.invoke('updates_components_list', { kind: kind || null });
},

async updatesHistory(limit) {
    return await this.__TAURI__.invoke('updates_history', { limit: limit || null });
},

// ----- Plugins (marketplace: tools / packs / catalog) -----

async pluginsToolsList() {
    return await this.__TAURI__.invoke('plugins_tools_list');
},

async pluginsToolSetEnabled(id, enabled) {
    return await this.__TAURI__.invoke('plugins_tool_set_enabled', { id, enabled });
},

async pluginsToolDelete(id) {
    return await this.__TAURI__.invoke('plugins_tool_delete', { id });
},

async pluginsToolPreview(path) {
    return await this.__TAURI__.invoke('plugins_tool_preview', { path });
},

async pluginsToolInstall(token, overwrite) {
    return await this.__TAURI__.invoke('plugins_tool_install', { token, overwrite });
},

async pluginsToolDiscard(token) {
    return await this.__TAURI__.invoke('plugins_tool_discard', { token });
},

async pluginsPackList() {
    return await this.__TAURI__.invoke('plugins_pack_list');
},

async pluginsPackPreview(path) {
    return await this.__TAURI__.invoke('plugins_pack_preview', { path });
},

async pluginsPackInstall(token, overwrite) {
    return await this.__TAURI__.invoke('plugins_pack_install', { token, overwrite });
},

async pluginsPackDelete(id) {
    return await this.__TAURI__.invoke('plugins_pack_delete', { id });
},

async pluginsCatalogList() {
    return await this.__TAURI__.invoke('plugins_catalog_list');
},

async pluginsCatalogInstall(id) {
    return await this.__TAURI__.invoke('plugins_catalog_install', { id });
},

async pluginsPickFiles() {
    return await this.__TAURI__.invoke('plugins_pick_files');
},

async pluginsPickFolder() {
    return await this.__TAURI__.invoke('plugins_pick_folder');
}
};
