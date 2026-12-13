// GpuService - GPU Manager API + live stats events.
// All hardware access stays in the Rust backend; this service only wraps
// the Tauri commands and subscribes to the `gpu-stats` /
// `gpu-devices-changed` events emitted by the monitoring task.
import { tauriClient } from '../../backend/TauriClient.js';

export const GPU_PLACEMENT_DEFAULTS = {
    mode: 'auto',               // 'auto' | 'devices' | 'cpu_only'
    devices: [],                // DXGI adapter indices, priority order
    main_gpu: null,             // DXGI index of the main GPU (null = first)
    split_mode: 'layer',        // 'none' | 'layer' | 'row' | 'tensor'
    tensor_split: [],           // fractions aligned with `devices` (empty = auto)
    gpu_layers: -1,             // -1 auto, 0 cpu only, N exact
    fit: true,
    fit_target_mib: 1024,
    kv_offload: true,
    cpu_moe: false,
    n_cpu_moe: -1,
    vram_reserve_pct: 5.0,
};

export function defaultGpuPlacement() {
    return { ...GPU_PLACEMENT_DEFAULTS, devices: [], tensor_split: [] };
}

export class GpuService {
    async listDevices() {
        return await tauriClient.gpuListDevices();
    }

    async getStats() {
        return await tauriClient.gpuGetStats();
    }

    async runtimeDevices() {
        return await tauriClient.gpuRuntimeDevices();
    }

    async validatePlacement(placement, modelName = null) {
        return await tauriClient.gpuValidatePlacement(placement, modelName);
    }

    async autoPlace(modelName) {
        return await tauriClient.gpuAutoPlace(modelName);
    }

    async getModelPlacement(modelName) {
        return await tauriClient.gpuGetModelPlacement(modelName);
    }

    async setModelPlacement(modelName, placement, profileId = null) {
        return await tauriClient.gpuSetModelPlacement(modelName, placement, profileId);
    }

    async deleteModelPlacement(modelName) {
        return await tauriClient.gpuDeleteModelPlacement(modelName);
    }

    async listProfiles() {
        return await tauriClient.gpuListProfiles();
    }

    async saveProfile(profile) {
        return await tauriClient.gpuSaveProfile(profile);
    }

    async deleteProfile(id) {
        return await tauriClient.gpuDeleteProfile(id);
    }

    async applyProfileToModel(modelName, profileId) {
        return await tauriClient.gpuApplyProfileToModel(modelName, profileId);
    }

    async getCurrentAllocation() {
        return await tauriClient.gpuGetCurrentAllocation();
    }

    // ---- events ----
    // Returns an unlisten function (Tauri v1 event.listen).
    onStats(callback) {
        return window.__TAURI__.event.listen('gpu-stats', (event) => callback(event.payload));
    }

    onDevicesChanged(callback) {
        return window.__TAURI__.event.listen('gpu-devices-changed', callback);
    }
}

export const gpuService = new GpuService();
