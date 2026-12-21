// TauriClient — settings and token management.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const settingsApi = {
// Token management
async storeToken(token) {
    return await this.__TAURI__.invoke('store_token', { token });
},

async retrieveToken() {
    return await this.__TAURI__.invoke('retrieve_token');
},

async deleteToken() {
    return await this.__TAURI__.invoke('delete_token');
},

// Settings
async getUserSettings() {
    console.log('[TauriClient] Calling getUserSettings');
    return await this.__TAURI__.invoke('get_user_settings');
},

async updateUserSettings(settings) {
    console.log('[TauriClient] Calling updateUserSettings with:', settings);
    return await this.__TAURI__.invoke('update_user_settings', { settings });
},

async setVisionEnabled(enabled) {
    return await this.__TAURI__.invoke('set_vision_enabled', { enabled });
},

async setMtpEnabled(enabled) {
    return await this.__TAURI__.invoke('set_mtp_enabled', { enabled });
},

async getModelSettings(modelName) {
    console.log('[TauriClient] Calling getModelSettings for:', modelName);
    return await this.__TAURI__.invoke('get_model_settings', { modelName });
},

async saveModelSettings(settings) {
    console.log('[TauriClient] Calling saveModelSettings with:', settings);
    return await this.__TAURI__.invoke('save_model_settings', { settings });
},

async getAllModelSettings() {
    console.log('[TauriClient] Calling getAllModelSettings');
    return await this.__TAURI__.invoke('get_all_model_settings');
},

async deleteModelSettings(modelName) {
    console.log('[TauriClient] Calling deleteModelSettings for:', modelName);
    return await this.__TAURI__.invoke('delete_model_settings', { modelName });
},

async resetModelSettings(modelName) {
    console.log('[TauriClient] Calling resetModelSettings for:', modelName);
    return await this.__TAURI__.invoke('reset_model_settings', { modelName });
},

async applyModelSettings(modelName) {
    console.log('[TauriClient] Calling applyModelSettings for:', modelName);
    return await this.__TAURI__.invoke('apply_model_settings', { modelName });
},

async getModelInferenceStats() {
    console.log('[TauriClient] Calling getModelInferenceStats');
    return await this.__TAURI__.invoke('get_model_inference_stats');
},

async getInferenceProfiles() {
    console.log('[TauriClient] Calling getInferenceProfiles');
    return await this.__TAURI__.invoke('get_inference_profiles');
},

async getModelsDir() {
    return await this.__TAURI__.invoke('get_models_dir');
},

async setModelsDir(path) {
    return await this.__TAURI__.invoke('set_models_dir', { path });
}
};
