// ModelService - Manages model operations
import { tauriClient } from '../../backend/TauriClient.js';

export class ModelService {
    async discover() {
        return await tauriClient.discoverModels();
    }

    async select(modelId, provider) {
        return await tauriClient.selectModel(modelId, provider);
    }

    async switch(modelName, autoFit) {
        return await tauriClient.switchModel(modelName, autoFit);
    }

    async checkFit(modelName) {
        return await tauriClient.checkModelFit(modelName);
    }

    async getCurrent() {
        return await tauriClient.getCurrentModel();
    }

    async getCurrentInfo() {
        return await tauriClient.getCurrentInfo();
    }
}

export const modelService = new ModelService();
