// MessageService - Manages message operations
import { tauriClient } from '../../backend/TauriClient.js';

export class MessageService {
    async getByConversation(conversationId) {
        return await tauriClient.getMessages(conversationId);
    }

    async send(conversationId, content, model, maxTokens = 2000, temperature = 0.7, topP = 0.9, thinkingMode = false, attachments = null, operationMode = 'ask', pasteIds = null) {
        return await tauriClient.sendMessage(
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
        );
    }

    async regenerate(conversationId, thinkingMode = false, operationMode = 'ask') {
        return await tauriClient.regenerateMessage(conversationId, thinkingMode, operationMode);
    }

    async saveAssistant(conversationId, content) {
        return await tauriClient.saveAssistantMessage(conversationId, content);
    }

    async rate(conversationId, messageId, rating) {
        return await tauriClient.rateMessage(conversationId, messageId, rating);
    }

    async delete(messageId) {
        return await tauriClient.deleteMessage(messageId);
    }

    async deleteFrom(messageId) {
        return await tauriClient.deleteMessagesFrom(messageId);
    }

    async setThinkingMode(enabled) {
        return await tauriClient.setThinkingMode(enabled);
    }
}

export const messageService = new MessageService();
