// SettingsService - Manages settings operations
import { tauriClient } from '../../backend/TauriClient.js';

export class SettingsService {
    async getUserSettings() {
        return await tauriClient.getUserSettings();
    }

    async updateUserSettings(settings) {
        return await tauriClient.updateUserSettings(settings);
    }

    async getModelSettings(modelName) {
        return await tauriClient.getModelSettings(modelName);
    }

    async saveModelSettings(settings) {
        return await tauriClient.saveModelSettings(settings);
    }

    async getAllModelSettings() {
        return await tauriClient.getAllModelSettings();
    }

    async deleteModelSettings(modelName) {
        return await tauriClient.deleteModelSettings(modelName);
    }

    async resetModelSettings(modelName) {
        return await tauriClient.resetModelSettings(modelName);
    }

    async applyModelSettings(modelName) {
        return await tauriClient.applyModelSettings(modelName);
    }

    async getModelInferenceStats() {
        return await tauriClient.getModelInferenceStats();
    }

    async getInferenceProfiles() {
        return await tauriClient.getInferenceProfiles();
    }

    async deleteAllChats() {
        return await tauriClient.deleteAllConversations();
    }

    async purgeOldChats(retentionDays, exceptId) {
        return await tauriClient.purgeOldConversations(retentionDays, exceptId);
    }
}

export const settingsService = new SettingsService();
