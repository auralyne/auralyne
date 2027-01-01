// TauriClient - Centralized Tauri API client
// All Tauri invoke calls should go through this client.
// Domain methods live in ./client/*.js and are mixed into the prototype.

import { systemApi } from './client/system.js';
import { conversationsApi } from './client/conversations.js';
import { workspacesApi } from './client/workspaces.js';
import { messagesApi } from './client/messages.js';
import { modelsApi } from './client/models.js';
import { filesApi } from './client/files.js';
import { mcpApi } from './client/mcp.js';
import { toolsApi } from './client/tools.js';
import { settingsApi } from './client/settings.js';
import { marketplaceApi } from './client/marketplace.js';
import { gpuApi } from './client/gpu.js';
import { skillsApi } from './client/skills.js';
import { runtimeApi } from './client/runtime.js';
import { freefallApi } from './client/freefall.js';
import { telemetryApi } from './client/telemetry.js';
import { mediaApi } from './client/media.js';

class TauriClient {
    constructor() {
        this.__TAURI__ = window.__TAURI__;
        console.log('[TauriClient] Initialized, __TAURI__ available:', !!this.__TAURI__);
    }

    async invoke(commandName, args = {}) {
        if (!this.__TAURI__) {
            console.error('[TauriClient] __TAURI__ not available');
            throw new Error('Tauri API not available');
        }
        console.log('[TauriClient] Invoking:', commandName, 'with args:', args);
        return await this.__TAURI__.invoke(commandName, args);
    }
}

Object.assign(
    TauriClient.prototype,
    systemApi,
    conversationsApi,
    workspacesApi,
    messagesApi,
    modelsApi,
    filesApi,
    mcpApi,
    toolsApi,
    settingsApi,
    marketplaceApi,
    gpuApi,
    skillsApi,
    runtimeApi,
    freefallApi,
    telemetryApi,
    mediaApi,
);

// Export singleton instance
const tauriClient = new TauriClient();
export default tauriClient;
export { tauriClient };
