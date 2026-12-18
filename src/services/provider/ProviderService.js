// ProviderService - BYOK cloud provider management (keys stay backend-side)
import { tauriClient } from '../../backend/TauriClient.js';

export class ProviderService {
    async presets() {
        return await tauriClient.listProviderPresets();
    }

    async list() {
        return await tauriClient.listApiProviders();
    }

    async add({ name, presetSlug, protocol, baseUrl, apiKey }) {
        return await tauriClient.addApiProvider({ name, presetSlug, protocol, baseUrl, apiKey });
    }

    async update(id, fields) {
        return await tauriClient.updateApiProvider(id, fields);
    }

    async setEnabled(id, enabled) {
        return await tauriClient.setApiProviderEnabled(id, enabled);
    }

    async remove(id) {
        return await tauriClient.deleteApiProvider(id);
    }

    async test(id) {
        return await tauriClient.testApiProvider(id);
    }

    async refreshModels(id) {
        return await tauriClient.refreshProviderModels(id);
    }

    async models(providerId) {
        return await tauriClient.listApiModels(providerId ?? null);
    }

    async engineStatus() {
        return await tauriClient.getEngineStatus();
    }

    async engineHealth() {
        return await tauriClient.checkEngineHealth();
    }

    async selectApi(providerId, modelId) {
        return await tauriClient.selectApiModel(providerId, modelId);
    }

    async selectLocal(modelName, autoFit) {
        return await tauriClient.selectLocalModel(modelName, autoFit);
    }
}

export const providerService = new ProviderService();
