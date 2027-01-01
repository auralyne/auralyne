// Media generation API — thin wrappers over the Rust media commands.
// Events (media_job_update, media_install_required, media_fallback) are
// listened to in app/streaming.js, not here.

export const mediaApi = {
    async mediaStatus() {
        return await this.invoke('media_status');
    },

    async mediaHistory() {
        return await this.invoke('media_history');
    },

    async mediaCancelJob(jobId) {
        return await this.invoke('media_cancel_job', { jobId });
    },

    async mediaDecideInstall(jobId, approve) {
        return await this.invoke('media_decide_install', { jobId, approve });
    },

    async mediaUninstallModel(modelId) {
        return await this.invoke('media_uninstall_model', { modelId });
    },

    async mediaGetSettings() {
        return await this.invoke('media_get_settings');
    },

    async mediaSetSettings(settings) {
        return await this.invoke('media_set_settings', { settings });
    },

    async mediaProviderList() {
        return await this.invoke('media_provider_list');
    },

    async mediaProviderSave(provider) {
        return await this.invoke('media_provider_save', { provider });
    },

    async mediaProviderDelete(providerId) {
        return await this.invoke('media_provider_delete', { providerId });
    },

    async mediaProviderSetKey(providerId, apiKey) {
        return await this.invoke('media_provider_set_key', { providerId, apiKey });
    },

    async mediaProviderTest(providerId) {
        return await this.invoke('media_provider_test', { providerId });
    },

    async mediaFileDataUrl(filePath) {
        return await this.invoke('media_file_data_url', { filePath });
    },

    async mediaOpenFile(filePath) {
        return await this.invoke('media_open_file', { filePath });
    },

    async mediaRevealFile(filePath) {
        return await this.invoke('media_reveal_file', { filePath });
    },
};
