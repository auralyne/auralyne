// TauriClient — GPU manager.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const gpuApi = {
// GPU Manager
async gpuListDevices() {
    return await this.__TAURI__.invoke('gpu_list_devices');
},

async gpuGetStats() {
    return await this.__TAURI__.invoke('gpu_get_stats');
},

async gpuRuntimeDevices() {
    return await this.__TAURI__.invoke('gpu_runtime_devices');
},

async gpuValidatePlacement(placement, modelName = null) {
    return await this.__TAURI__.invoke('gpu_validate_placement', { placement, modelName });
},

async gpuAutoPlace(modelName) {
    return await this.__TAURI__.invoke('gpu_auto_place', { modelName });
},

async gpuGetModelPlacement(modelName) {
    return await this.__TAURI__.invoke('gpu_get_model_placement', { modelName });
},

async gpuSetModelPlacement(modelName, placement, profileId = null) {
    return await this.__TAURI__.invoke('gpu_set_model_placement', { modelName, placement, profileId });
},

async gpuDeleteModelPlacement(modelName) {
    return await this.__TAURI__.invoke('gpu_delete_model_placement', { modelName });
},

async gpuListProfiles() {
    return await this.__TAURI__.invoke('gpu_list_profiles');
},

async gpuSaveProfile(profile) {
    return await this.__TAURI__.invoke('gpu_save_profile', { profile });
},

async gpuDeleteProfile(id) {
    return await this.__TAURI__.invoke('gpu_delete_profile', { id });
},

async gpuApplyProfileToModel(modelName, profileId) {
    return await this.__TAURI__.invoke('gpu_apply_profile_to_model', { modelName, profileId });
},

async gpuGetCurrentAllocation() {
    return await this.__TAURI__.invoke('gpu_get_current_allocation');
}
};
