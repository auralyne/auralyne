// TauriClient — tool groups, tool calls, web tools.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const toolsApi = {
// Tool groups (Tools sheet)
async getToolGroups() {
    return await this.__TAURI__.invoke('get_tool_groups');
},

async setToolGroupEnabled(group, enabled) {
    return await this.__TAURI__.invoke('set_tool_group_enabled', { group, enabled });
},


// Tool calls
async registerTool(tool) {
    console.log('[TauriClient] Calling registerTool for:', tool.name);
    return await this.__TAURI__.invoke('register_tool', { tool });
},

async getRegisteredTools() {
    console.log('[TauriClient] Calling getRegisteredTools');
    return await this.__TAURI__.invoke('get_registered_tools');
},

async getToolCallsForMessage(messageId) {
    console.log('[TauriClient] Calling getToolCallsForMessage for:', messageId);
    return await this.__TAURI__.invoke('get_tool_calls_for_message', { messageId });
},

async getToolCallsForConversation(conversationId) {
    console.log('[TauriClient] Calling getToolCallsForConversation for:', conversationId);
    return await this.__TAURI__.invoke('get_tool_calls_for_conversation', { conversationId });
},

async getTaskflowPlans(conversationId) {
    return await this.__TAURI__.invoke('get_taskflow_plans', { conversationId });
},

// Web tools
async openExternalUrl(url) {
    console.log('[TauriClient] Opening external URL:', url);
    return await this.__TAURI__.shell.open(url);
},

async readWebpageSection(documentId, sectionId) {
    console.log('[TauriClient] Calling readWebpageSection for:', documentId, sectionId);
    return await this.__TAURI__.invoke('read_webpage_section', {
        documentId,
        sectionId,
    });
}
};
