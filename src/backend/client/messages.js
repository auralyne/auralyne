// TauriClient — messages, paste vault, regeneration.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const messagesApi = {
// Messages
async getMessages(conversationId) {
    return await this.__TAURI__.invoke('get_messages', { conversationId });
},

async sendMessage(conversationId, content, model, maxTokens, temperature, topP, thinkingMode = false, attachments = null, operationMode = 'ask', pasteIds = null) {
    return await this.__TAURI__.invoke('send_message', {
        conversationId,
        content,
        model,
        maxTokens,
        temperature,
        topP,
        thinkingMode,
        attachments,
        operationMode,
        pasteIds
    });
},

// Paste Vault
async savePaste(conversationId, content) {
    return await this.__TAURI__.invoke('save_paste', { conversationId, content });
},

async listPastes(conversationId) {
    return await this.__TAURI__.invoke('list_pastes', { conversationId });
},

async getPaste(pasteId, conversationId) {
    return await this.__TAURI__.invoke('get_paste', { pasteId, conversationId });
},

async readPasteContent(pasteId, conversationId, lineStart = null, lineEnd = null) {
    return await this.__TAURI__.invoke('read_paste_content', {
        pasteId, conversationId, lineStart, lineEnd
    });
},

async deletePaste(pasteId, conversationId) {
    return await this.__TAURI__.invoke('delete_paste', { pasteId, conversationId });
},

async restorePaste(pasteId) {
    return await this.__TAURI__.invoke('restore_paste', { pasteId });
},

async assignPastes(conversationId, pasteIds) {
    return await this.__TAURI__.invoke('assign_pastes', { conversationId, pasteIds });
},

async cleanupPastes() {
    return await this.__TAURI__.invoke('cleanup_pastes');
},

async regenerateMessage(conversationId, thinkingMode = false, operationMode = 'ask') {
    return await this.__TAURI__.invoke('regenerate_message', {
        conversationId,
        thinkingMode,
        operationMode
    });
},

async saveAssistantMessage(conversationId, content) {
    return await this.__TAURI__.invoke('save_assistant_message', {
        conversationId,
        content
    });
},

async rateMessage(conversationId, messageId, rating) {
    return await this.__TAURI__.invoke('rate_message', {
        conversationId,
        messageId,
        rating
    });
},

async deleteMessage(messageId) {
    return await this.__TAURI__.invoke('delete_message', { messageId });
},

async deleteMessagesFrom(messageId) {
    return await this.__TAURI__.invoke('delete_messages_from', { messageId });
},

async setThinkingMode(enabled) {
    return await this.__TAURI__.invoke('set_thinking_mode', { enabled });
},

async setThinkingEffort(effort) {
    return await this.__TAURI__.invoke('set_thinking_effort', { effort });
}
};
