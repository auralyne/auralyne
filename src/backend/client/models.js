// TauriClient — models, BYOK providers, downloads.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const modelsApi = {
// Models
async discoverModels() {
    return await this.__TAURI__.invoke('discover_models');
},

async getModelCapabilities() {
    return await this.__TAURI__.invoke('get_model_capabilities');
},

async getModelVisionCapability() {
    return await this.__TAURI__.invoke('get_model_vision_capability');
},

async getHardwareReport() {
    return await this.__TAURI__.invoke('get_hardware_report');
},

async selectModel(modelId, provider) {
    return await this.__TAURI__.invoke('select_model', { modelName: modelId, provider });
},

async switchModel(modelName, autoFit) {
    return await this.__TAURI__.invoke('switch_model', { modelName, autoFit: autoFit ?? null });
},

async checkModelFit(modelName) {
    return await this.__TAURI__.invoke('check_model_fit', { modelName });
},

async getCurrentModel() {
    return await this.__TAURI__.invoke('get_current_model');
},

async getCurrentInfo() {
    return await this.__TAURI__.invoke('get_current_info');
},

async checkLlamaHealth() {
    return await this.__TAURI__.invoke('check_llama_health');
},

// BYOK providers (cloud API engines)
async listProviderPresets() {
    return await this.__TAURI__.invoke('list_provider_presets');
},

async listApiProviders() {
    return await this.__TAURI__.invoke('list_api_providers');
},

async addApiProvider({ name, presetSlug, protocol, baseUrl, apiKey }) {
    return await this.__TAURI__.invoke('add_api_provider', {
        name: name ?? '',
        presetSlug: presetSlug ?? null,
        protocol: protocol ?? null,
        baseUrl: baseUrl ?? null,
        apiKey: apiKey ?? null,
    });
},

async updateApiProvider(id, { name, baseUrl, apiKey } = {}) {
    return await this.__TAURI__.invoke('update_api_provider', {
        id,
        name: name ?? null,
        baseUrl: baseUrl ?? null,
        apiKey: apiKey ?? null,
    });
},

async setApiProviderEnabled(id, enabled) {
    return await this.__TAURI__.invoke('set_api_provider_enabled', { id, enabled });
},

async deleteApiProvider(id) {
    return await this.__TAURI__.invoke('delete_api_provider', { id });
},

async testApiProvider(id) {
    return await this.__TAURI__.invoke('test_api_provider', { id });
},

async refreshProviderModels(id) {
    return await this.__TAURI__.invoke('refresh_provider_models', { id });
},

async listApiModels(providerId) {
    return await this.__TAURI__.invoke('list_api_models', { providerId: providerId ?? null });
},

async getEngineStatus() {
    return await this.__TAURI__.invoke('get_engine_status');
},

async checkEngineHealth() {
    return await this.__TAURI__.invoke('check_engine_health');
},

async selectApiModel(providerId, modelId) {
    return await this.__TAURI__.invoke('select_api_model', { providerId, modelId });
},

async selectLocalModel(modelName, autoFit) {
    return await this.__TAURI__.invoke('select_local_model', { modelName, autoFit: autoFit ?? null });
},

async downloadModel(modelId) {
    console.log('[TauriClient] Calling downloadModel for:', modelId);
    return await this.__TAURI__.invoke('download_model', { modelId });
},

async deleteModel(modelId) {
    console.log('[TauriClient] Calling deleteModel for:', modelId);
    return await this.__TAURI__.invoke('delete_model', { modelId });
},

async renameModel(oldName, newName) {
    console.log('[TauriClient] Calling renameModel:', oldName, '->', newName);
    return await this.__TAURI__.invoke('rename_model', { oldName, newName });
},

async deleteAllModels() {
    console.log('[TauriClient] Calling deleteAllModels');
    return await this.__TAURI__.invoke('delete_all_models');
},

async factoryReset() {
    console.log('[TauriClient] Calling factoryReset');
    return await this.__TAURI__.invoke('factory_reset');
},

async cancelGeneration(conversationId) {
    console.log('[TauriClient] Calling cancelGeneration', conversationId);
    return await this.__TAURI__.invoke('cancel_generation', { conversationId });
},

async cancelModelDownload(modelId) {
    console.log('[TauriClient] Calling cancelModelDownload for:', modelId);
    return await this.__TAURI__.invoke('cancel_model_download', { modelId });
},

async getModelDownloadStatus(modelId) {
    console.log('[TauriClient] Calling getModelDownloadStatus for:', modelId);
    return await this.__TAURI__.invoke('get_model_download_status', { modelId });
},

async getMarketplaceCatalog() {
    console.log('[TauriClient] Calling getMarketplaceCatalog');
    return await this.__TAURI__.invoke('get_marketplace_catalog');
},

async getFileSize(filePath) {
    console.log('[TauriClient] Calling getFileSize for:', filePath);
    return await this.__TAURI__.invoke('get_file_size', { filePath });
}
};
