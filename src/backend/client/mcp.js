// TauriClient — MCP connectors.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const mcpApi = {
// MCP
async addMcpConnector({ id, name, description, config }) {
    return await this.__TAURI__.invoke('add_mcp_connector', {
        id, name, description, config
    });
},

async removeMcpConnector(id) {
    return await this.__TAURI__.invoke('remove_mcp_connector', { id });
},

async setMcpConnectorEnabled(id, enabled) {
    return await this.__TAURI__.invoke('set_mcp_connector_enabled', { id, enabled });
},

async getMcpConnectors() {
    return await this.__TAURI__.invoke('get_mcp_connectors');
},

async mcpConnectorsStatus() {
    return await this.__TAURI__.invoke('mcp_connectors_status');
},

async mcpConnectorNeedsAuth(id) {
    return await this.__TAURI__.invoke('mcp_connector_needs_auth', { id });
},

async mcpConnectorHasOAuth(id) {
    return await this.__TAURI__.invoke('mcp_connector_has_oauth', { id });
},

async authorizeMcpOAuth(id) {
    return await this.__TAURI__.invoke('authorize_mcp_oauth', { id });
},

async mcpConnectorConnect(id) {
    return await this.__TAURI__.invoke('mcp_connector_connect', { id });
},

async revokeMcpOAuth(id) {
    return await this.__TAURI__.invoke('revoke_mcp_oauth', { id });
}
};
