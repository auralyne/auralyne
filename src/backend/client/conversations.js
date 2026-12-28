// TauriClient — conversations, permissions, search.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const conversationsApi = {
// Conversations
async getConversations() {
    return await this.__TAURI__.invoke('get_conversations');
},

async createConversation(title, model) {
    return await this.__TAURI__.invoke('create_conversation', { title, model });
},

async getConversation(conversationId) {
    return await this.__TAURI__.invoke('get_conversation', { conversationId });
},

async deleteConversation(conversationId) {
    return await this.__TAURI__.invoke('delete_conversation', { conversationId });
},

async updateConversationTitle(conversationId, title) {
    return await this.__TAURI__.invoke('update_conversation_title', { conversationId, title });
},

async updateConversationModel(conversationId, model) {
    return await this.__TAURI__.invoke('update_conversation_model', { conversationId, model });
},

async setConversationPinned(conversationId, pinned) {
    return await this.__TAURI__.invoke('set_conversation_pinned', { conversationId, pinned });
},

async setConversationToolsEnabled(conversationId, enabled) {
    return await this.__TAURI__.invoke('set_conversation_tools_enabled', { conversationId, enabled });
},

async duplicateConversation(conversationId, title) {
    return await this.__TAURI__.invoke('duplicate_conversation', { conversationId, title });
},

async getConversationStats(conversationId) {
    return await this.__TAURI__.invoke('get_conversation_stats', { conversationId });
},

async deleteAllConversations() {
    return await this.__TAURI__.invoke('delete_all_conversations');
},

// Permission system: mode + command approvals + persistent grants
async getPermissionMode() {
    return await this.__TAURI__.invoke('get_permission_mode');
},

async setPermissionMode(mode) {
    return await this.__TAURI__.invoke('set_permission_mode', { mode });
},

async submitApprovalResponse(requestId, approved, scope = 'once') {
    return await this.__TAURI__.invoke('submit_approval_response', {
        requestId, approved, scope
    });
},

async listCommandPermissions() {
    return await this.__TAURI__.invoke('list_command_permissions');
},

async revokeCommandPermission(id) {
    return await this.__TAURI__.invoke('revoke_command_permission', { id });
},

async submitAskUserAnswer(requestId, answer) {
    return await this.__TAURI__.invoke('submit_ask_user_answer', { requestId, answer });
},

async purgeOldConversations(retentionDays, exceptId) {
    return await this.__TAURI__.invoke('purge_old_conversations', { retentionDays, exceptId });
},

async generateConversationTitle(conversationId) {
    return await this.__TAURI__.invoke('generate_conversation_title', { conversationId });
},

async searchConversations(query) {
    return await this.__TAURI__.invoke('search_conversations', { query });
}

// Workspaces
};
